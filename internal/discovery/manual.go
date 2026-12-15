package discovery

import (
	"context"
	"io/fs"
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
	entries, err := os.ReadDir(clean)
	if err != nil {
		return "", core.E(core.CodePathAccessDenied, err, "path", clean)
	}
	c := Candidate{Path: clean, Name: filepath.Base(clean), Kind: KindProject, Technologies: technologies(clean, entries)}
	byName := make(map[string]fs.DirEntry, len(entries))
	for _, e := range entries {
		byName[e.Name()] = e
	}
	if dotGit := byName[".git"]; dotGit != nil {
		if info, kind, ok := detectRepository(clean, dotGit); ok {
			c.Git, c.Kind, c.LastActivity = info, kind, lastActivity(info)
		}
	}

	r := &reconciler{db: s.cfg.DB, bus: s.cfg.Bus, clock: s.cfg.Clock, logger: s.logger, source: SourceManual}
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
