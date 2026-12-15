package db

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
)

func openTestDB(tb testing.TB) *sql.DB {
	tb.Helper()
	// A space and a '#' check that the path is escaped correctly in the DSN.
	path := filepath.Join(tb.TempDir(), "dir with space#1", "nexora.db")
	if err := mkdirAll(filepath.Dir(path)); err != nil {
		tb.Fatal(err)
	}
	conn, err := Open(context.Background(), path)
	if err != nil {
		tb.Fatal(err)
	}
	tb.Cleanup(func() { _ = conn.Close() })
	return conn
}

func TestOpenAppliesPragmas(t *testing.T) {
	t.Parallel()
	conn := openTestDB(t)
	ctx := context.Background()

	var journal string
	if err := conn.QueryRowContext(ctx, "PRAGMA journal_mode").Scan(&journal); err != nil {
		t.Fatal(err)
	}
	if journal != "wal" {
		t.Errorf("journal_mode = %q, want wal", journal)
	}
	var foreignKeys int
	if err := conn.QueryRowContext(ctx, "PRAGMA foreign_keys").Scan(&foreignKeys); err != nil {
		t.Fatal(err)
	}
	if foreignKeys != 1 {
		t.Errorf("foreign_keys = %d, want 1", foreignKeys)
	}
}

func TestMigrateAndQueries(t *testing.T) {
	t.Parallel()
	conn := openTestDB(t)
	ctx := context.Background()

	version, err := Migrate(ctx, conn)
	if err != nil {
		t.Fatal(err)
	}
	if version != 1 {
		t.Errorf("schema version = %d, want 1", version)
	}
	// Running the migrations again is a no-op.
	if _, err := Migrate(ctx, conn); err != nil {
		t.Fatalf("second Migrate: %v", err)
	}

	q := sqlc.New(conn)
	if _, err := q.GetMeta(ctx, "missing"); !errors.Is(err, sql.ErrNoRows) {
		t.Errorf("GetMeta(missing) error = %v, want sql.ErrNoRows", err)
	}
	for _, value := range []string{"first", "second"} {
		if err := q.SetMeta(ctx, sqlc.SetMetaParams{Key: "k", Value: value}); err != nil {
			t.Fatal(err)
		}
	}
	got, err := q.GetMeta(ctx, "k")
	if err != nil || got != "second" {
		t.Errorf("GetMeta = %q, %v; want second", got, err)
	}
}

func TestFTS5Available(t *testing.T) {
	t.Parallel()
	conn := openTestDB(t)
	if _, err := conn.Exec("CREATE VIRTUAL TABLE t USING fts5(body)"); err != nil {
		t.Fatalf("FTS5 unavailable: %v", err)
	}
}

// BenchmarkInsert measures single-row inserts inside one transaction.
func BenchmarkInsert(b *testing.B) {
	conn := openTestDB(b)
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
	conn := openTestDB(b)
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
