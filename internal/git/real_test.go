package git

import (
	"context"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
)

// newRealGit returns a Git that runs the installed git, or skips the test.
func newRealGit(t *testing.T) *Git {
	t.Helper()
	if !gitrepo.Available() {
		t.Skip("git is not installed")
	}
	// The user's configuration must not change the results.
	for k, v := range gitrepo.Env() {
		t.Setenv(k, v)
	}
	return New(process.NewRunner(nil), nil)
}

func status(t *testing.T, g *Git, dir string) Status {
	t.Helper()
	s, err := g.Status(context.Background(), dir)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestStatusWithRealGit(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	info, err := g.Detect(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if !info.Version.AtLeast(MinVersion) || !filepath.IsAbs(info.Path) {
		t.Fatalf("info = %+v", info)
	}

	r := gitrepo.New(t)
	if empty := status(t, g, r.Dir); !empty.Head.Unborn || empty.Head.Branch != "main" || !empty.Clean() {
		t.Errorf("empty repository = %+v", empty)
	}

	r.Commit("init", map[string]string{"a b.txt": "a", "old.txt": "old\nfile\n"})
	r.Write("a b.txt", "b").Write("new.txt", "n").Write("dossier/été 日本.txt", "u")
	r.Git("mv", "old.txt", "renamed.txt")
	s := status(t, g, r.Dir)
	c := s.Counts()
	if s.Head.Unborn || s.Head.Commit != r.Head() || c.Unstaged != 1 || c.Untracked != 2 || c.Staged != 1 {
		t.Errorf("status = %+v, counts = %+v", s, c)
	}
	var renamed bool
	for _, e := range s.Entries {
		renamed = renamed || e.Kind == EntryRenamed && e.Path == "renamed.txt" && e.OrigPath == "old.txt"
	}
	if !renamed {
		t.Errorf("rename not reported: %+v", s.Entries)
	}

	r.Git("checkout", "-q", "--detach")
	if detached := status(t, g, r.Dir); !detached.Head.Detached || detached.Head.Branch != "" {
		t.Errorf("detached = %+v", detached.Head)
	}

	if _, err := g.Status(ctx, t.TempDir()); core.CodeOf(err) != core.CodeGitNotARepo {
		t.Errorf("status of a plain folder: %v, want GIT_NOT_A_REPO", err)
	}
}

func TestStatusAheadBehindConflictsWithRealGit(t *testing.T) {
	g := newRealGit(t)
	remote := gitrepo.NewBare(t)
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a"})
	r.Remote("origin", remote, true)
	other := remote.Clone()
	other.Commit("remote change", map[string]string{"b.txt": "b"})
	other.Git("push", "-q", "origin", "HEAD")
	r.Commit("local 1", nil)
	r.Commit("local 2", nil)
	r.Git("fetch", "-q", "origin")

	s := status(t, g, r.Dir)
	if s.Upstream != "origin/main" || !s.HasAheadBehind || s.Ahead != 2 || s.Behind != 1 {
		t.Errorf("upstream = %q ahead %d behind %d (%v)", s.Upstream, s.Ahead, s.Behind, s.HasAheadBehind)
	}

	r.Conflict("c.txt")
	if c := status(t, g, r.Dir).Counts(); c.Conflicts != 1 {
		t.Errorf("counts during a conflict = %+v", c)
	}
}

func TestStatusSubmoduleAndWorktreeWithRealGit(t *testing.T) {
	g := newRealGit(t)
	lib := gitrepo.New(t)
	lib.Commit("lib", map[string]string{"lib.go": "package lib"})
	r := gitrepo.New(t)
	r.Commit("init", nil)
	r.Submodule("libs/lib", lib)
	// Uncommitted changes inside a submodule are ignored (--ignore-submodules=dirty);
	// a new commit in it is reported.
	gitrepo.At(t, r.Path("libs/lib")).Commit("inside", map[string]string{"lib.go": "package lib // changed"})
	var sub *Entry
	for _, e := range status(t, g, r.Dir).Entries {
		if e.Path == "libs/lib" {
			sub = &e
		}
	}
	if sub == nil || !sub.Submodule.IsSubmodule || !sub.Submodule.CommitChanged {
		t.Errorf("submodule entry = %+v", sub)
	}

	wt := r.Worktree("feature")
	if s := status(t, g, wt.Dir); s.Head.Branch != "feature" || !s.Clean() {
		t.Errorf("worktree status = %+v", s)
	}
}

func TestDetectWithoutGit(t *testing.T) {
	t.Setenv("PATH", t.TempDir())
	g := New(process.NewRunner(nil), nil)
	if _, err := g.Detect(context.Background()); core.CodeOf(err) != core.CodeGitNotInstalled {
		t.Errorf("Detect without git: %v, want GIT_NOT_INSTALLED", err)
	}
}

func TestSetProgram(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	if _, err := g.Detect(ctx); err != nil {
		t.Fatal(err)
	}
	g.SetProgram(filepath.Join(t.TempDir(), "missing-git.exe"))
	if _, err := g.Detect(ctx); core.CodeOf(err) != core.CodeGitNotInstalled {
		t.Errorf("Detect with a missing program: %v, want GIT_NOT_INSTALLED", err)
	}
	g.SetProgram("")
	if _, err := g.Detect(ctx); err != nil {
		t.Errorf("Detect after reset: %v", err)
	}
}
