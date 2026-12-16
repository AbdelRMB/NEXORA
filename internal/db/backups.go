package db

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// BackupKind tells why a backup was made.
type BackupKind string

// Backup kinds, part of the file name.
const (
	BackupDaily         BackupKind = "daily"
	BackupManual        BackupKind = "manual"
	BackupMigration     BackupKind = "migration"     // before an upgrade of the schema
	BackupBeforeRestore BackupKind = "beforeRestore" // the database replaced by a restore
)

// BackupFile is one backup of the folder.
type BackupFile struct {
	Name      string     `json:"name"`
	Kind      BackupKind `json:"kind"`
	CreatedAt int64      `json:"createdAt"` // Unix milliseconds
	Size      int64      `json:"size"`      // bytes
}

// backupName matches the files of the backups folder: the kinds above, and
// the migration backups "nexora-v<version>-<time>.db".
var backupName = regexp.MustCompile(`^nexora-(daily|manual|beforeRestore|v\d+)-(\d{8}-\d{6})\.db$`)

const backupTimeLayout = "20060102-150405"

// ValidBackupName reports whether name is the name of a backup file (and
// nothing else: no folder, no other file).
func ValidBackupName(name string) bool { return backupName.MatchString(name) }

func parseBackupName(name string) (BackupKind, time.Time, bool) {
	m := backupName.FindStringSubmatch(name)
	if m == nil {
		return "", time.Time{}, false
	}
	at, err := time.ParseInLocation(backupTimeLayout, m[2], time.UTC)
	if err != nil {
		return "", time.Time{}, false
	}
	kind := BackupKind(m[1])
	if strings.HasPrefix(m[1], "v") {
		kind = BackupMigration
	}
	return kind, at, true
}

// Backups manages the copies of the database in a folder.
type Backups struct {
	db    *DB
	dir   string
	clock core.Clock
}

// NewBackups returns the manager of the backups of d in dir.
func NewBackups(d *DB, dir string, clock core.Clock) *Backups {
	return &Backups{db: d, dir: dir, clock: clock}
}

// Dir is the folder of the backups.
func (b *Backups) Dir() string { return b.dir }

// List returns the backups, newest first.
func (b *Backups) List() ([]BackupFile, error) {
	entries, err := os.ReadDir(b.dir)
	if errors.Is(err, os.ErrNotExist) {
		return []BackupFile{}, nil
	}
	if err != nil {
		return nil, core.E(core.CodeDBBackupFailed, err)
	}
	out := []BackupFile{}
	for _, e := range entries {
		kind, at, ok := parseBackupName(e.Name())
		if !ok || !e.Type().IsRegular() {
			continue
		}
		info, err := e.Info()
		if err != nil {
			continue
		}
		out = append(out, BackupFile{Name: e.Name(), Kind: kind, CreatedAt: at.UnixMilli(), Size: info.Size()})
	}
	slices.SortFunc(out, func(a, c BackupFile) int {
		if a.CreatedAt != c.CreatedAt {
			return int(c.CreatedAt - a.CreatedAt)
		}
		return strings.Compare(c.Name, a.Name)
	})
	return out, nil
}

// Create writes a backup of the given kind and returns it.
func (b *Backups) Create(ctx context.Context, kind BackupKind) (BackupFile, error) {
	now := b.clock.Now().UTC()
	name := "nexora-" + string(kind) + "-" + now.Format(backupTimeLayout) + ".db"
	dest := filepath.Join(b.dir, name)
	if _, err := os.Stat(dest); err == nil {
		return BackupFile{}, core.E(core.CodeDBBackupFailed, errors.New("a backup of this second exists"))
	}
	if _, err := Backup(ctx, b.db, dest); err != nil {
		return BackupFile{}, err
	}
	info, err := os.Stat(dest)
	if err != nil {
		return BackupFile{}, core.E(core.CodeDBBackupFailed, err)
	}
	return BackupFile{Name: name, Kind: kind, CreatedAt: now.Truncate(time.Second).UnixMilli(), Size: info.Size()}, nil
}

// Rotate keeps the keep newest backups of kind and deletes the others.
func (b *Backups) Rotate(kind BackupKind, keep int) error {
	list, err := b.List()
	if err != nil {
		return err
	}
	kept := 0
	for _, f := range list {
		if f.Kind != kind {
			continue
		}
		kept++
		if kept > keep {
			if err := os.Remove(filepath.Join(b.dir, f.Name)); err != nil && !errors.Is(err, os.ErrNotExist) {
				return core.E(core.CodeDBBackupFailed, err)
			}
		}
	}
	return nil
}

// DailyIfDue makes the daily backup when the last one is more than a day
// old (or missing), then keeps the keep newest. It reports whether a backup
// was made.
func (b *Backups) DailyIfDue(ctx context.Context, keep int) (bool, error) {
	list, err := b.List()
	if err != nil {
		return false, err
	}
	now := b.clock.Now()
	for _, f := range list {
		if f.Kind == BackupDaily && now.Sub(time.UnixMilli(f.CreatedAt)) < 24*time.Hour {
			return false, nil
		}
	}
	if _, err := b.Create(ctx, BackupDaily); err != nil {
		return false, err
	}
	return true, b.Rotate(BackupDaily, keep)
}

// restoreMarker is the file, next to the database, that asks the next start
// to restore a backup.
const restoreMarker = "restore.json"

type pendingRestore struct {
	Backup string `json:"backup"`
}

// ScheduleRestore asks the next start of the application to replace the
// database (in dataDir) by the backup name, which must exist.
func (b *Backups) ScheduleRestore(dataDir, name string) error {
	if !ValidBackupName(name) {
		return core.E(core.CodeInvalidArgument, nil, "field", "name")
	}
	if _, err := os.Stat(filepath.Join(b.dir, name)); err != nil {
		return core.E(core.CodeNotFound, err, "backup", name)
	}
	data, err := json.Marshal(pendingRestore{Backup: name})
	if err != nil {
		return core.E(core.CodeInternal, err)
	}
	if err := os.WriteFile(filepath.Join(dataDir, restoreMarker), data, 0o600); err != nil {
		return core.E(core.CodeDBBackupFailed, err)
	}
	return nil
}

// ApplyPendingRestore replaces the database file dbFile by the backup asked
// by ScheduleRestore, before the database is opened. The current database
// is kept in backupDir (kind beforeRestore). It returns the name of the
// restored backup, or "" when none was asked. A request for a missing or
// invalid backup is dropped.
func ApplyPendingRestore(dbFile, backupDir string, clock core.Clock) (string, error) {
	marker := filepath.Join(filepath.Dir(dbFile), restoreMarker)
	data, err := os.ReadFile(marker) //nolint:gosec // file written by ScheduleRestore in the data folder
	if errors.Is(err, os.ErrNotExist) {
		return "", nil
	}
	if err != nil {
		return "", core.E(core.CodeDBBackupFailed, err)
	}
	var req pendingRestore
	_ = json.Unmarshal(data, &req)
	_ = os.Remove(marker) // asked once, whatever happens
	src := filepath.Join(backupDir, req.Backup)
	if !ValidBackupName(req.Backup) {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "backup")
	}
	if _, err := os.Stat(src); err != nil {
		return "", core.E(core.CodeNotFound, err, "backup", req.Backup)
	}
	// Keep the current database (and its WAL files) next to the backups.
	if _, err := os.Stat(dbFile); err == nil {
		kept := filepath.Join(backupDir, "nexora-"+string(BackupBeforeRestore)+"-"+clock.Now().UTC().Format(backupTimeLayout)+".db")
		if err := os.MkdirAll(backupDir, 0o700); err != nil {
			return "", core.E(core.CodeDBBackupFailed, err)
		}
		if err := os.Rename(dbFile, kept); err != nil {
			return "", core.E(core.CodeDBBackupFailed, err)
		}
		for _, suffix := range []string{"-wal", "-shm"} {
			if _, err := os.Stat(dbFile + suffix); err == nil {
				_ = os.Rename(dbFile+suffix, kept+suffix)
			}
		}
	}
	if err := copyFile(src, dbFile); err != nil {
		return "", core.E(core.CodeDBBackupFailed, err)
	}
	return req.Backup, nil
}

func copyFile(src, dst string) error {
	in, err := os.Open(src) //nolint:gosec // backup chosen among the files of the backups folder
	if err != nil {
		return err
	}
	defer in.Close()                                                       //nolint:errcheck // read only
	out, err := os.OpenFile(dst, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600) //nolint:gosec // database file of the application
	if err != nil {
		return err
	}
	if _, err := io.Copy(out, in); err != nil {
		_ = out.Close()
		return err
	}
	return out.Close()
}

// IntegrityCheck runs PRAGMA integrity_check and returns an error describing
// the first problems when the database is damaged.
func IntegrityCheck(ctx context.Context, d *DB) error {
	rows, err := d.read.QueryContext(ctx, "PRAGMA integrity_check(20)")
	if err != nil {
		return core.E(core.CodeDBCorrupted, err)
	}
	defer rows.Close() //nolint:errcheck // read only
	var problems []string
	for rows.Next() {
		var line string
		if err := rows.Scan(&line); err != nil {
			return core.E(core.CodeDBCorrupted, err)
		}
		if line != "ok" {
			problems = append(problems, line)
		}
	}
	if err := rows.Err(); err != nil {
		return core.E(core.CodeDBCorrupted, err)
	}
	if len(problems) > 0 {
		return core.E(core.CodeDBCorrupted, errors.New(strings.Join(problems, "; ")))
	}
	return nil
}
