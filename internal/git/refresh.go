package git

import (
	"context"
	"database/sql"
	"log/slog"
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// EventStatusChanged is published when the saved status of repositories
// changed. Payload: StatusChanged.
const EventStatusChanged core.EventName = "git.statusChanged"

// StatusChanged is the payload of EventStatusChanged.
type StatusChanged struct {
	ProjectIDs []string `json:"projectIds"`
}

// DefaultRefreshConcurrency is the number of repositories read at once.
const DefaultRefreshConcurrency = 4

// eventBatch is the number of refreshed repositories announced per event.
const eventBatch = 25

// Statuses reads the status of the repositories of the catalogue and saves
// a summary of it (branch, upstream, counts) in git_repositories.
type Statuses struct {
	git    *Git
	db     *db.DB
	bus    *core.Bus
	clock  core.Clock
	logger *slog.Logger
}

// NewStatuses returns a Statuses.
func NewStatuses(g *Git, database *db.DB, bus *core.Bus, clock core.Clock, logger *slog.Logger) *Statuses {
	return &Statuses{git: g, db: database, bus: bus, clock: clock, logger: core.ModuleLogger(logger, "git")}
}

// Git returns the git runner.
func (s *Statuses) Git() *Git { return s.git }

// Dir returns the folder of a project's repository, which must have a
// working tree and be present on the disk.
func (s *Statuses) Dir(ctx context.Context, projectID string) (string, error) {
	repo, err := s.db.Read().GetStatusRepository(ctx, projectID)
	if err != nil {
		return "", db.Err(err)
	}
	if repo.Kind == "bare" || repo.Status == "missing" || repo.Status == "volume_unavailable" {
		return "", core.E(core.CodeGitNotARepo, nil)
	}
	return repo.Path, nil
}

// Read reads the full status of a project's repository, saves its summary
// and returns it.
func (s *Statuses) Read(ctx context.Context, projectID string) (Status, error) {
	dir, err := s.Dir(ctx, projectID)
	if err != nil {
		return Status{}, err
	}
	status, err := s.refreshOne(ctx, projectID, dir)
	if err != nil {
		return Status{}, err
	}
	s.bus.Publish(ctx, EventStatusChanged, StatusChanged{ProjectIDs: []string{projectID}})
	return status, nil
}

// RefreshAll reads and saves the status of every repository, a few at a
// time (most useful first: favorites, recently opened). One repository that
// fails does not stop the others: its error code is saved instead.
// progress, if set, receives the number of repositories done and the total.
func (s *Statuses) RefreshAll(ctx context.Context, concurrency int, progress func(done, total int64)) error {
	if _, err := s.git.Detect(ctx); err != nil {
		return err
	}
	repos, err := s.db.Read().ListStatusRepositories(ctx)
	if err != nil {
		return db.Err(err)
	}
	if concurrency <= 0 {
		concurrency = DefaultRefreshConcurrency
	}

	var (
		mu      sync.Mutex
		done    int64
		pending []string
	)
	flush := func(force bool) {
		// Called with mu held.
		if len(pending) == 0 || (!force && len(pending) < eventBatch) {
			return
		}
		s.bus.Publish(ctx, EventStatusChanged, StatusChanged{ProjectIDs: pending})
		pending = nil
	}

	group, gctx := errgroup.WithContext(ctx)
	group.SetLimit(concurrency)
	for _, repo := range repos {
		if gctx.Err() != nil {
			break
		}
		group.Go(func() error {
			_, err := s.refreshOne(gctx, repo.ID, repo.Path)
			if code := core.CodeOf(err); code == core.CodeCancelled {
				return err
			}
			mu.Lock()
			defer mu.Unlock()
			done++
			pending = append(pending, repo.ID)
			flush(false)
			if progress != nil {
				progress(done, int64(len(repos)))
			}
			return nil
		})
	}
	err = group.Wait()
	mu.Lock()
	flush(true)
	mu.Unlock()
	if err != nil {
		return err
	}
	return ctx.Err()
}

// refreshOne reads the status of the repository at path and saves its
// summary, or its error code.
func (s *Statuses) refreshOne(ctx context.Context, projectID, path string) (Status, error) {
	status, err := s.git.Status(ctx, path)
	now := core.UnixMilli(s.clock.Now())
	if err != nil {
		code := core.CodeOf(err)
		if code == core.CodeCancelled {
			return Status{}, err
		}
		s.logger.Debug("cannot read the status", slog.String("project", projectID), slog.Any("error", err))
		if werr := s.db.Tx(ctx, func(q *sqlc.Queries) error {
			_, err := q.SetGitStatusError(ctx, sqlc.SetGitStatusErrorParams{
				StatusError:     sql.NullString{String: string(code), Valid: true},
				StatusCheckedAt: sql.NullInt64{Int64: now, Valid: true}, ProjectID: projectID,
			})
			return err
		}); werr != nil {
			s.logger.Warn("cannot save a status error", slog.Any("error", werr))
		}
		return Status{}, err
	}
	// The last commit is read again only when HEAD moved.
	before, prevErr := s.db.Read().GetLastCommit(ctx, projectID)
	stale := prevErr != nil || !before.LastCommitAt.Valid || before.HeadCommit.String != status.Head.Commit
	var last Commit
	hasLast := false
	if stale && !status.Head.Unborn {
		if last, hasLast, err = s.git.LastCommit(ctx, path); err != nil {
			s.logger.Debug("cannot read the last commit", slog.String("project", projectID), slog.Any("error", err))
		}
	}
	err = s.db.Tx(ctx, func(q *sqlc.Queries) error {
		if _, err := q.UpdateGitStatus(ctx, summaryParams(projectID, status, now)); err != nil {
			return err
		}
		switch {
		case hasLast:
			return q.SetLastCommit(ctx, sqlc.SetLastCommitParams{
				LastCommitAt:      sql.NullInt64{Int64: core.UnixMilli(last.AuthorTime), Valid: true},
				LastCommitSubject: sql.NullString{String: last.Subject, Valid: true},
				LastCommitAuthor:  sql.NullString{String: last.AuthorName, Valid: true},
				ProjectID:         projectID,
			})
		case status.Head.Unborn:
			return q.SetLastCommit(ctx, sqlc.SetLastCommitParams{ProjectID: projectID})
		}
		return nil
	})
	return status, err
}

func summaryParams(projectID string, s Status, now int64) sqlc.UpdateGitStatusParams {
	c := s.Counts()
	p := sqlc.UpdateGitStatusParams{
		HeadBranch:     sql.NullString{String: s.Head.Branch, Valid: s.Head.Branch != ""},
		HeadCommit:     sql.NullString{String: s.Head.Commit, Valid: s.Head.Commit != ""},
		Upstream:       sql.NullString{String: s.Upstream, Valid: s.Upstream != ""},
		StagedCount:    int64(c.Staged),
		UnstagedCount:  int64(c.Unstaged),
		UntrackedCount: int64(c.Untracked),
		ConflictCount:  int64(c.Conflicts),
		CheckedAt:      sql.NullInt64{Int64: now, Valid: true},
		ProjectID:      projectID,
	}
	if s.Head.Detached {
		p.IsDetached = 1
	}
	if s.Head.Unborn {
		p.IsUnborn = 1
	}
	if s.HasAheadBehind {
		p.Ahead = sql.NullInt64{Int64: int64(s.Ahead), Valid: true}
		p.Behind = sql.NullInt64{Int64: int64(s.Behind), Valid: true}
	}
	return p
}
