package discovery

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"path/filepath"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

// EventProjectsVerified is published after Verify changed something.
const EventProjectsVerified core.EventName = "discovery.projectsVerified"

// Verified is the payload of EventProjectsVerified and the result of
// Verify.
type Verified struct {
	Checked     int      `json:"checked"`
	Missing     []string `json:"missing"`     // projects whose folder disappeared
	Unavailable []string `json:"unavailable"` // projects whose drive is not connected
	Restored    []string `json:"restored"`    // projects found again
	DurationMs  int64    `json:"durationMs"`
}

// Verify checks the known projects without scanning the drives: a folder
// that disappeared is marked missing (or volume unavailable when its whole
// drive is gone), a folder that came back is active again, and the Git
// identity (branch, commit, remotes) and technologies of present projects
// are read again. Only a few small files are read per project.
func (s *Service) Verify(ctx context.Context) (Verified, error) {
	start := s.cfg.Clock.Now()
	rows, err := s.cfg.DB.Read().ListProjectsToVerify(ctx)
	if err != nil {
		return Verified{}, db.Err(err)
	}
	res := Verified{Missing: []string{}, Unavailable: []string{}, Restored: []string{}}
	for _, p := range rows {
		if err := ctx.Err(); err != nil {
			return res, core.AsAppError(err)
		}
		res.Checked++
		if err := s.verifyRow(ctx, verifyRow(p), &res); err != nil {
			return res, err
		}
	}
	res.DurationMs = s.cfg.Clock.Now().Sub(start).Milliseconds()
	s.logger.Info("projects verified", slog.Int("checked", res.Checked), slog.Int("missing", len(res.Missing)),
		slog.Int("unavailable", len(res.Unavailable)), slog.Int("restored", len(res.Restored)),
		slog.Duration("duration", time.Duration(res.DurationMs)*time.Millisecond))
	s.cfg.Bus.Publish(ctx, EventProjectsVerified, res)
	return res, nil
}

func (s *Service) setStatus(ctx context.Context, id, status string) error {
	now := s.cfg.Clock.Now().UnixMilli()
	return db.Err(s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		return q.SetProjectStatus(ctx, sqlc.SetProjectStatusParams{Status: status, UpdatedAt: now, ID: id})
	}))
}

// volumeGone reports whether the drive of path is not connected.
func volumeGone(path string) bool {
	root := filepath.VolumeName(path) + string(filepath.Separator)
	if root == string(filepath.Separator) {
		return false
	}
	_, err := os.Stat(root)
	return err != nil
}

type verifyRow struct {
	ID, Path, PathKey, Source, Status string
}

// VerifyProject checks one known project, as Verify does for all.
func (s *Service) VerifyProject(ctx context.Context, id string) error {
	p, err := s.cfg.DB.Read().GetProjectToVerify(ctx, id)
	if err != nil {
		return db.Err(err)
	}
	var res Verified
	if err := s.verifyRow(ctx, verifyRow(p), &res); err != nil {
		return err
	}
	if len(res.Missing)+len(res.Unavailable)+len(res.Restored) > 0 {
		s.cfg.Bus.Publish(ctx, EventProjectsVerified, res)
	}
	return nil
}

func (s *Service) verifyRow(ctx context.Context, p verifyRow, res *Verified) error {
	info, statErr := os.Stat(p.Path)
	if statErr != nil || !info.IsDir() {
		status := "missing"
		if volumeGone(p.Path) {
			status = "volume_unavailable"
		}
		if p.Status == status || statErr != nil && !errors.Is(statErr, os.ErrNotExist) {
			return nil // unchanged, or unreadable: keep the project as it is
		}
		if err := s.setStatus(ctx, p.ID, status); err != nil {
			return err
		}
		if status == "missing" {
			res.Missing = append(res.Missing, p.ID)
		} else {
			res.Unavailable = append(res.Unavailable, p.ID)
		}
		return nil
	}
	c, err := candidateAt(p.Path)
	if err != nil {
		return nil // unreadable for now
	}
	r := &reconciler{db: s.cfg.DB, bus: s.cfg.Bus, clock: s.cfg.Clock, logger: s.logger, source: p.Source}
	now := s.cfg.Clock.Now().UnixMilli()
	if err := s.cfg.DB.Tx(ctx, func(q *sqlc.Queries) error {
		_, _, err := r.upsert(ctx, q, c, p.PathKey, now)
		return err
	}); err != nil {
		return db.Err(err)
	}
	if p.Status != "active" {
		res.Restored = append(res.Restored, p.ID)
	}
	return nil
}
