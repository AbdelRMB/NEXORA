package db

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

func openTestDB(tb testing.TB) *DB {
	tb.Helper()
	// A space and a '#' check that the path is escaped correctly in the DSN.
	path := filepath.Join(tb.TempDir(), "dir with space#1", "nexora.db")
	if err := mkdirAll(filepath.Dir(path)); err != nil {
		tb.Fatal(err)
	}
	d, err := Open(context.Background(), path)
	if err != nil {
		tb.Fatal(err)
	}
	tb.Cleanup(func() { _ = d.Close() })
	return d
}

var testClock = core.NewFakeClock(time.Date(2026, 3, 1, 12, 0, 0, 0, time.UTC))

func TestOpenAppliesPragmas(t *testing.T) {
	t.Parallel()
	d := openTestDB(t)
	ctx := context.Background()
	for name, pool := range map[string]*sql.DB{"write": d.write, "read": d.read} {
		var journal string
		var foreignKeys, tempStore int
		if err := pool.QueryRowContext(ctx, "PRAGMA journal_mode").Scan(&journal); err != nil {
			t.Fatal(err)
		}
		if err := pool.QueryRowContext(ctx, "PRAGMA foreign_keys").Scan(&foreignKeys); err != nil {
			t.Fatal(err)
		}
		if err := pool.QueryRowContext(ctx, "PRAGMA temp_store").Scan(&tempStore); err != nil {
			t.Fatal(err)
		}
		if journal != "wal" || foreignKeys != 1 || tempStore != 2 {
			t.Errorf("%s pool: journal=%q foreign_keys=%d temp_store=%d", name, journal, foreignKeys, tempStore)
		}
	}
	if _, err := d.read.ExecContext(ctx, "CREATE TABLE x (a)"); err == nil {
		t.Error("the read pool accepted a write")
	}
}

func TestMigrateFreshDatabase(t *testing.T) {
	t.Parallel()
	d := openTestDB(t)
	ctx := context.Background()
	backups := t.TempDir()

	res, err := Migrate(ctx, d, backups, testClock)
	if err != nil {
		t.Fatal(err)
	}
	latest, _ := LatestVersion()
	if res.From != 0 || res.To != latest || res.Backup != "" {
		t.Errorf("result = %+v, want 0 -> %d without backup", res, latest)
	}
	again, err := Migrate(ctx, d, backups, testClock)
	if err != nil || again.From != latest || again.Backup != "" {
		t.Fatalf("second Migrate: %+v %v", again, err)
	}

	q := d.Read()
	if _, err := q.GetMeta(ctx, "missing"); core.CodeOf(Err(err)) != core.CodeNotFound {
		t.Errorf("GetMeta(missing) error = %v, want NOT_FOUND", err)
	}
	for _, value := range []string{"first", "second"} {
		if err := d.Tx(ctx, func(q *sqlc.Queries) error {
			return q.SetMeta(ctx, sqlc.SetMetaParams{Key: "k", Value: value})
		}); err != nil {
			t.Fatal(err)
		}
	}
	if got, err := q.GetMeta(ctx, "k"); err != nil || got != "second" {
		t.Errorf("GetMeta = %q, %v; want second", got, err)
	}
}

func TestTxRollsBack(t *testing.T) {
	t.Parallel()
	d := openTestDB(t)
	ctx := context.Background()
	if _, err := Migrate(ctx, d, t.TempDir(), testClock); err != nil {
		t.Fatal(err)
	}
	boom := errors.New("boom")
	err := d.Tx(ctx, func(q *sqlc.Queries) error {
		if err := q.UpsertSetting(ctx, sqlc.UpsertSettingParams{Key: "a", ValueJson: "1", UpdatedAt: 1}); err != nil {
			return err
		}
		return boom
	})
	if !errors.Is(err, boom) {
		t.Fatalf("got %v", err)
	}
	func() {
		defer func() { _ = recover() }()
		_ = d.Tx(ctx, func(q *sqlc.Queries) error {
			_ = q.UpsertSetting(ctx, sqlc.UpsertSettingParams{Key: "b", ValueJson: "1", UpdatedAt: 1})
			panic("boom")
		})
	}()
	rows, err := d.Read().ListSettings(ctx)
	if err != nil || len(rows) != 0 {
		t.Fatalf("rows %v %v", rows, err)
	}
	// Foreign keys are enforced.
	_, err = d.write.ExecContext(ctx, "INSERT INTO project_tags (project_id, tag_id) VALUES ('x', 'y')")
	if core.CodeOf(Err(err)) != core.CodeConflict {
		t.Fatalf("foreign key not enforced: %v", err)
	}
}

// Every released schema version must upgrade to the latest one, with a
// backup of the previous database.
func TestMigrateFromEveryPreviousVersion(t *testing.T) {
	t.Parallel()
	latest, _ := LatestVersion()
	for from := int64(1); from < latest; from++ {
		d := openTestDB(t)
		ctx := context.Background()
		p, err := provider(d)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := p.UpTo(ctx, from); err != nil {
			t.Fatal(err)
		}
		if _, err := d.write.ExecContext(ctx, "INSERT INTO app_meta (key, value) VALUES ('marker', 'kept')"); err != nil {
			t.Fatal(err)
		}
		backups := t.TempDir()
		res, err := Migrate(ctx, d, backups, testClock)
		if err != nil {
			t.Fatalf("from v%d: %v", from, err)
		}
		if res.From != from || res.To != latest || res.Backup == "" {
			t.Fatalf("from v%d: %+v", from, res)
		}
		if got, err := d.Read().GetMeta(ctx, "marker"); err != nil || got != "kept" {
			t.Fatalf("data lost: %q %v", got, err)
		}
		backup, err := Open(ctx, res.Backup)
		if err != nil {
			t.Fatal(err)
		}
		bp, _ := provider(backup)
		if v, err := bp.GetDBVersion(ctx); err != nil || v != from {
			t.Fatalf("backup version %d %v", v, err)
		}
		_ = backup.Close()
	}
}

func TestNewerDatabaseIsNeverModified(t *testing.T) {
	t.Parallel()
	d := openTestDB(t)
	ctx := context.Background()
	if _, err := Migrate(ctx, d, t.TempDir(), testClock); err != nil {
		t.Fatal(err)
	}
	if _, err := d.write.ExecContext(ctx, "INSERT INTO goose_db_version (version_id, is_applied) VALUES (999, 1)"); err != nil {
		t.Fatal(err)
	}
	var before int
	_ = d.write.QueryRowContext(ctx, "PRAGMA data_version").Scan(&before)
	backups := t.TempDir()
	_, err := Migrate(ctx, d, backups, testClock)
	if core.CodeOf(err) != core.CodeDBNewerThanApp {
		t.Fatalf("got %v", err)
	}
	var count int
	_ = d.write.QueryRowContext(ctx, "SELECT count(*) FROM goose_db_version").Scan(&count)
	entries, _ := os.ReadDir(backups)
	if len(entries) != 0 {
		t.Fatal("a backup was written for a newer database")
	}
	if appErr := core.AsAppError(err); appErr.Params["version"] != "999" {
		t.Fatalf("params %v", appErr.Params)
	}
}

func TestFTS5Available(t *testing.T) {
	t.Parallel()
	d := openTestDB(t)
	if _, err := d.write.Exec("CREATE VIRTUAL TABLE t USING fts5(body)"); err != nil {
		t.Fatalf("FTS5 unavailable: %v", err)
	}
}

// BenchmarkInsert measures single-row inserts inside one transaction.
func BenchmarkInsert(b *testing.B) {
	conn := openTestDB(b).write
	if _, err := conn.Exec("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)"); err != nil {
		b.Fatal(err)
	}
	tx, err := conn.Begin()
	if err != nil {
		b.Fatal(err)
	}
	stmt, err := tx.Prepare("INSERT INTO items (name) VALUES (?)")
	if err != nil {
		b.Fatal(err)
	}
	b.ResetTimer()
	for i := range b.N {
		if _, err := stmt.Exec(fmt.Sprintf("project-%d", i)); err != nil {
			b.Fatal(err)
		}
	}
	b.StopTimer()
	if err := tx.Commit(); err != nil {
		b.Fatal(err)
	}
}

// BenchmarkFTS5Query measures a prefix search over 10 000 indexed rows.
func BenchmarkFTS5Query(b *testing.B) {
	conn := openTestDB(b).write
	if _, err := conn.Exec("CREATE VIRTUAL TABLE docs USING fts5(title, body)"); err != nil {
		b.Fatal(err)
	}
	tx, err := conn.Begin()
	if err != nil {
		b.Fatal(err)
	}
	for i := range 10_000 {
		if _, err := tx.Exec("INSERT INTO docs VALUES (?, ?)",
			fmt.Sprintf("note %d", i),
			fmt.Sprintf("refactor the git service module %d and review pull request %d", i, i%97)); err != nil {
			b.Fatal(err)
		}
	}
	if err := tx.Commit(); err != nil {
		b.Fatal(err)
	}
	b.ResetTimer()
	for range b.N {
		rows, err := conn.Query("SELECT rowid FROM docs WHERE docs MATCH 'refact* AND pull' LIMIT 50")
		if err != nil {
			b.Fatal(err)
		}
		for rows.Next() {
		}
		if err := rows.Close(); err != nil {
			b.Fatal(err)
		}
	}
}
