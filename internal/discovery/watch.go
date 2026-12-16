package discovery

import (
	"context"
	"log/slog"
	"path/filepath"
	"sync"
	"time"

	"github.com/fsnotify/fsnotify"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

// EventRepositoryChanged is published when a watched repository changed
// on the disk (commit, branch, staging, configuration, project markers).
const EventRepositoryChanged core.EventName = "discovery.repositoryChanged"

// RepositoryChanged is the payload of EventRepositoryChanged.
type RepositoryChanged struct {
	ProjectID string `json:"projectId"`
	// Git is true when Git files changed (HEAD, index, refs, config): the
	// status should be read again.
	Git bool `json:"git"`
	// Markers is true when a project marker changed (package.json,
	// go.mod…): the technologies should be detected again.
	Markers bool `json:"markers"`
}

// WatchTarget is a repository to watch.
type WatchTarget struct {
	ProjectID string
	Path      string // working tree
	GitDir    string // .git folder, or the worktree's folder in the main repository
	CommonDir string // shared folder of a worktree; empty: GitDir
}

// WatchDebounce groups the events of one repository: an operation such as
// a commit writes several files.
const WatchDebounce = 300 * time.Millisecond

// DefaultWatchLimit is the number of repositories watched by default.
const DefaultWatchLimit = 100

// WatchTargets returns the repositories to watch: favourites, then the
// ones opened most recently, limit at most.
func (s *Service) WatchTargets(ctx context.Context, limit int) ([]WatchTarget, error) {
	if limit <= 0 {
		return nil, nil
	}
	rows, err := s.cfg.DB.Read().ListWatchTargets(ctx, int64(limit))
	if err != nil {
		return nil, db.Err(err)
	}
	out := make([]WatchTarget, 0, len(rows))
	for _, r := range rows {
		out = append(out, WatchTarget{ProjectID: r.ID, Path: r.Path, GitDir: r.GitDir, CommonDir: r.CommonDir.String})
	}
	return out, nil
}

// dirKind tells what a watched folder holds.
type dirKind int

const (
	dirWorkTree dirKind = iota // project root: markers
	dirGit                     // HEAD, index, config…
	dirRefs                    // refs/heads: branches
)

type watchedDir struct {
	projectID string
	kind      dirKind
}

// Files of the Git folder whose change matters.
var gitFiles = map[string]bool{
	"HEAD": true, "index": true, "config": true, "packed-refs": true,
	"FETCH_HEAD": true, "MERGE_HEAD": true, "ORIG_HEAD": true,
}

// Watcher watches the key files of a few repositories (not their whole
// tree: fsnotify is not recursive and large trees would be costly), and
// publishes EventRepositoryChanged, debounced per repository.
type Watcher struct {
	bus      *core.Bus
	logger   *slog.Logger
	debounce time.Duration

	mu      sync.Mutex
	fs      *fsnotify.Watcher
	dirs    map[string]watchedDir // folder key -> what it is
	paths   map[string]string     // folder key -> folder as added
	pending map[string]*pendingChange
	done    chan struct{}
}

type pendingChange struct {
	change RepositoryChanged
	timer  *time.Timer
}

// NewWatcher starts a watcher with nothing to watch.
func NewWatcher(bus *core.Bus, logger *slog.Logger, debounce time.Duration) (*Watcher, error) {
	fw, err := fsnotify.NewWatcher()
	if err != nil {
		return nil, err
	}
	w := &Watcher{
		bus: bus, logger: core.ModuleLogger(logger, "discovery"), debounce: debounce, fs: fw,
		dirs: map[string]watchedDir{}, paths: map[string]string{}, pending: map[string]*pendingChange{},
		done: make(chan struct{}),
	}
	go w.loop()
	return w, nil
}

// Sync watches exactly the folders of targets: new ones are added, the
// others removed. A folder that cannot be watched is skipped.
func (w *Watcher) Sync(targets []WatchTarget) {
	want := map[string]watchedDir{}
	paths := map[string]string{}
	add := func(dir string, d watchedDir) {
		if dir == "" {
			return
		}
		clean, err := pathguard.Clean(dir)
		if err != nil {
			return
		}
		key := pathguard.Key(clean)
		if _, ok := want[key]; !ok {
			want[key], paths[key] = d, clean
		}
	}
	for _, t := range targets {
		common := t.CommonDir
		if common == "" {
			common = t.GitDir
		}
		add(t.Path, watchedDir{t.ProjectID, dirWorkTree})
		add(t.GitDir, watchedDir{t.ProjectID, dirGit})
		add(common, watchedDir{t.ProjectID, dirGit})
		add(filepath.Join(common, "refs", "heads"), watchedDir{t.ProjectID, dirRefs})
	}

	w.mu.Lock()
	defer w.mu.Unlock()
	for key, path := range w.paths {
		if _, keep := want[key]; !keep {
			_ = w.fs.Remove(path)
			delete(w.paths, key)
			delete(w.dirs, key)
		}
	}
	for key, d := range want {
		if _, ok := w.dirs[key]; ok {
			w.dirs[key] = d
			continue
		}
		if err := w.fs.Add(paths[key]); err != nil {
			continue // gone, or no access
		}
		w.dirs[key], w.paths[key] = d, paths[key]
	}
}

// Watched returns the number of folders watched.
func (w *Watcher) Watched() int {
	w.mu.Lock()
	defer w.mu.Unlock()
	return len(w.dirs)
}

func (w *Watcher) loop() {
	defer close(w.done)
	for {
		select {
		case ev, ok := <-w.fs.Events:
			if !ok {
				return
			}
			w.handle(ev)
		case err, ok := <-w.fs.Errors:
			if !ok {
				return
			}
			w.logger.Debug("watch error", slog.String("error", err.Error()))
		}
	}
}

func (w *Watcher) handle(ev fsnotify.Event) {
	if ev.Op == fsnotify.Chmod {
		return
	}
	dir, name := filepath.Dir(ev.Name), filepath.Base(ev.Name)
	w.mu.Lock()
	defer w.mu.Unlock()
	d, ok := w.dirs[pathguard.Key(dir)]
	if !ok {
		return
	}
	var git, markers bool
	switch d.kind {
	case dirWorkTree:
		_, markers = projects.MatchMarker(name)
	case dirGit:
		git = gitFiles[name]
	case dirRefs:
		git = true
	}
	if !git && !markers {
		return
	}
	p := w.pending[d.projectID]
	if p == nil {
		p = &pendingChange{change: RepositoryChanged{ProjectID: d.projectID}}
		w.pending[d.projectID] = p
		id := d.projectID
		p.timer = time.AfterFunc(w.debounce, func() { w.fire(id) })
	} else {
		p.timer.Reset(w.debounce)
	}
	p.change.Git = p.change.Git || git
	p.change.Markers = p.change.Markers || markers
}

func (w *Watcher) fire(projectID string) {
	w.mu.Lock()
	p := w.pending[projectID]
	delete(w.pending, projectID)
	w.mu.Unlock()
	if p != nil {
		w.bus.Publish(context.Background(), EventRepositoryChanged, p.change)
	}
}

// Close stops watching.
func (w *Watcher) Close() {
	_ = w.fs.Close()
	<-w.done
	w.mu.Lock()
	for _, p := range w.pending {
		p.timer.Stop()
	}
	w.pending = map[string]*pendingChange{}
	w.mu.Unlock()
}
