package db

import (
	"context"
	"embed"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strconv"

	"github.com/pressly/goose/v3"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

//go:embed migrations/*.sql
var migrations embed.FS

// MigrationResult describes what Migrate did.
type MigrationResult struct {
	From   int64  // schema version before
	To     int64  // schema version after
	Backup string // backup taken before migrating, empty if none was needed
}

func provider(d *DB) (*goose.Provider, error) {
	dir, err := fs.Sub(migrations, "migrations")
	if err != nil {
		return nil, err
	}
	return goose.NewProvider(goose.DialectSQLite3, d.write, dir)
}

// LatestVersion returns the schema version embedded in this binary.
func LatestVersion() (int64, error) {
	dir, err := fs.Sub(migrations, "migrations")
	if err != nil {
		return 0, err
	}
	matches, err := fs.Glob(dir, "*.sql")
	if err != nil || len(matches) == 0 {
		return 0, fmt.Errorf("no migration: %w", err)
	}
	var latest int64
	for _, m := range matches {
		v, err := goose.NumericComponent(m)
		if err != nil {
			return 0, err
		}
		latest = max(latest, v)
	}
	return latest, nil
}

// Migrate applies the pending migrations, each in its own transaction.
//
// Before touching an existing database it copies it to backupDir. It refuses
// to open (and never modifies) a database created by a newer version of the
// application.
func Migrate(ctx context.Context, d *DB, backupDir string, clock core.Clock) (MigrationResult, error) {
	p, err := provider(d)
	if err != nil {
		return MigrationResult{}, core.E(core.CodeDBMigrationFailed, err)
	}
	current, err := p.GetDBVersion(ctx)
	if err != nil {
		return MigrationResult{}, core.E(core.CodeDBMigrationFailed, err)
	}
	latest, err := LatestVersion()
	if err != nil {
		return MigrationResult{}, core.E(core.CodeDBMigrationFailed, err)
	}
	res := MigrationResult{From: current, To: current}
	if current > latest {
		return res, core.E(core.CodeDBNewerThanApp, nil,
			"version", strconv.FormatInt(current, 10), "supported", strconv.FormatInt(latest, 10))
	}
	if current == latest {
		return res, nil
	}
	if current > 0 {
		name := fmt.Sprintf("nexora-v%d-%s.db", current, clock.Now().UTC().Format("20060102-150405"))
		if res.Backup, err = Backup(ctx, d, filepath.Join(backupDir, name)); err != nil {
			return res, err
		}
	}
	if _, err := p.Up(ctx); err != nil {
		return res, core.E(core.CodeDBMigrationFailed, err)
	}
	if res.To, err = p.GetDBVersion(ctx); err != nil {
		return res, core.E(core.CodeDBMigrationFailed, err)
	}
	return res, nil
}

// Backup writes a consistent copy of the database to dest with VACUUM INTO.
// dest must not exist.
func Backup(ctx context.Context, d *DB, dest string) (string, error) {
	if err := os.MkdirAll(filepath.Dir(dest), 0o700); err != nil {
		return "", core.E(core.CodeDBBackupFailed, err)
	}
	if _, err := d.write.ExecContext(ctx, "VACUUM INTO ?", dest); err != nil {
		return "", core.E(core.CodeDBBackupFailed, err)
	}
	return dest, nil
}
