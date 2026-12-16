package git

import (
	"context"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// repoLocks serialises the writes of each repository. Reads never take it.
type repoLocks struct {
	mu    sync.Mutex
	repos map[string]chan struct{}
}

// key is the identity of a repository folder (case-insensitive on Windows).
func key(dir string) string {
	k := filepath.Clean(dir)
	if runtime.GOOS == "windows" {
		k = strings.ToLower(k)
	}
	return k
}

// lock waits for the other writes of dir, or for ctx.
func (l *repoLocks) lock(ctx context.Context, dir string) (func(), error) {
	k := key(dir)
	l.mu.Lock()
	if l.repos == nil {
		l.repos = map[string]chan struct{}{}
	}
	ch, ok := l.repos[k]
	if !ok {
		ch = make(chan struct{}, 1)
		l.repos[k] = ch
	}
	l.mu.Unlock()
	select {
	case ch <- struct{}{}:
		return func() { <-ch }, nil
	case <-ctx.Done():
		return nil, core.AsAppError(context.Cause(ctx))
	}
}

// indexLocked reports whether another program holds the index of the
// repository at dir (".git/index.lock"). Worktrees and submodules, whose
// ".git" is a file, are left to git itself.
func indexLocked(dir string) bool {
	_, err := os.Stat(filepath.Join(dir, ".git", "index.lock"))
	return err == nil
}
