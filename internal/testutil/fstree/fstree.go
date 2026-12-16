// Package fstree builds synthetic folder trees for the discovery tests:
// repositories (normal, worktree, submodule, bare), projects, dependency
// folders, links and loops, unreadable folders, long paths, and large
// generated trees for benchmarks.
package fstree

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Tree is a folder tree under a temporary root. Paths given to its methods
// are relative to the root and written with "/".
type Tree struct {
	tb   testing.TB
	Root string
}

// New returns an empty tree in a temporary folder removed after the test.
func New(tb testing.TB) *Tree {
	tb.Helper()
	return &Tree{tb: tb, Root: tb.TempDir()}
}

// At returns a tree rooted at an existing folder, for example a folder
// created by another helper.
func At(tb testing.TB, root string) *Tree {
	tb.Helper()
	return &Tree{tb: tb, Root: root}
}

// Path returns the absolute path of rel.
func (t *Tree) Path(rel string) string {
	if rel == "" {
		return t.Root
	}
	return filepath.Join(t.Root, filepath.FromSlash(rel))
}

// Dir creates a folder and its parents.
func (t *Tree) Dir(rel string) *Tree {
	t.tb.Helper()
	if err := os.MkdirAll(t.Path(rel), 0o750); err != nil {
		t.tb.Fatal(err)
	}
	return t
}

// File creates a file and its parent folders.
func (t *Tree) File(rel, content string) *Tree {
	t.tb.Helper()
	t.Dir(filepath.ToSlash(filepath.Dir(filepath.FromSlash(rel))))
	if err := os.WriteFile(t.Path(rel), []byte(content), 0o600); err != nil {
		t.tb.Fatal(err)
	}
	return t
}

// RepoOptions describe a repository created by Repo. The zero value is a
// repository on branch "main" without remote.
type RepoOptions struct {
	Origin   string // URL of the "origin" remote
	Branch   string // default "main"
	Detached string // commit of a detached HEAD, instead of Branch
	Remotes  map[string]string
}

// Repo creates the minimal metadata of a repository at rel: .git/HEAD,
// .git/objects, .git/refs and .git/config. No commit is written: discovery
// reads this metadata without running git.
func (t *Tree) Repo(rel string, opts RepoOptions) *Tree {
	t.tb.Helper()
	t.gitDir(rel+"/.git", opts, false)
	return t
}

// Bare creates a bare repository at rel (usually named "*.git").
func (t *Tree) Bare(rel string) *Tree {
	t.tb.Helper()
	t.gitDir(rel, RepoOptions{}, true)
	return t
}

func (t *Tree) gitDir(rel string, opts RepoOptions, bare bool) {
	t.tb.Helper()
	head := "ref: refs/heads/main\n"
	switch {
	case opts.Detached != "":
		head = opts.Detached + "\n"
	case opts.Branch != "":
		head = "ref: refs/heads/" + opts.Branch + "\n"
	}
	t.File(rel+"/HEAD", head)
	t.Dir(rel + "/objects").Dir(rel + "/refs/heads")
	var cfg strings.Builder
	fmt.Fprintf(&cfg, "[core]\n\tbare = %v\n", bare)
	if opts.Origin != "" {
		fmt.Fprintf(&cfg, "[remote \"origin\"]\n\turl = %s\n", opts.Origin)
	}
	for name, url := range opts.Remotes {
		fmt.Fprintf(&cfg, "[remote %q]\n\turl = %s\n", name, url)
	}
	t.File(rel+"/config", cfg.String())
}

// Worktree creates a linked worktree at rel of the repository at main,
// registered under the given name.
func (t *Tree) Worktree(rel, main, name string) *Tree {
	t.tb.Helper()
	admin := main + "/.git/worktrees/" + name
	t.File(admin+"/HEAD", "0123456789abcdef0123456789abcdef01234567\n")
	t.File(admin+"/commondir", "../..\n")
	t.File(admin+"/gitdir", t.Path(rel+"/.git")+"\n")
	t.File(rel+"/.git", "gitdir: "+t.Path(admin)+"\n")
	return t
}

// Submodule creates a submodule at sub (a path inside parent) whose Git
// folder lives in the parent's .git/modules, as git does.
func (t *Tree) Submodule(parent, sub string, opts RepoOptions) *Tree {
	t.tb.Helper()
	name := filepath.ToSlash(sub)
	t.gitDir(parent+"/.git/modules/"+name, opts, false)
	t.File(parent+"/"+sub+"/.git", "gitdir: "+t.Path(parent+"/.git/modules/"+name)+"\n")
	t.File(parent+"/.gitmodules", fmt.Sprintf("[submodule %q]\n\tpath = %s\n\turl = %s\n", name, name, opts.Origin))
	return t
}

// NodePackage creates a JavaScript project with a package.json and n
// packages in node_modules, each with its own package.json.
func (t *Tree) NodePackage(rel string, n int) *Tree {
	t.tb.Helper()
	t.File(rel+"/package.json", `{"name":"app","dependencies":{"react":"19"}}`)
	for i := range n {
		t.File(fmt.Sprintf("%s/node_modules/pkg-%d/package.json", rel, i), `{"name":"pkg"}`)
	}
	return t
}

// Deep creates a chain of depth folders with names of nameLen characters
// under rel and returns the relative path of the deepest one. With depth
// 12 and nameLen 24 the path is longer than the 260 characters of
// MAX_PATH.
func (t *Tree) Deep(rel string, depth, nameLen int) string {
	t.tb.Helper()
	path := rel
	for i := range depth {
		path += "/" + strings.Repeat(string(rune('a'+i%26)), nameLen)
	}
	t.Dir(path)
	return path
}

// Link creates a link at rel to the folder target: a junction on Windows
// (no privilege needed), a symbolic link elsewhere. It returns false when
// the system refuses links; the test should then skip.
func (t *Tree) Link(rel, target string) bool {
	t.tb.Helper()
	t.Dir(filepath.ToSlash(filepath.Dir(filepath.FromSlash(rel))))
	return dirLink(t.Path(target), t.Path(rel)) == nil
}

// Loop creates a link at rel to one of its ancestors, ancestor.
func (t *Tree) Loop(rel, ancestor string) bool {
	t.tb.Helper()
	return t.Link(rel, ancestor)
}

// Denied makes the folder rel unreadable for the current user, until the
// end of the test. It returns false when the system cannot do it (for
// example when the tests run as root on Unix).
func (t *Tree) Denied(rel string) bool {
	t.tb.Helper()
	t.Dir(rel)
	path := t.Path(rel)
	restore, err := deny(path)
	if err != nil {
		return false
	}
	t.tb.Cleanup(func() { _ = restore() })
	if _, err := os.ReadDir(path); err == nil {
		_ = restore()
		return false
	}
	return true
}
