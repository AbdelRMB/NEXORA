package discovery

import (
	"context"
	"os"
	"path/filepath"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// Sources of a project.
const (
	SourceDiscovered = "discovered" // found by a scan
	SourceManual     = "manual"     // added by the user
)

// AddProject adds a folder chosen by the user to the catalogue, whether it
// is a GitHub repository, another repository or any folder. A path the
// user had hidden is shown again. It returns the project ID.
func (s *Service) AddProject(ctx context.Context, path string) (string, error) {
	return s.add(ctx, path, SourceManual)
}

// add detects the folder path and upserts it with the given source.
func (s *Service) add(ctx context.Context, path, source string) (string, error) {
	clean, err := pathguard.Clean(path)
	if err != nil {
		return "", err
	}
	if filepath.Dir(clean) == clean {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "path")
	}
	if info, err := os.Stat(clean); err != nil || !info.IsDir() {
		return "", core.E(core.CodePathNotFound, err, "path", clean)
	}
	c, err := candidateAt(clean)
	if err != nil {
		return "", err
	}

	r := &reconciler{db: s.cfg.DB, bus: s.cfg.Bus, clock: s.cfg.Clock, logger: s.logger, source: source}
	key := pathguard.Key(clean)
	now := s.cfg.Clock.Now().UnixMilli()
	var id string
	err = s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.DeleteIgnoredPath(ctx, key); err != nil {
			return err
		}
		var err error
		id, _, err = r.upsert(ctx, q, c, key, now)
		return err
	})
	return id, db.Err(err)
}

// IgnoredPath is a folder hidden by the user: scans do not import it.
type IgnoredPath struct {
	Key       string `json:"key"`
	Path      string `json:"path"`
	Reason    string `json:"reason"`
	CreatedAt int64  `json:"createdAt"` // Unix milliseconds
}

// IgnoredPaths lists the folders hidden by the user.
func (s *Service) IgnoredPaths(ctx context.Context) ([]IgnoredPath, error) {
	rows, err := s.cfg.DB.Read().ListIgnoredPaths(ctx)
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]IgnoredPath, 0, len(rows))
	for _, r := range rows {
		out = append(out, IgnoredPath{Key: r.PathKey, Path: r.Path, Reason: r.Reason, CreatedAt: r.CreatedAt})
	}
	return out, nil
}

// RestoreIgnored shows a hidden folder again: it is imported at once when
// it still exists (as a discovered project), and by the next scans. It
// returns the project ID, or "" when the folder is gone.
func (s *Service) RestoreIgnored(ctx context.Context, key string) (string, error) {
	row, err := s.cfg.DB.Read().GetIgnoredPath(ctx, key)
	if err != nil {
		return "", db.Err(err)
	}
	if info, statErr := os.Stat(row.Path); statErr == nil && info.IsDir() {
		return s.add(ctx, row.Path, SourceDiscovered) // also deletes the ignored path
	}
	return "", db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error { return q.DeleteIgnoredPath(ctx, key) }))
}

// candidateAt detects the folder clean (absolute, existing): technologies,
// and Git identity when it is a repository.
func candidateAt(clean string) (Candidate, error) {
	entries, err := os.ReadDir(clean)
	if err != nil {
		return Candidate{}, core.E(core.CodePathAccessDenied, err, "path", clean)
	}
	c := Candidate{
		Path: clean, Name: filepath.Base(clean), Kind: KindProject, Technologies: technologies(clean, entries),
		Workspace: workspaceOf(clean, entries),
	}
	for _, e := range entries {
		if e.Name() != ".git" {
			continue
		}
		if info, kind, ok := detectRepository(clean, e); ok {
			c.Git, c.Kind, c.LastActivity = info, kind, lastActivity(info)
		}
	}
	return c, nil
}

// Relocate points a project whose folder moved to its new folder, which
// must exist and not be another project, then detects it again.
func (s *Service) Relocate(ctx context.Context, id, path string) error {
	clean, err := pathguard.Clean(path)
	if err != nil {
		return err
	}
	if info, err := os.Stat(clean); err != nil || !info.IsDir() {
		return core.E(core.CodePathNotFound, err, "path", clean)
	}
	key := pathguard.Key(clean)
	now := s.cfg.Clock.Now().UnixMilli()
	err = s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		if other, err := q.GetProjectByPathKey(ctx, key); err == nil && other.ID != id {
			return core.E(core.CodeConflict, nil, "path", clean)
		}
		n, err := q.UpdateProjectPath(ctx, sqlc.UpdateProjectPathParams{Path: clean, PathKey: key, UpdatedAt: now, ID: id})
		if err != nil {
			return err
		}
		if n == 0 {
			return core.E(core.CodeNotFound, nil, "project", id)
		}
		return nil
	})
	if err != nil {
		return db.Err(err)
	}
	return s.VerifyProject(ctx, id)
}
