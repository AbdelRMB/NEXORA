package discovery

import (
	"context"
	"database/sql"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"sync/atomic"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// EnvRoots replaces the scan plan by these folders (separated by the
// system list separator) in development builds.
const EnvRoots = "NEXORA_DISCOVERY_ROOTS"

// progressInterval is how often a running scan publishes its progress.
const progressInterval = 250 * time.Millisecond

// Config are the dependencies of the service.
type Config struct {
	DB      *db.DB
	Bus     *core.Bus
	Clock   core.Clock
	Logger  *slog.Logger
	Getenv  func(string) string
	Home    string   // user profile, scanned first
	AppDirs []string // NEXORA's own folders, never scanned
	// Volumes lists the volumes; platform.Volumes when nil (tests replace it).
	Volumes func() ([]platform.Volume, error)
	// IsSSD reports the drive type; platform.IsSSD when nil.
	IsSSD func(root string) (bool, bool)
}

// Service scans the computer and keeps the discovered projects.
type Service struct {
	cfg     Config
	logger  *slog.Logger
	mu      sync.Mutex
	current *runState
	running atomic.Bool
	// readTimeout bounds a folder read on a network drive.
	readTimeout time.Duration
}

// NewService creates the discovery service.
func NewService(cfg Config) *Service {
	if cfg.Volumes == nil {
		cfg.Volumes = platform.Volumes
	}
	if cfg.IsSSD == nil {
		cfg.IsSSD = platform.IsSSD
	}
	if cfg.Getenv == nil {
		cfg.Getenv = os.Getenv
	}
	return &Service{cfg: cfg, logger: core.ModuleLogger(cfg.Logger, "discovery"), readTimeout: NetworkReadTimeout}
}

// CloseInterrupted marks the scans left running by a previous session (the
// application was closed or killed during a scan) as cancelled.
func (s *Service) CloseInterrupted(ctx context.Context) error {
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.CloseInterruptedRuns(ctx, sql.NullInt64{Int64: s.cfg.Clock.Now().UnixMilli(), Valid: true})
	}))
}

func volumeSerial(v platform.Volume) string {
	if v.Serial != 0 {
		return fmt.Sprintf("%08X", v.Serial)
	}
	return "mount:" + v.Root
}

// Volumes lists the volumes of the computer, records the new ones and
// returns them with the ones known but absent now (unplugged drives). New
// fixed volumes are included in scans; other kinds are not.
func (s *Service) Volumes(ctx context.Context) ([]VolumeState, error) {
	vols, err := s.cfg.Volumes()
	if err != nil {
		return nil, core.E(core.CodeInternal, err)
	}
	now := s.cfg.Clock.Now().UnixMilli()
	var out []VolumeState
	present := map[string]bool{}
	err = s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		for _, v := range vols {
			if !v.Ready {
				continue
			}
			serial := volumeSerial(v)
			present[serial] = true
			var ssd *bool
			isSSD := sql.NullInt64{}
			if value, known := s.cfg.IsSSD(v.Root); known {
				ssd = &value
				isSSD = sql.NullInt64{Int64: boolInt(value), Valid: true}
			}
			row, err := q.UpsertVolume(ctx, sqlc.UpsertVolumeParams{
				ID: string(core.NewID()), Serial: serial, MountPath: v.Root, Label: nullString(v.Label),
				Kind: string(v.Kind), Filesystem: nullString(v.FileSystem), IsSsd: isSSD,
				Included: boolInt(v.Kind == platform.VolumeFixed), LastSeenAt: now,
			})
			if err != nil {
				return err
			}
			out = append(out, VolumeState{
				ID: row.ID, Volume: v, SSD: ssd, Included: row.Included == 1, Present: true,
				LastScannedAt: row.LastScannedAt.Int64,
			})
		}
		return nil
	})
	if err != nil {
		return nil, db.Err(err)
	}
	known, err := s.cfg.DB.Read().ListVolumes(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	for _, k := range known {
		if present[k.Serial] {
			continue
		}
		v := VolumeState{
			ID: k.ID, Included: k.Included == 1, LastScannedAt: k.LastScannedAt.Int64,
			Volume: platform.Volume{Root: k.MountPath, Kind: platform.VolumeKind(k.Kind), Label: k.Label.String, FileSystem: k.Filesystem.String},
		}
		if k.IsSsd.Valid {
			ssd := k.IsSsd.Int64 == 1
			v.SSD = &ssd
		}
		out = append(out, v)
	}
	return out, nil
}

// SetVolumeIncluded includes or excludes a volume from full scans.
func (s *Service) SetVolumeIncluded(ctx context.Context, id string, included bool) error {
	var rows int64
	err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		var err error
		rows, err = q.SetVolumeIncluded(ctx, sqlc.SetVolumeIncludedParams{Included: boolInt(included), ID: id})
		return err
	})
	if err != nil {
		return db.Err(err)
	}
	if rows == 0 {
		return core.E(core.CodeNotFound, nil)
	}
	return nil
}

// Exclusion is a rule as listed to the user: built-in rules can be
// switched off, rules of the user removed.
type Exclusion struct {
	Rule
	Enabled bool `json:"enabled"`
}

// Exclusions lists the built-in exclusions (with their state) followed by
// the user's.
func (s *Service) Exclusions(ctx context.Context) ([]Exclusion, error) {
	volumes, err := s.Volumes(ctx)
	if err != nil {
		return nil, err
	}
	rows, err := s.cfg.DB.Read().ListExclusions(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	disabled := map[ruleKey]bool{}
	var out []Exclusion
	for _, row := range rows {
		if row.IsDefault == 1 {
			disabled[ruleKey{RuleKind(row.Kind), row.Pattern}] = row.Enabled == 0
		}
	}
	for _, r := range s.defaultRules(volumes) {
		out = append(out, Exclusion{Rule: r, Enabled: !disabled[ruleKey{r.Kind, r.Pattern}]})
	}
	for _, row := range rows {
		if row.IsDefault == 1 {
			continue
		}
		out = append(out, Exclusion{
			Rule: Rule{
				ID: row.ID, Kind: RuleKind(row.Kind), Pattern: row.Pattern, Source: SourceUser,
				Scope: row.ScopePath.String,
			},
			Enabled: row.Enabled == 1,
		})
	}
	return out, nil
}

type ruleKey struct {
	kind    RuleKind
	pattern string
}

func (s *Service) defaultRules(volumes []VolumeState) []Rule {
	roots := make([]string, 0, len(volumes))
	for _, v := range volumes {
		roots = append(roots, v.Volume.Root)
	}
	return DefaultRules(Environment{GOOS: runtime.GOOS, Getenv: s.cfg.Getenv, VolumeRoots: roots, AppDirs: s.cfg.AppDirs})
}

// Rules returns the exclusions applied to scans: the enabled built-in
// rules followed by the user's.
func (s *Service) Rules(ctx context.Context, volumes []VolumeState) ([]Rule, error) {
	rows, err := s.cfg.DB.Read().ListExclusions(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	disabled := map[ruleKey]bool{}
	for _, row := range rows {
		if row.IsDefault == 1 && row.Enabled == 0 {
			disabled[ruleKey{RuleKind(row.Kind), row.Pattern}] = true
		}
	}
	var rules []Rule
	for _, r := range s.defaultRules(volumes) {
		if !disabled[ruleKey{r.Kind, r.Pattern}] {
			rules = append(rules, r)
		}
	}
	for _, row := range rows {
		if row.IsDefault == 0 && row.Enabled == 1 {
			rules = append(rules, Rule{
				ID: row.ID, Kind: RuleKind(row.Kind), Pattern: row.Pattern, Source: SourceUser,
				Scope: row.ScopePath.String,
			})
		}
	}
	return rules, nil
}

// AddExclusion adds a rule of the user (path, name or glob, optionally
// limited to a folder) and returns its ID. Projects already found are
// kept.
func (s *Service) AddExclusion(ctx context.Context, rule Rule) (string, error) {
	r, err := rule.Validate()
	if err != nil {
		return "", err
	}
	id := string(core.NewID())
	scopeKey := ""
	if r.Scope != "" {
		scopeKey = pathguard.Key(r.Scope)
	}
	now := s.cfg.Clock.Now().UnixMilli()
	err = s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.InsertExclusion(ctx, sqlc.InsertExclusionParams{
			ID: id, Kind: string(r.Kind), Pattern: r.Pattern, ScopePath: nullString(r.Scope), ScopeKey: scopeKey,
			CreatedAt: now,
		})
	})
	return id, db.Err(err)
}

// RemoveExclusion deletes a rule of the user.
func (s *Service) RemoveExclusion(ctx context.Context, id string) error {
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		n, err := q.DeleteExclusion(ctx, id)
		if err != nil {
			return err
		}
		if n == 0 {
			return core.E(core.CodeNotFound, nil, "exclusion", id)
		}
		return nil
	}))
}

// SetDefaultExclusion switches a built-in rule on or off.
func (s *Service) SetDefaultExclusion(ctx context.Context, kind RuleKind, pattern string, enabled bool) error {
	volumes, err := s.Volumes(ctx)
	if err != nil {
		return err
	}
	known := false
	for _, r := range s.defaultRules(volumes) {
		known = known || r.Kind == kind && r.Pattern == pattern
	}
	if !known {
		return core.E(core.CodeNotFound, nil, "exclusion", pattern)
	}
	now := s.cfg.Clock.Now().UnixMilli()
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		if enabled {
			return q.DeleteDefaultExclusion(ctx, sqlc.DeleteDefaultExclusionParams{Kind: string(kind), Pattern: pattern})
		}
		return q.SetDefaultExclusion(ctx, sqlc.SetDefaultExclusionParams{
			ID: string(core.NewID()), Kind: string(kind), Pattern: pattern, CreatedAt: now,
		})
	}))
}

// TestExclusion tells whether a folder would be skipped, and by which rule.
func (s *Service) TestExclusion(ctx context.Context, path string) (Rule, bool, error) {
	clean, err := pathguard.Clean(path)
	if err != nil {
		return Rule{}, false, err
	}
	volumes, err := s.Volumes(ctx)
	if err != nil {
		return Rule{}, false, err
	}
	rules, err := s.Rules(ctx, volumes)
	if err != nil {
		return Rule{}, false, err
	}
	rule, excluded := NewMatcher(rules).Explain(clean)
	return rule, excluded, nil
}

// ExcludePath excludes a folder from the next scans. Projects already found
// inside it are kept.
func (s *Service) ExcludePath(ctx context.Context, path string) error {
	_, err := s.AddExclusion(ctx, Rule{Kind: RulePath, Pattern: path})
	return err
}

// IgnoreProject removes a project from the catalogue and records its path
// so that later scans do not import it again.
func (s *Service) IgnoreProject(ctx context.Context, id string) error {
	now := s.cfg.Clock.Now().UnixMilli()
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		p, err := q.GetProjectPath(ctx, id)
		if err != nil {
			return err
		}
		if err := q.InsertIgnoredPath(ctx, sqlc.InsertIgnoredPathParams{
			PathKey: p.PathKey, Path: p.Path, Reason: "removed_by_user", CreatedAt: now,
		}); err != nil {
			return err
		}
		return q.DeleteProject(ctx, id)
	}))
}

// Roots lists the folders of the "selected folders" mode.
func (s *Service) Roots(ctx context.Context) ([]sqlc.DiscoveryRoot, error) {
	roots, err := s.cfg.DB.Read().ListRoots(ctx)
	return roots, db.Err(err)
}

// AddRoot adds an existing folder to the "selected folders" mode.
func (s *Service) AddRoot(ctx context.Context, path string) error {
	clean, err := pathguard.Clean(path)
	if err != nil {
		return err
	}
	if info, err := os.Stat(clean); err != nil || !info.IsDir() {
		return core.E(core.CodePathNotFound, err, "path", clean)
	}
	now := s.cfg.Clock.Now().UnixMilli()
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.InsertRoot(ctx, sqlc.InsertRootParams{
			ID: string(core.NewID()), Path: clean, PathKey: pathguard.Key(clean), CreatedAt: now,
		})
	}))
}

// RemoveRoot removes a folder of the "selected folders" mode.
func (s *Service) RemoveRoot(ctx context.Context, id string) error {
	var rows int64
	err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		var err error
		rows, err = q.DeleteRoot(ctx, id)
		return err
	})
	if err != nil {
		return db.Err(err)
	}
	if rows == 0 {
		return core.E(core.CodeNotFound, nil)
	}
	return nil
}

// Projects lists the discovered projects, newest first.
func (s *Service) Projects(ctx context.Context, limit int) ([]sqlc.ListDiscoveredProjectsRow, error) {
	rows, err := s.cfg.DB.Read().ListDiscoveredProjects(ctx, int64(limit))
	return rows, db.Err(err)
}

// Runs lists the latest scans, newest first.
func (s *Service) Runs(ctx context.Context, limit int) ([]sqlc.DiscoveryRun, error) {
	rows, err := s.cfg.DB.Read().ListRuns(ctx, int64(limit))
	return rows, db.Err(err)
}

// Status returns the progress of the running scan, if any.
func (s *Service) Status() (Progress, bool) {
	s.mu.Lock()
	run := s.current
	s.mu.Unlock()
	if run == nil {
		return Progress{}, false
	}
	return run.progress(s.cfg.Clock.Now()), true
}

// runState is the live state of a scan.
type runState struct {
	id      string
	mode    Mode
	started time.Time
	roots   []*rootRun
}

type rootRun struct {
	root    Root
	stats   counters
	state   atomic.Value // RootState
	started atomic.Int64 // milliseconds
}

func (r *runState) progress(now time.Time) Progress {
	p := Progress{RunID: r.id, Mode: r.mode, StartedAt: r.started.UnixMilli(), ElapsedMs: now.Sub(r.started).Milliseconds()}
	for _, root := range r.roots {
		rp := RootProgress{Path: root.root.Path, State: root.state.Load().(RootState), Totals: root.stats.snapshot()}
		if rp.State == RootRunning {
			if cur := root.stats.current.Load(); cur != nil {
				rp.Current = *cur
			}
		}
		if start := root.started.Load(); start > 0 && rp.State != RootPending {
			if secs := float64(now.UnixMilli()-start) / 1000; secs > 0 {
				rp.PerSecond = float64(rp.Totals.Visited) / secs
			}
		}
		p.Totals.add(rp.Totals)
		p.Roots = append(p.Roots, rp)
	}
	return p
}

// Run performs a scan. gate is called regularly by the workers: it blocks
// while the scan is paused and returns an error when it is cancelled.
// report receives the number of folders listed so far.
func (s *Service) Run(ctx context.Context, opts Options, gate func(context.Context) error, report func(visited int64)) error {
	if !s.running.CompareAndSwap(false, true) {
		return core.E(core.CodeDiscoveryAlreadyRunning, nil)
	}
	defer s.running.Store(false)

	volumes, err := s.Volumes(ctx)
	if err != nil {
		return err
	}
	rules, err := s.Rules(ctx, volumes)
	if err != nil {
		return err
	}
	matcher := NewMatcher(rules)
	var selected []string
	if dev := s.cfg.Getenv(EnvRoots); platform.DevBuild && dev != "" {
		opts.Mode = ModeSelectedRoots
		selected = filepath.SplitList(dev)
	} else if opts.Mode == ModeTargeted {
		selected = opts.Targets
	} else if opts.Mode == ModeSelectedRoots {
		roots, err := s.Roots(ctx)
		if err != nil {
			return err
		}
		for _, r := range roots {
			if r.Enabled == 1 {
				selected = append(selected, r.Path)
			}
		}
	}
	plan, err := BuildPlan(PlanInput{Options: opts, Volumes: volumes, Selected: selected, Profile: s.cfg.Home, Matcher: matcher})
	if err != nil {
		return err
	}

	run := &runState{id: string(core.NewID()), mode: plan.Mode, started: s.cfg.Clock.Now()}
	for _, root := range plan.Roots {
		rr := &rootRun{root: root}
		rr.state.Store(RootPending)
		run.roots = append(run.roots, rr)
	}
	if err := s.startRun(ctx, run, volumes); err != nil {
		return err
	}
	s.mu.Lock()
	s.current = run
	s.mu.Unlock()
	defer func() {
		s.mu.Lock()
		s.current = nil
		s.mu.Unlock()
	}()

	rec, err := s.newReconciler(ctx, run.id)
	if err != nil {
		return s.fail(ctx, run, err)
	}
	totals, completed, cancelled, err := s.execute(ctx, run, opts, matcher, gate, report, rec)
	if err != nil {
		return s.fail(ctx, run, err)
	}
	missing, err := rec.markMissing(ctx, completed)
	if err != nil {
		return s.fail(ctx, run, err)
	}
	status := "completed"
	if cancelled {
		status = "cancelled"
	}
	if err := s.finishRun(ctx, run, status, totals, ""); err != nil {
		return err
	}
	duration := s.cfg.Clock.Now().Sub(run.started)
	s.cfg.Bus.Publish(context.WithoutCancel(ctx), EventCompleted, Completed{
		RunID: run.id, Totals: totals, New: rec.added, Missing: int64(len(missing)),
		DurationMs: duration.Milliseconds(), Cancelled: cancelled,
	})
	s.logger.Info("scan finished", slog.String("status", status), slog.Duration("duration", duration),
		slog.Int64("visited", totals.Visited), slog.Int64("pruned", totals.Pruned), slog.Int64("denied", totals.Denied),
		slog.Int64("repos", totals.Repos), slog.Int64("github", totals.GitHub), slog.Int64("projects", totals.Projects),
		slog.Int64("new", rec.added))
	return ctx.Err()
}

// startRun records the run and marks the projects of absent volumes.
func (s *Service) startRun(ctx context.Context, run *runState, volumes []VolumeState) error {
	now := s.cfg.Clock.Now().UnixMilli()
	err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.InsertRun(ctx, sqlc.InsertRunParams{ID: run.id, Mode: string(run.mode), StartedAt: run.started.UnixMilli()}); err != nil {
			return err
		}
		for _, v := range volumes {
			if v.Present {
				continue
			}
			if _, err := q.MarkVolumeProjectsUnavailable(ctx, sqlc.MarkVolumeProjectsUnavailableParams{
				UpdatedAt: now, VolumeID: nullString(v.ID),
			}); err != nil {
				return err
			}
		}
		return nil
	})
	if err != nil {
		return db.Err(err)
	}
	roots := make([]string, 0, len(run.roots))
	for _, r := range run.roots {
		roots = append(roots, r.root.Path)
	}
	s.cfg.Bus.Publish(ctx, EventStarted, Started{RunID: run.id, Mode: run.mode, Roots: roots})
	s.logger.Info("scan started", slog.String("mode", string(run.mode)), slog.Int("roots", len(roots)))
	return nil
}

func (s *Service) newReconciler(ctx context.Context, runID string) (*reconciler, error) {
	keys, err := s.cfg.DB.Read().ListIgnoredPathKeys(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	ignored := make(map[string]bool, len(keys))
	for _, k := range keys {
		ignored[k] = true
	}
	return &reconciler{
		db: s.cfg.DB, bus: s.cfg.Bus, clock: s.cfg.Clock, logger: s.logger, runID: runID, source: SourceDiscovered,
		ignored: ignored, seen: map[string]bool{},
	}, nil
}

// execute walks the roots: volumes in parallel, the roots of one volume one
// after the other. It returns the totals and the roots walked to the end.
func (s *Service) execute(ctx context.Context, run *runState, opts Options, matcher *Matcher,
	gate func(context.Context) error, report func(int64), rec *reconciler,
) (Totals, []Root, bool, error) {
	walkCtx, cancelWalk := context.WithCancelCause(ctx)
	defer cancelWalk(nil)

	found := make(chan Candidate, 256)
	recDone := make(chan error, 1)
	go func() {
		err := rec.consume(ctx, found)
		if err != nil {
			cancelWalk(err)
		}
		recDone <- err
	}()

	stopProgress := make(chan struct{})
	progressDone := make(chan struct{})
	go func() {
		defer close(progressDone)
		ticker := time.NewTicker(progressInterval)
		defer ticker.Stop()
		for {
			select {
			case <-stopProgress:
				return
			case <-ticker.C:
				p := run.progress(s.cfg.Clock.Now())
				s.cfg.Bus.Publish(ctx, EventProgress, p)
				if report != nil {
					report(p.Totals.Visited)
				}
			}
		}
	}()

	skipKeys := map[string]bool{}
	for _, r := range run.roots {
		for _, sk := range r.root.Skip {
			skipKeys[sk] = true
		}
	}
	var groups [][]*rootRun
	groupOf := map[string]int{}
	for _, r := range run.roots {
		key := r.root.VolumeID
		if key == "" {
			key = "path:" + r.root.Path
		}
		i, ok := groupOf[key]
		if !ok {
			i = len(groups)
			groupOf[key] = i
			groups = append(groups, nil)
		}
		groups[i] = append(groups[i], r)
	}
	var wg sync.WaitGroup
	for _, group := range groups {
		wg.Go(func() {
			for _, r := range group {
				s.walkRoot(walkCtx, run, r, opts, matcher, skipKeys, gate, found)
			}
		})
	}
	wg.Wait()
	close(found)
	recErr := <-recDone
	close(stopProgress)
	<-progressDone

	var totals Totals
	var completed []Root
	for _, r := range run.roots {
		totals.add(r.stats.snapshot())
		if r.state.Load().(RootState) == RootDone {
			completed = append(completed, r.root)
		}
	}
	s.cfg.Bus.Publish(ctx, EventProgress, run.progress(s.cfg.Clock.Now()))
	if recErr != nil {
		return totals, nil, false, recErr
	}
	return totals, completed, ctx.Err() != nil, nil
}

func (s *Service) walkRoot(ctx context.Context, run *runState, r *rootRun, opts Options, matcher *Matcher,
	skip map[string]bool, gate func(context.Context) error, found chan<- Candidate,
) {
	if ctx.Err() != nil {
		r.state.Store(RootCancelled)
		return
	}
	r.state.Store(RootRunning)
	r.started.Store(s.cfg.Clock.Now().UnixMilli())
	w := &walker{
		opts: opts, matcher: matcher, root: r.root, skip: skip, stats: &r.stats, gate: gate,
		emit: func(c Candidate) {
			select {
			case found <- c:
			case <-ctx.Done():
			}
		},
	}
	if gate == nil {
		w.gate = func(c context.Context) error { return c.Err() }
	}
	if r.root.Network {
		w.readTimeout = s.readTimeout
	}
	err := w.walk(ctx)
	state := RootDone
	switch {
	case err != nil:
		state = RootCancelled
	case w.lost.Load():
		state = RootUnavailable
		s.logger.Info("drive lost during the scan", slog.String("root", r.root.Path))
	}
	r.state.Store(state)
	totals := r.stats.snapshot()
	if samples := r.stats.errorSamples(); len(samples) > 0 {
		s.logger.Debug("folders not read", slog.String("root", r.root.Path), slog.Any("sample", samples))
	}
	if state == RootDone && r.root.VolumeID != "" && len(r.root.Skip) == 0 && isVolumeRoot(r.root.Path) {
		now := s.cfg.Clock.Now().UnixMilli()
		_ = s.cfg.DB.Tx(context.WithoutCancel(ctx), func(q *sqlc.Queries) error {
			return q.SetVolumeScanned(ctx, sqlc.SetVolumeScannedParams{
				LastScannedAt: sql.NullInt64{Int64: now, Valid: true}, ID: r.root.VolumeID,
			})
		})
	}
	s.cfg.Bus.Publish(context.WithoutCancel(ctx), EventRootCompleted, RootCompleted{
		RunID: run.id, Path: r.root.Path, Totals: totals, Cancelled: state == RootCancelled,
	})
}

func (s *Service) finishRun(ctx context.Context, run *runState, status string, totals Totals, code core.ErrorCode) error {
	ctx = context.WithoutCancel(ctx)
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.FinishRun(ctx, sqlc.FinishRunParams{
			Status: status, FinishedAt: sql.NullInt64{Int64: s.cfg.Clock.Now().UnixMilli(), Valid: true},
			DirsVisited: totals.Visited, DirsPruned: totals.Pruned, AccessDenied: totals.Denied,
			ReposFound: totals.Repos, GithubFound: totals.GitHub, ProjectsFound: totals.Projects,
			ErrorCode: nullString(string(code)), ID: run.id,
		})
	}))
}

func (s *Service) fail(ctx context.Context, run *runState, err error) error {
	code := core.CodeOf(err)
	var totals Totals
	for _, r := range run.roots {
		totals.add(r.stats.snapshot())
	}
	if ferr := s.finishRun(ctx, run, "failed", totals, code); ferr != nil {
		s.logger.Error("cannot record failed scan", slog.Any("error", ferr))
	}
	s.cfg.Bus.Publish(context.WithoutCancel(ctx), EventFailed, Failed{RunID: run.id, Code: code})
	s.logger.Error("scan failed", slog.Any("error", err))
	return err
}
