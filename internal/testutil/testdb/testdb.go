// Package testdb opens a temporary SQLite database with every migration
// applied, and inserts test data.
package testdb

import (
	"context"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
)

// Open returns a migrated database in a temporary folder, closed at the end
// of the test.
func Open(tb testing.TB) *db.DB {
	tb.Helper()
	return OpenWithClock(tb, core.SystemClock{})
}

// OpenWithClock is Open with the clock used to date the migrations.
func OpenWithClock(tb testing.TB, clock core.Clock) *db.DB {
	tb.Helper()
	ctx := context.Background()
	dir := tb.TempDir()
	d, err := db.Open(ctx, filepath.Join(dir, "nexora.db"))
	if err != nil {
		tb.Fatal(err)
	}
	tb.Cleanup(func() { _ = d.Close() })
	if _, err := db.Migrate(ctx, d, filepath.Join(dir, "backups"), clock); err != nil {
		tb.Fatal(err)
	}
	return d
}

// Exec runs a statement on the write connection and fails the test on error.
func Exec(tb testing.TB, d *db.DB, query string, args ...any) {
	tb.Helper()
	if _, err := d.Writer().ExecContext(context.Background(), query, args...); err != nil {
		tb.Fatalf("%s: %v", query, err)
	}
}
