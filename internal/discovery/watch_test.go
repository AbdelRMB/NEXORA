package discovery

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
)

func TestWatcherReportsRepositoryChanges(t *testing.T) {
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a"})
	bus := core.NewBus(core.SystemClock{})
	t.Cleanup(bus.Close)
	events, unsubscribe := bus.Subscribe(core.Names(EventRepositoryChanged), 16)
	defer unsubscribe()
	w, err := NewWatcher(bus, nil, 50*time.Millisecond)
	if err != nil {
		t.Fatal(err)
	}
	defer w.Close()
	w.Sync([]WatchTarget{{ProjectID: "p1", Path: r.Dir, GitDir: filepath.Join(r.Dir, ".git")}})
	if w.Watched() != 3 {
		t.Fatalf("%d folders watched, want 3 (tree, .git, refs/heads)", w.Watched())
	}

	next := func(what string) RepositoryChanged {
		t.Helper()
		select {
		case e := <-events:
			return e.Payload.(RepositoryChanged)
		case <-time.After(5 * time.Second):
			t.Fatalf("no event after %s", what)
			return RepositoryChanged{}
		}
	}
	quiet := func(what string) {
		t.Helper()
		select {
		case e := <-events:
			t.Fatalf("unexpected event after %s: %+v", what, e.Payload)
		case <-time.After(300 * time.Millisecond):
		}
	}

	// A commit writes several files: they are grouped. On a loaded machine
	// git may take longer than the debounce between two writes: a second
	// event for the same repository is then accepted, nothing else.
	r.Commit("second", map[string]string{"b.txt": "b"})
	if c := next("a commit"); c.ProjectID != "p1" || !c.Git {
		t.Errorf("commit: %+v", c)
	}
	for drained := false; !drained; {
		select {
		case e := <-events:
			if c := e.Payload.(RepositoryChanged); c.ProjectID != "p1" || !c.Git || c.Markers {
				t.Fatalf("unexpected event after a commit: %+v", c)
			}
		case <-time.After(300 * time.Millisecond):
			drained = true
		}
	}

	// An ordinary file changes nothing; a marker does.
	if err := os.WriteFile(r.Path("notes.txt"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	quiet("an ordinary file")
	if err := os.WriteFile(r.Path("package.json"), []byte("{}"), 0o600); err != nil {
		t.Fatal(err)
	}
	if c := next("package.json"); !c.Markers {
		t.Errorf("marker: %+v", c)
	}

	// No longer watched.
	w.Sync(nil)
	if w.Watched() != 0 {
		t.Errorf("%d folders still watched", w.Watched())
	}
	r.Commit("third", nil)
	quiet("unwatching")
}
