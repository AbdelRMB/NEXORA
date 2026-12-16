package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// EventDatabaseDamaged tells the frontend that the integrity check of the
// database failed: the user should restore a backup.
const EventDatabaseDamaged core.EventName = "app.databaseDamaged"

// DatabaseDamaged is the payload of EventDatabaseDamaged.
type DatabaseDamaged struct {
	Code core.ErrorCode `json:"code"`
}

// BackupService lists, makes and restores the backups of the database.
// Only files of the backups folder, designated by their name, are used.
type BackupService struct {
	backups  *db.Backups
	dataDir  string
	relaunch func() error
	logger   *slog.Logger
}

// NewBackupService returns a ready-to-bind BackupService. relaunch starts
// the application again and quits this instance.
func NewBackupService(backups *db.Backups, dataDir string, relaunch func() error, logger *slog.Logger) *BackupService {
	return &BackupService{backups: backups, dataDir: dataDir, relaunch: relaunch, logger: core.ModuleLogger(logger, "backup")}
}

// List returns the backups, newest first.
func (s *BackupService) List(ctx context.Context) ([]db.BackupFile, error) {
	return invoke(ctx, s.logger, "BackupService.List", func(context.Context) ([]db.BackupFile, error) {
		return s.backups.List()
	})
}

// Create makes a manual backup now.
func (s *BackupService) Create(ctx context.Context) (db.BackupFile, error) {
	return invoke(ctx, s.logger, "BackupService.Create", func(ctx context.Context) (db.BackupFile, error) {
		f, err := s.backups.Create(ctx, db.BackupManual)
		if err == nil {
			s.logger.Info("manual backup", slog.String("name", f.Name))
		}
		return f, err
	})
}

// Restore restarts the application on the backup name. The current
// database is kept in the backups folder.
func (s *BackupService) Restore(ctx context.Context, name string) error {
	return invokeErr(ctx, s.logger, "BackupService.Restore", func(context.Context) error {
		if err := s.backups.ScheduleRestore(s.dataDir, name); err != nil {
			return err
		}
		s.logger.Info("restore asked, restarting", slog.String("backup", name))
		if s.relaunch == nil {
			return core.E(core.CodeUnsupportedPlatform, nil)
		}
		return s.relaunch()
	})
}

// Reveal shows the backups folder in the file explorer.
func (s *BackupService) Reveal(ctx context.Context) error {
	return invokeErr(ctx, s.logger, "BackupService.Reveal", func(context.Context) error {
		if err := platform.Reveal(s.backups.Dir()); err != nil {
			return core.E(core.CodeUnsupportedPlatform, err)
		}
		return nil
	})
}
