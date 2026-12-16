package db

import (
	"context"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func openMigrated(t *testing.T, file string, clock core.Clock) *DB {
	t.Helper()
	d, err := Open(context.Background(), file)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := Migrate(context.Background(), d, t.TempDir(), clock); err != nil {
		t.Fatal(err)
	}
	return d
}

func TestBackupsCreateListRotate(t *testing.T) {
	ctx := context.Background()
	clock := core.NewFakeClock(time.Date(2026, 3, 1, 8, 0, 0, 0, time.UTC))
	d := openMigrated(t, filepath.Join(t.TempDir(), "nexora.db"), clock)
	t.Cleanup(func() { _ = d.Close() })
	b := NewBackups(d, t.TempDir(), clock)

	// Daily backups: one per day, the 3 newest kept.
	for range 5 {
		made, err := b.DailyIfDue(ctx, 3)
		if err != nil || !made {
			t.Fatalf("daily: %v, %v", made, err)
		}
		if made, _ := b.DailyIfDue(ctx, 3); made {
			t.Fatal("two daily backups the same day")
		}
		clock.Advance(25 * time.Hour)
	}
	manual, err := b.Create(ctx, BackupManual)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(b.Dir(), "notes.txt"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	list, err := b.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(list) != 4 || list[0].Name != manual.Name || list[0].Size == 0 {
		t.Fatalf("list = %+v", list)
	}
	for _, f := range list[1:] {
		if f.Kind != BackupDaily {
			t.Errorf("kind %s", f.Kind)
		}
	}
	if !ValidBackupName(manual.Name) || ValidBackupName("../nexora.db") || ValidBackupName("notes.txt") {
		t.Error("backup name validation")
	}
}

func TestRestoreReplacesTheDatabaseAtNextStart(t *testing.T) {
	ctx := context.Background()
	clock := core.NewFakeClock(time.Date(2026, 3, 1, 8, 0, 0, 0, time.UTC))
	dataDir, backupDir := t.TempDir(), t.TempDir()
	file := filepath.Join(dataDir, "nexora.db")
	d := openMigrated(t, file, clock)
	b := NewBackups(d, backupDir, clock)
	if _, err := d.write.ExecContext(ctx, `INSERT INTO app_meta (key, value, updated_at) VALUES ('mark', 'before', 1)`); err != nil {
		t.Fatal(err)
	}
	backup, err := b.Create(ctx, BackupManual)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := d.write.ExecContext(ctx, `UPDATE app_meta SET value = 'after' WHERE key = 'mark'`); err != nil {
		t.Fatal(err)
	}
	if err := b.ScheduleRestore(dataDir, "nexora-manual-20000101-000000.db"); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("missing backup: %v", err)
	}
	if err := b.ScheduleRestore(dataDir, "../x.db"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("invalid name: %v", err)
	}
	if err := b.ScheduleRestore(dataDir, backup.Name); err != nil {
		t.Fatal(err)
	}
	if err := d.Close(); err != nil {
		t.Fatal(err)
	}

	clock.Advance(time.Minute)
	restored, err := ApplyPendingRestore(file, backupDir, clock)
	if err != nil || restored != backup.Name {
		t.Fatalf("restore: %q, %v", restored, err)
	}
	d2, err := Open(ctx, file)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = d2.Close() })
	var value string
	if err := d2.read.QueryRowContext(ctx, `SELECT value FROM app_meta WHERE key = 'mark'`).Scan(&value); err != nil || value != "before" {
		t.Errorf("restored value = %q, %v", value, err)
	}
	if err := IntegrityCheck(ctx, d2); err != nil {
		t.Errorf("integrity: %v", err)
	}
	// The replaced database is kept, and the request is done once.
	list, _ := NewBackups(d2, backupDir, clock).List()
	var kept bool
	for _, f := range list {
		kept = kept || f.Kind == BackupBeforeRestore
	}
	if !kept {
		t.Errorf("current database not kept: %+v", list)
	}
	if again, err := ApplyPendingRestore(file, backupDir, clock); err != nil || again != "" {
		t.Errorf("second restore: %q, %v", again, err)
	}
}

func TestIntegrityCheckFindsDamage(t *testing.T) {
	ctx := context.Background()
	file := filepath.Join(t.TempDir(), "nexora.db")
	d := openMigrated(t, file, core.SystemClock{})
	if _, err := d.write.ExecContext(ctx, `CREATE TABLE big (v TEXT) STRICT`); err != nil {
		t.Fatal(err)
	}
	for i := range 300 {
		if _, err := d.write.ExecContext(ctx, `INSERT INTO big VALUES (?)`, string(rune('a'+i%26))+string(make([]byte, 500))); err != nil {
			t.Fatal(err)
		}
	}
	if err := d.Close(); err != nil {
		t.Fatal(err)
	}
	// Overwrite pages in the middle of the file.
	f, err := os.OpenFile(file, os.O_RDWR, 0) //nolint:gosec // test file
	if err != nil {
		t.Fatal(err)
	}
	junk := make([]byte, 8192)
	for i := range junk {
		junk[i] = 0xA5
	}
	if _, err := f.WriteAt(junk, 8192); err != nil {
		t.Fatal(err)
	}
	_ = f.Close()
	d2, err := Open(ctx, file)
	if err != nil {
		t.Skip("damaged file refused at open:", err)
	}
	t.Cleanup(func() { _ = d2.Close() })
	if err := IntegrityCheck(ctx, d2); core.CodeOf(err) != core.CodeDBCorrupted {
		t.Errorf("integrity of a damaged file: %v", err)
	}
}
