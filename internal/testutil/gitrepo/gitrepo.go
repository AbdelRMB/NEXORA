// Package gitrepo creates real Git repositories for tests, with the
// installed git: commits, branches, merges, conflicts, renames, binary
// files, CRLF line endings, Unicode names, submodules, worktrees and a
// local bare remote. Tests are skipped when git is not installed.
//
// The user's Git configuration never applies: every command runs with
// GIT_CONFIG_GLOBAL and GIT_CONFIG_SYSTEM pointing nowhere, a fixed
// identity and fixed dates, so commit IDs are reproducible.
package gitrepo

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/process"
)

var runner = process.NewRunner(nil)

// Available reports whether git is installed.
func Available() bool {
	_, err := runner.LookPath("git")
	return err == nil
}

// Repo is a repository in a temporary folder.
type Repo struct {
	tb    testing.TB
	Dir   string
	Bare  bool
	ticks *atomic.Int64 // commit clock, shared by the repositories of a test
}

// New initialises an empty repository on branch "main".
func New(tb testing.TB) *Repo {
	tb.Helper()
	return initRepo(tb, tb.TempDir(), false, new(atomic.Int64))
}

// NewBare initialises an empty bare repository, to be used as a remote.
func NewBare(tb testing.TB) *Repo {
	tb.Helper()
	return initRepo(tb, filepath.Join(tb.TempDir(), "remote.git"), true, new(atomic.Int64))
}

func initRepo(tb testing.TB, dir string, bare bool, ticks *atomic.Int64) *Repo {
	tb.Helper()
	if !Available() {
		tb.Skip("git is not installed")
	}
	if err := os.MkdirAll(dir, 0o750); err != nil {
		tb.Fatal(err)
	}
	r := &Repo{tb: tb, Dir: dir, Bare: bare, ticks: ticks}
	args := []string{"init", "-q", "--initial-branch=main"}
	if bare {
		args = append(args, "--bare")
	}
	r.Git(args...)
	return r
}

// At returns a Repo for an existing folder, to run git in it.
func At(tb testing.TB, dir string) *Repo {
	tb.Helper()
	if !Available() {
		tb.Skip("git is not installed")
	}
	return &Repo{tb: tb, Dir: dir, ticks: new(atomic.Int64)}
}

// Env returns the variables that isolate git from the user's
// configuration. Tests running git themselves (or the code under test)
// should use them too.
func Env() map[string]string {
	return map[string]string{
		"GIT_CONFIG_GLOBAL":   os.DevNull,
		"GIT_CONFIG_SYSTEM":   os.DevNull,
		"GIT_CONFIG_NOSYSTEM": "1",
		"GIT_TERMINAL_PROMPT": "0",
		"GIT_AUTHOR_NAME":     "Test",
		"GIT_AUTHOR_EMAIL":    "test@example.com",
		"GIT_COMMITTER_NAME":  "Test",
		"GIT_COMMITTER_EMAIL": "test@example.com",
		"LC_ALL":              "C",
	}
}

// Git runs git in the repository and returns its standard output, trimmed.
// The test fails if git fails.
func (r *Repo) Git(args ...string) string {
	r.tb.Helper()
	out, err := r.TryGit(args...)
	if err != nil {
		r.tb.Fatalf("git %s: %v", strings.Join(args, " "), err)
	}
	return out
}

// TryGit runs git and returns its output and error, for commands expected
// to fail (a merge with conflicts).
func (r *Repo) TryGit(args ...string) (string, error) {
	r.tb.Helper()
	env := Env()
	date := fmt.Sprintf("@%d +0000", 1767225600+r.ticks.Load()*60) // 2026-01-01, one minute per commit
	env["GIT_AUTHOR_DATE"], env["GIT_COMMITTER_DATE"] = date, date
	full := append([]string{"-c", "core.autocrlf=false", "-c", "protocol.file.allow=always"}, args...)
	res, err := runner.Run(context.Background(), process.Cmd{Program: "git", Args: full, Dir: r.Dir, Env: env})
	if err != nil {
		return strings.TrimSpace(res.Stdout), fmt.Errorf("%w\n%s", err, res.Stderr)
	}
	return strings.TrimSpace(res.Stdout), nil
}

// Path returns the absolute path of a file of the working tree.
func (r *Repo) Path(rel string) string { return filepath.Join(r.Dir, filepath.FromSlash(rel)) }

// Write writes a file of the working tree, creating its folders.
func (r *Repo) Write(rel, content string) *Repo {
	r.tb.Helper()
	return r.WriteBytes(rel, []byte(content))
}

// WriteBytes writes raw bytes, for binary files.
func (r *Repo) WriteBytes(rel string, content []byte) *Repo {
	r.tb.Helper()
	path := r.Path(rel)
	if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil {
		r.tb.Fatal(err)
	}
	if err := os.WriteFile(path, content, 0o600); err != nil {
		r.tb.Fatal(err)
	}
	return r
}

// Commit writes files (path → content), stages everything and commits.
// It returns the commit ID.
func (r *Repo) Commit(message string, files map[string]string) string {
	r.tb.Helper()
	for rel, content := range files {
		r.Write(rel, content)
	}
	r.Git("add", "--all")
	r.ticks.Add(1)
	r.Git("commit", "-q", "--allow-empty", "-m", message)
	return r.Head()
}

// Head returns the ID of the current commit.
func (r *Repo) Head() string {
	r.tb.Helper()
	return r.Git("rev-parse", "HEAD")
}

// Branch creates a branch at the current commit, without switching to it.
func (r *Repo) Branch(name string) *Repo {
	r.tb.Helper()
	r.Git("branch", "--", name)
	return r
}

// Checkout switches to a branch.
func (r *Repo) Checkout(name string) *Repo {
	r.tb.Helper()
	r.Git("switch", "-q", name)
	return r
}

// Merge merges a branch into the current one with a merge commit.
func (r *Repo) Merge(branch string) string {
	r.tb.Helper()
	r.ticks.Add(1)
	r.Git("merge", "-q", "--no-ff", "-m", "Merge "+branch, branch)
	return r.Head()
}

// Conflict leaves the repository in the middle of a merge with a conflict
// on file: the current branch and a new branch "other" change its first
// line differently.
func (r *Repo) Conflict(file string) *Repo {
	r.tb.Helper()
	r.Commit("base of "+file, map[string]string{file: "base\n"})
	current := r.Git("branch", "--show-current")
	r.Branch("other").Checkout("other")
	r.Commit("other change", map[string]string{file: "theirs\n"})
	r.Checkout(current)
	r.Commit("our change", map[string]string{file: "ours\n"})
	if _, err := r.TryGit("merge", "other"); err == nil {
		r.tb.Fatal("merge without conflict")
	}
	return r
}

// Rename renames a tracked file and commits.
func (r *Repo) Rename(from, to string) string {
	r.tb.Helper()
	if dir := filepath.Dir(r.Path(to)); dir != "" {
		if err := os.MkdirAll(dir, 0o750); err != nil {
			r.tb.Fatal(err)
		}
	}
	r.Git("mv", "--", from, to)
	return r.Commit("rename "+from, nil)
}

// Binary commits a binary file of size bytes (with NUL bytes).
func (r *Repo) Binary(rel string, size int) string {
	r.tb.Helper()
	data := make([]byte, size)
	for i := range data {
		data[i] = byte(i % 251)
	}
	r.WriteBytes(rel, data)
	return r.Commit("binary "+rel, nil)
}

// CRLF commits a text file whose lines end with CRLF, stored as is.
func (r *Repo) CRLF(rel string, lines ...string) string {
	r.tb.Helper()
	return r.Commit("crlf "+rel, map[string]string{rel: strings.Join(lines, "\r\n") + "\r\n"})
}

// Remote adds a remote. With push set, the current branch is pushed to it
// and becomes its upstream.
func (r *Repo) Remote(name string, remote *Repo, push bool) *Repo {
	r.tb.Helper()
	r.Git("remote", "add", name, remote.Dir)
	if push {
		r.Git("push", "-q", "-u", name, "HEAD")
	}
	return r
}

// Clone clones the repository into a new temporary folder.
func (r *Repo) Clone() *Repo {
	r.tb.Helper()
	dir := filepath.Join(r.tb.TempDir(), "clone")
	c := &Repo{tb: r.tb, Dir: filepath.Dir(dir), ticks: r.ticks}
	c.Git("clone", "-q", "--", r.Dir, dir)
	c.Dir = dir
	return c
}

// Submodule adds sub as a submodule at path and commits.
func (r *Repo) Submodule(path string, sub *Repo) string {
	r.tb.Helper()
	r.Git("submodule", "add", "-q", "--", sub.Dir, path)
	return r.Commit("add submodule "+path, nil)
}

// Worktree adds a linked worktree on a new branch and returns it.
func (r *Repo) Worktree(branch string) *Repo {
	r.tb.Helper()
	dir := filepath.Join(r.tb.TempDir(), "wt-"+branch)
	r.Git("worktree", "add", "-q", "-b", branch, "--", dir)
	return &Repo{tb: r.tb, Dir: dir, ticks: r.ticks}
}
