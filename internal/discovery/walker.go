package discovery

import (
	"context"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"sync"
	"sync/atomic"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

// gateEvery is how many folders a worker lists between two pause checks.
const gateEvery = 32

// walkMode tells what a folder may contain.
type walkMode uint8

const (
	modeAll       walkMode = iota // repositories and projects
	modeReposOnly                 // inside a project: repositories only
)

type workItem struct {
	path      string
	depth     int
	mode      walkMode
	inProject bool // parent is a project or repository: build outputs are skipped
}

// queue is a LIFO stack of folders shared by the workers of one root.
// Depth-first order keeps the stack small on deep trees.
type queue struct {
	mu     sync.Mutex
	cond   *sync.Cond
	items  []workItem
	active int // items being processed
	closed bool
}

func newQueue(first workItem) *queue {
	q := &queue{items: []workItem{first}}
	q.cond = sync.NewCond(&q.mu)
	return q
}

func (q *queue) push(items []workItem) {
	if len(items) == 0 {
		return
	}
	q.mu.Lock()
	q.items = append(q.items, items...)
	q.mu.Unlock()
	q.cond.Broadcast()
}

// pop returns the next folder, waiting while other workers may still add
// some. ok is false when the walk is over or closed.
func (q *queue) pop() (workItem, bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	for len(q.items) == 0 && q.active > 0 && !q.closed {
		q.cond.Wait()
	}
	if q.closed || len(q.items) == 0 {
		return workItem{}, false
	}
	it := q.items[len(q.items)-1]
	q.items = q.items[:len(q.items)-1]
	q.active++
	return it, true
}

func (q *queue) done() {
	q.mu.Lock()
	q.active--
	finished := q.active == 0 && len(q.items) == 0
	q.mu.Unlock()
	if finished {
		q.cond.Broadcast()
	}
}

func (q *queue) close() {
	q.mu.Lock()
	q.closed = true
	q.mu.Unlock()
	q.cond.Broadcast()
}

// walker walks one root with several workers.
type walker struct {
	opts    Options
	matcher *Matcher
	root    Root
	skip    map[string]bool // path keys of folders walked as other roots
	stats   *counters
	emit    func(Candidate)
	// gate blocks while the scan is paused and returns an error once it is
	// cancelled.
	gate func(context.Context) error

	visited sync.Map // FileID → struct{}: loop detection when following links

	// readTimeout bounds one folder read on a network drive (0: none).
	readTimeout time.Duration
	// timeouts counts the reads in a row that timed out.
	timeouts atomic.Int32
	// lost is set when the drive of the root disappeared; abort then stops
	// the walk.
	lost  atomic.Bool
	abort func()
	// list reads a folder: os.ReadDir, replaced by tests.
	list func(string) ([]fs.DirEntry, error)
}

// NetworkReadTimeout bounds one folder read on a network drive.
const NetworkReadTimeout = 10 * time.Second

// maxTimeouts is the number of reads in a row that may time out before the
// drive is considered lost.
const maxTimeouts = 3

var errReadTimeout = errors.New("folder read timed out")

// readDir lists a folder, with the timeout of the walker. A read that
// times out keeps running in the background until the system answers.
func (w *walker) readDir(path string) ([]fs.DirEntry, error) {
	list := w.list
	if list == nil {
		list = os.ReadDir
	}
	if w.readTimeout <= 0 {
		return list(path)
	}
	type result struct {
		entries []fs.DirEntry
		err     error
	}
	ch := make(chan result, 1)
	go func() {
		entries, err := list(path)
		ch <- result{entries, err}
	}()
	timer := time.NewTimer(w.readTimeout)
	defer timer.Stop()
	select {
	case r := <-ch:
		return r.entries, r.err
	case <-timer.C:
		return nil, errReadTimeout
	}
}

// walk lists the root and everything below it. It returns the context
// error when cancelled.
func (w *walker) walk(ctx context.Context) error {
	q := newQueue(workItem{path: w.root.Path})
	stop := context.AfterFunc(ctx, q.close)
	defer stop()
	w.abort = q.close
	var wg sync.WaitGroup
	for range max(1, w.root.Concurrency) {
		wg.Go(func() {
			platform.RunInBackground(func() { w.work(ctx, q) })
		})
	}
	wg.Wait()
	return ctx.Err()
}

func (w *walker) work(ctx context.Context, q *queue) {
	for n := 0; ; n++ {
		// Checked before the first folder too, so that a paused scan does
		// not start listing.
		if n%gateEvery == 0 {
			if err := w.gate(ctx); err != nil {
				q.close()
				return
			}
		}
		it, ok := q.pop()
		if !ok {
			return
		}
		w.visit(it, q)
		q.done()
	}
}

// visit lists one folder, reports what it is and queues its subfolders.
func (w *walker) visit(it workItem, q *queue) {
	w.stats.current.Store(&it.path)
	entries, err := w.readDir(it.path)
	if err != nil {
		w.readError(it.path, err)
		return
	}
	w.timeouts.Store(0)
	w.stats.visited.Add(1)

	byName := make(map[string]fs.DirEntry, len(entries))
	files := make([]fs.DirEntry, 0, len(entries))
	for _, e := range entries {
		byName[e.Name()] = e
		if e.Type().IsRegular() {
			files = append(files, e)
		}
	}
	if _, ignored := byName[IgnoreFile]; ignored && it.depth > 0 {
		w.stats.pruned.Add(1)
		return
	}

	isRepo, isProject := w.detect(it, byName, files)
	if isRepo && !w.opts.NestedRepositories {
		return
	}
	child := workItem{depth: it.depth + 1, mode: it.mode, inProject: isRepo || isProject}
	if isRepo || isProject {
		child.mode = modeReposOnly
	}
	var next []workItem
	for _, e := range entries {
		if e.Name() == ".git" {
			continue
		}
		path := filepath.Join(it.path, e.Name())
		if !w.descend(path, e, child) {
			continue
		}
		c := child
		c.path = path
		next = append(next, c)
	}
	q.push(next)
}

// descend decides whether a folder entry is walked.
func (w *walker) descend(path string, e fs.DirEntry, child workItem) bool {
	typ := e.Type()
	link := typ&fs.ModeSymlink != 0 || typ&fs.ModeIrregular != 0 // symlink, junction, mount point
	if !link && !e.IsDir() {
		return false
	}
	if link && !w.opts.FollowSymlinks {
		w.stats.pruned.Add(1)
		return false
	}
	if child.depth > w.opts.maxDepth() || w.skip[pathguard.Key(path)] {
		w.stats.pruned.Add(1)
		return false
	}
	if _, excluded := w.matcher.MatchDir(path, e.Name(), child.inProject); excluded {
		w.stats.pruned.Add(1)
		return false
	}
	if w.opts.FollowSymlinks {
		if link && !isDir(followed(path)) {
			return false
		}
		// Every folder is identified so that a link back to a parent is
		// recognised.
		id, err := platform.IdentifyFile(path)
		if err != nil {
			w.readError(path, err)
			return false
		}
		if _, seen := w.visited.LoadOrStore(id, struct{}{}); seen {
			w.stats.pruned.Add(1)
			return false
		}
	}
	return true
}

func followed(path string) string {
	if target, err := filepath.EvalSymlinks(path); err == nil {
		return target
	}
	return path
}

// detect reports the repository or project at the folder, if any.
func (w *walker) detect(it workItem, byName map[string]fs.DirEntry, files []fs.DirEntry) (isRepo, isProject bool) {
	var (
		info *GitInfo
		kind Kind
	)
	if dotGit := byName[".git"]; dotGit != nil {
		info, kind, isRepo = detectRepository(it.path, dotGit)
	}
	if !isRepo && w.opts.IncludeBare {
		if info, isRepo = detectBare(it.path, byName); isRepo {
			kind = KindBare
		}
	}
	if isRepo {
		c := w.candidate(it.path, kind, files)
		c.Git = info
		c.LastActivity = lastActivity(info)
		w.stats.repos.Add(1)
		if info.IsGitHub() {
			w.stats.github.Add(1)
		}
		// A repository is never descended into, kept or not. Its
		// submodules, read from .gitmodules, come with it.
		if !w.opts.GitHubOnly || info.IsGitHub() {
			w.emit(c)
			if byName[".gitmodules"] != nil && kind != KindBare {
				for _, sub := range submodules(it.path) {
					sub.VolumeID = w.root.VolumeID
					if !w.opts.SubmodulesAsProjects {
						sub.Parent = it.path
					}
					w.stats.repos.Add(1)
					w.emit(sub)
				}
			}
		}
		return true, false
	}
	if it.mode != modeAll || !w.opts.DetectNonGit || w.opts.GitHubOnly || it.depth == 0 && isVolumeRoot(it.path) {
		return false, false
	}
	c := w.candidate(it.path, KindProject, files)
	if !isProjectDetections(c) {
		return false, false
	}
	w.stats.projects.Add(1)
	w.emit(c)
	return false, true
}

func (w *walker) candidate(path string, kind Kind, files []fs.DirEntry) Candidate {
	name := filepath.Base(path)
	if name == string(filepath.Separator) || name == "." || filepath.VolumeName(path)+`\` == path {
		name = path
	}
	return Candidate{
		Path: path, Name: name, Kind: kind, VolumeID: w.root.VolumeID,
		Technologies: technologies(path, files), Workspace: workspaceOf(path, files),
	}
}

func isVolumeRoot(path string) bool {
	return filepath.Dir(path) == path
}

// readError counts a folder that could not be listed. Nothing is ever
// retried with more privileges.
func (w *walker) readError(path string, err error) {
	switch {
	case errors.Is(err, fs.ErrPermission):
		w.stats.denied.Add(1)
	default:
		w.stats.errors.Add(1)
	}
	w.stats.sample(path)
	// The drive may have gone: unplugged, or network lost.
	lost := errors.Is(err, errReadTimeout) && w.timeouts.Add(1) >= maxTimeouts
	if !lost && !errors.Is(err, fs.ErrPermission) {
		_, statErr := os.Stat(w.root.Path)
		lost = statErr != nil
	}
	if lost && w.lost.CompareAndSwap(false, true) && w.abort != nil {
		w.abort()
	}
}
