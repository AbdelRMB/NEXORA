package git

import (
	"context"
	"database/sql"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
)

func openDB(t *testing.T) *db.DB {
	t.Helper()
	ctx := context.Background()
	d, err := db.Open(ctx, filepath.Join(t.TempDir(), "nexora.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = d.Close() })
	if _, err := db.Migrate(ctx, d, t.TempDir(), core.SystemClock{}); err != nil {
		t.Fatal(err)
	}
	return d
}

func insertRepository(t *testing.T, d *db.DB, id, path string) {
	t.Helper()
	ctx := context.Background()
	if _, err := d.Writer().ExecContext(ctx, `INSERT INTO projects (id, name, path, path_key, source, is_git, created_at, updated_at)
		VALUES (?, ?, ?, ?, 'manual', 1, 1, 1)`, id, filepath.Base(path), path, path); err != nil {
		t.Fatal(err)
	}
	if _, err := d.Writer().ExecContext(ctx, `INSERT INTO git_repositories (id, project_id, kind, git_dir)
		VALUES (?, ?, 'repository', ?)`, "r-"+id, id, filepath.Join(path, ".git")); err != nil {
		t.Fatal(err)
	}
}

type savedStatus struct {
	branch                      sql.NullString
	ahead                       sql.NullInt64
	unborn                      int64
	staged, unstaged, untracked int64
	checked                     sql.NullInt64
	errorCode                   sql.NullString
}

func readSaved(t *testing.T, d *db.DB, id string) savedStatus {
	t.Helper()
	var s savedStatus
	err := d.Writer().QueryRowContext(context.Background(), `SELECT head_branch, ahead, is_unborn, staged_count,
		unstaged_count, untracked_count, status_checked_at, status_error FROM git_repositories WHERE project_id = ?`, id).
		Scan(&s.branch, &s.ahead, &s.unborn, &s.staged, &s.unstaged, &s.untracked, &s.checked, &s.errorCode)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestRefreshAllSavesStatuses(t *testing.T) {
	g := newRealGit(t)
	d := openDB(t)
	bus := core.NewBus(core.SystemClock{})
	t.Cleanup(bus.Close)
	events, unsubscribe := bus.Subscribe(core.Names(EventStatusChanged), 16)
	defer unsubscribe()

	repo := t.TempDir()
	gitCmd(t, repo, "init", "-q")
	if err := os.WriteFile(filepath.Join(repo, "a.txt"), []byte("a"), 0o600); err != nil {
		t.Fatal(err)
	}
	gitCmd(t, repo, "add", ".")
	if err := os.WriteFile(filepath.Join(repo, "b.txt"), []byte("b"), 0o600); err != nil {
		t.Fatal(err)
	}
	plain := t.TempDir() // not a repository any more
	insertRepository(t, d, "p1", repo)
	insertRepository(t, d, "p2", plain)

	s := NewStatuses(g, d, bus, core.SystemClock{}, nil)
	var lastDone, lastTotal int64
	err := s.RefreshAll(context.Background(), 2, func(done, total int64) { lastDone, lastTotal = done, total })
	if err != nil {
		t.Fatal(err)
	}
	if lastDone != 2 || lastTotal != 2 {
		t.Errorf("progress = %d/%d, want 2/2", lastDone, lastTotal)
	}

	ok := readSaved(t, d, "p1")
	if ok.branch.String != "main" || ok.unborn != 1 || ok.staged != 1 || ok.untracked != 1 || ok.ahead.Valid ||
		!ok.checked.Valid || ok.errorCode.Valid {
		t.Errorf("saved status = %+v", ok)
	}
	failed := readSaved(t, d, "p2")
	if failed.errorCode.String != string(core.CodeGitNotARepo) || !failed.checked.Valid {
		t.Errorf("saved error = %+v", failed)
	}

	select {
	case evt := <-events:
		ids := evt.Payload.(StatusChanged).ProjectIDs
		slices.Sort(ids)
		if !slices.Equal(ids, []string{"p1", "p2"}) {
			t.Errorf("event ids = %v", ids)
		}
	case <-time.After(2 * time.Second):
		t.Error("no status event")
	}

	// A successful read clears the saved error.
	gitCmd(t, plain, "init", "-q")
	if _, err := s.Read(context.Background(), "p2"); err != nil {
		t.Fatal(err)
	}
	if got := readSaved(t, d, "p2"); got.errorCode.Valid || got.branch.String != "main" {
		t.Errorf("after Read = %+v", got)
	}
	if _, err := s.Read(context.Background(), "unknown"); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("Read(unknown) = %v, want NOT_FOUND", err)
	}
}
