package discovery

import (
	"context"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/testutil/fstree"
)

func newTestWalker(root string) (*walker, *[]string) {
	var found []string
	w := &walker{
		opts: defaultOptions(), matcher: NewMatcher(nil), root: Root{Path: root, Concurrency: 1},
		stats: &counters{}, gate: func(ctx context.Context) error { return ctx.Err() },
		emit: func(c Candidate) { found = append(found, c.Path) },
	}
	return w, &found
}

func TestSlowNetworkReadsAreSkipped(t *testing.T) {
	tr := fstree.New(t)
	tr.Repo("fast/app", fstree.RepoOptions{}).Repo("slow/app", fstree.RepoOptions{})
	w, found := newTestWalker(tr.Root)
	w.readTimeout = 50 * time.Millisecond
	release := make(chan struct{})
	t.Cleanup(func() { close(release) })
	w.list = func(path string) ([]fs.DirEntry, error) {
		if strings.HasSuffix(path, "slow") {
			<-release // a network drive that does not answer
		}
		return os.ReadDir(path)
	}
	start := time.Now()
	if err := w.walk(context.Background()); err != nil {
		t.Fatal(err)
	}
	if time.Since(start) > 5*time.Second {
		t.Fatalf("walk blocked %v", time.Since(start))
	}
	if len(*found) != 1 || !strings.HasSuffix(filepath.ToSlash((*found)[0]), "fast/app") {
		t.Errorf("found %v", *found)
	}
	if w.stats.errors.Load() != 1 || w.lost.Load() {
		t.Errorf("errors %d, lost %v", w.stats.errors.Load(), w.lost.Load())
	}
}

func TestWalkStopsWhenTheDriveIsLost(t *testing.T) {
	tr := fstree.New(t)
	for _, d := range []string{"a", "b", "c", "d"} {
		tr.Repo(d+"/x/app", fstree.RepoOptions{})
	}
	w, _ := newTestWalker(tr.Root)
	gone := tr.Root + "-gone"
	var reads int
	w.list = func(path string) ([]fs.DirEntry, error) {
		reads++
		if reads == 2 {
			// The drive is unplugged while the walk runs.
			if err := os.Rename(tr.Root, gone); err != nil {
				t.Fatal(err)
			}
			t.Cleanup(func() { _ = os.Rename(gone, tr.Root) })
		}
		return os.ReadDir(path)
	}
	if err := w.walk(context.Background()); err != nil {
		t.Fatal(err)
	}
	if !w.lost.Load() {
		t.Error("lost drive not detected")
	}
	if reads > 4 {
		t.Errorf("%d folders read after the drive was lost", reads)
	}
}

func TestTimeoutsInARowMeanALostDrive(t *testing.T) {
	tr := fstree.New(t)
	for _, d := range []string{"a", "b", "c", "d", "e"} {
		tr.Dir(d)
	}
	w, _ := newTestWalker(tr.Root)
	w.readTimeout = 20 * time.Millisecond
	release := make(chan struct{})
	t.Cleanup(func() { close(release) })
	w.list = func(path string) ([]fs.DirEntry, error) {
		if path != tr.Root {
			<-release
		}
		return os.ReadDir(path)
	}
	if err := w.walk(context.Background()); err != nil {
		t.Fatal(err)
	}
	if !w.lost.Load() || w.stats.errors.Load() != maxTimeouts {
		t.Errorf("lost %v after %d timeouts", w.lost.Load(), w.stats.errors.Load())
	}
}
