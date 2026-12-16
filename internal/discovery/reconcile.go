package discovery

import (
	"context"
	"database/sql"
	"errors"
	"log/slog"
	"os"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// Batching of database writes: a scan never holds the write connection
// for long, so that the interface stays responsive.
const (
	batchSize     = 200
	batchInterval = 500 * time.Millisecond
)

// reconciler merges candidates into the project catalogue.
type reconciler struct {
	db      *db.DB
	bus     *core.Bus
	clock   core.Clock
	logger  *slog.Logger
	runID   string
	source  string          // source of the projects it creates (discovered, manual)
	ignored map[string]bool // path keys removed by the user
	seen    map[string]bool // path keys already merged in this run
	added   int64
}

// consume merges candidates until in is closed. Writes continue after a
// cancellation: what was found is kept.
func (r *reconciler) consume(ctx context.Context, in <-chan Candidate) error {
	ctx = context.WithoutCancel(ctx)
	ticker := time.NewTicker(batchInterval)
	defer ticker.Stop()
	var batch []Candidate
	var firstErr error
	flush := func() {
		if len(batch) == 0 {
			return
		}
		if err := r.flush(ctx, batch); err != nil && firstErr == nil {
			firstErr = err
		}
		batch = batch[:0]
	}
	for {
		select {
		case c, ok := <-in:
			if !ok {
				flush()
				return firstErr
			}
			batch = append(batch, c)
			if len(batch) >= batchSize {
				flush()
			}
		case <-ticker.C:
			flush()
		}
	}
}

func (r *reconciler) flush(ctx context.Context, batch []Candidate) error {
	now := r.clock.Now().UnixMilli()
	var added []DiscoveredRef
	err := r.db.Tx(ctx, func(q *sqlc.Queries) error {
		added = added[:0]
		inBatch := map[string]bool{}
		for _, c := range batch {
			key := pathguard.Key(c.Path)
			if r.ignored[key] || r.seen[key] || inBatch[key] {
				continue
			}
			inBatch[key] = true
			id, isNew, err := r.upsert(ctx, q, c, key, now)
			if err != nil {
				return err
			}
			if isNew {
				added = append(added, DiscoveredRef{ID: id, Name: c.Name, Path: c.Path, GitHub: c.Git != nil && c.Git.IsGitHub()})
			}
		}
		return nil
	})
	if err != nil {
		return db.Err(err)
	}
	for _, c := range batch {
		r.seen[pathguard.Key(c.Path)] = true
	}
	r.added += int64(len(added))
	if len(added) > 0 {
		r.bus.Publish(ctx, EventProjectsDiscovered, ProjectsDiscovered{RunID: r.runID, Projects: added})
	}
	return nil
}

func nullString(s string) sql.NullString { return sql.NullString{String: s, Valid: s != ""} }

func nullTime(t time.Time) sql.NullInt64 {
	return sql.NullInt64{Int64: t.UnixMilli(), Valid: !t.IsZero()}
}

func boolInt(b bool) int64 {
	if b {
		return 1
	}
	return 0
}

// upsert inserts or refreshes the project of a candidate, its technologies
// and its Git identity.
func (r *reconciler) upsert(ctx context.Context, q *sqlc.Queries, c Candidate, key string, now int64) (string, bool, error) {
	run := nullString(r.runID)
	seen := sql.NullInt64{Int64: now, Valid: true}
	isGit := boolInt(c.Git != nil)
	existing, err := q.GetProjectByPathKey(ctx, key)
	var id string
	isNew := false
	switch {
	case errors.Is(err, sql.ErrNoRows):
		id, isNew = string(core.NewID()), true
		err = q.InsertDiscoveredProject(ctx, sqlc.InsertDiscoveredProjectParams{
			ID: id, Name: c.Name, Path: c.Path, PathKey: key, Source: r.source, IsGit: isGit, VolumeID: nullString(c.VolumeID),
			LastModifiedAt: nullTime(c.LastActivity), LastSeenAt: seen, LastSeenRunID: run, CreatedAt: now, UpdatedAt: now,
		})
	case err == nil:
		id = existing.ID
		err = q.UpdateDiscoveredProject(ctx, sqlc.UpdateDiscoveredProjectParams{
			Path: c.Path, IsGit: isGit, VolumeID: nullString(c.VolumeID), LastModifiedAt: nullTime(c.LastActivity),
			LastSeenAt: seen, LastSeenRunID: run, UpdatedAt: now, ID: id,
		})
	}
	if err != nil {
		return "", false, err
	}
	if err := q.DeleteProjectTechnologies(ctx, id); err != nil {
		return "", false, err
	}
	for _, d := range c.Technologies {
		confidence := 1.0
		if d.Strength == projects.Weak {
			confidence = 0.5
		}
		if err := q.InsertProjectTechnology(ctx, sqlc.InsertProjectTechnologyParams{
			ProjectID: id, Technology: d.Technology, SourceFile: nullString(d.File), Confidence: confidence,
		}); err != nil {
			return "", false, err
		}
	}
	if err := q.SetWorkspaceKind(ctx, sqlc.SetWorkspaceKindParams{Kind: nullString(c.Workspace.Kind), ID: id}); err != nil {
		return "", false, err
	}
	if err := q.DeleteProjectModules(ctx, id); err != nil {
		return "", false, err
	}
	for _, m := range c.Workspace.Modules {
		if err := q.InsertProjectModule(ctx, sqlc.InsertProjectModuleParams{ProjectID: id, Path: m}); err != nil {
			return "", false, err
		}
	}
	if c.Parent != "" {
		parent, err := pathguard.Clean(c.Parent)
		if err != nil {
			return "", false, err
		}
		if err := q.SetProjectParent(ctx, sqlc.SetProjectParentParams{
			ParentKey: sql.NullString{String: pathguard.Key(parent), Valid: true}, ID: id,
		}); err != nil {
			return "", false, err
		}
	}
	if c.Git == nil {
		return id, isNew, q.DeleteGitRepository(ctx, id)
	}
	return id, isNew, upsertGit(ctx, q, id, c)
}

func upsertGit(ctx context.Context, q *sqlc.Queries, projectID string, c Candidate) error {
	g := c.Git
	repoID, err := q.UpsertGitRepository(ctx, sqlc.UpsertGitRepositoryParams{
		ID: string(core.NewID()), ProjectID: projectID, Kind: string(c.Kind), GitDir: g.GitDir,
		CommonDir: nullString(g.CommonDir), HeadBranch: nullString(g.Head.Branch), HeadCommit: nullString(g.Head.Commit),
		IsDetached: boolInt(g.Head.Detached), ConfigIncludes: boolInt(g.Includes), LastActivityAt: nullTime(c.LastActivity),
	})
	if err != nil {
		return err
	}
	if err := q.DeleteGitRemotes(ctx, repoID); err != nil {
		return err
	}
	for _, rm := range g.Remotes {
		p := rm.Parsed
		if err := q.InsertGitRemote(ctx, sqlc.InsertGitRemoteParams{
			ID: string(core.NewID()), RepositoryID: repoID, Name: rm.Name, FetchUrl: rm.FetchURL,
			PushUrl: nullString(rm.PushURL), Provider: string(p.Provider), Host: nullString(p.Host),
			Owner: nullString(p.Owner), RepoName: nullString(p.Name), RepoKey: nullString(p.Key()),
			IsPrimary: boolInt(rm.Primary),
		}); err != nil {
			return err
		}
	}
	return nil
}

// markMissing flags the projects of the completed roots that were not seen
// and whose folder no longer exists. A folder that still exists (now
// excluded, or unreadable) keeps its project: nothing is ever deleted.
func (r *reconciler) markMissing(ctx context.Context, roots []Root) ([]string, error) {
	ctx = context.WithoutCancel(ctx)
	if len(roots) == 0 {
		return nil, nil
	}
	unseen, err := r.db.Read().ListUnseenActiveProjects(ctx, nullString(r.runID))
	if err != nil {
		return nil, db.Err(err)
	}
	var missing []string
	for _, p := range unseen {
		covered := false
		for _, root := range roots {
			if pathguard.Within(root.Path, p.Path) {
				covered = true
				break
			}
		}
		if !covered {
			continue
		}
		if _, err := os.Lstat(p.Path); errors.Is(err, os.ErrNotExist) {
			missing = append(missing, p.ID)
		}
	}
	if len(missing) == 0 {
		return nil, nil
	}
	now := r.clock.Now().UnixMilli()
	err = r.db.Tx(ctx, func(q *sqlc.Queries) error {
		for _, id := range missing {
			if err := q.SetProjectStatus(ctx, sqlc.SetProjectStatusParams{Status: "missing", UpdatedAt: now, ID: id}); err != nil {
				return err
			}
		}
		return nil
	})
	if err != nil {
		return nil, db.Err(err)
	}
	r.bus.Publish(ctx, EventProjectsMissing, ProjectsMissing{IDs: missing})
	r.logger.Info("projects missing", slog.Int("count", len(missing)))
	return missing, nil
}
