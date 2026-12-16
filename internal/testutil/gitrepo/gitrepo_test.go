package gitrepo

import (
	"os"
	"strings"
	"testing"
)

func TestHistory(t *testing.T) {
	r := New(t)
	first := r.Commit("first", map[string]string{"a.txt": "a\n", "dossier/été 日本.txt": "unicode\n"})
	r.Branch("feature").Checkout("feature")
	r.Commit("feature", map[string]string{"b.txt": "b\n"})
	r.Checkout("main")
	r.Commit("main change", map[string]string{"a.txt": "a2\n"})
	merge := r.Merge("feature")
	if r.Git("rev-list", "--parents", "-n", "1", merge) == merge {
		t.Error("not a merge commit")
	}
	r.Rename("a.txt", "moved/a.txt")
	r.Binary("img.bin", 1024)
	r.CRLF("win.txt", "one", "two")

	if got := r.Git("log", "--format=%s", "-n", "1"); got != "crlf win.txt" {
		t.Errorf("last commit = %q", got)
	}
	if !strings.Contains(r.Git("ls-files", "-z"), "moved/a.txt") {
		t.Error("rename missing")
	}
	if numstat := r.Git("diff", "--numstat", "HEAD~2", "HEAD~1"); !strings.HasPrefix(numstat, "-\t-\t") {
		t.Errorf("binary numstat = %q", numstat)
	}
	b, err := os.ReadFile(r.Path("win.txt"))
	if err != nil || string(b) != "one\r\ntwo\r\n" {
		t.Errorf("CRLF file = %q, %v", b, err)
	}

	// Fixed identity and dates: the same history gives the same IDs.
	again := New(t).Commit("first", map[string]string{"a.txt": "a\n", "dossier/été 日本.txt": "unicode\n"})
	if again != first {
		t.Errorf("commit IDs differ: %s / %s", first, again)
	}
}

func TestConflict(t *testing.T) {
	r := New(t)
	r.Commit("init", nil)
	r.Conflict("c.txt")
	if status := r.Git("status", "--porcelain"); !strings.HasPrefix(status, "UU c.txt") {
		t.Errorf("status = %q", status)
	}
}

func TestRemoteSubmoduleWorktree(t *testing.T) {
	remote := NewBare(t)
	r := New(t)
	r.Commit("init", map[string]string{"a.txt": "a"})
	r.Remote("origin", remote, true)
	if up := r.Git("rev-parse", "--abbrev-ref", "@{upstream}"); up != "origin/main" {
		t.Errorf("upstream = %q", up)
	}
	clone := remote.Clone()
	if clone.Head() != r.Head() {
		t.Error("clone differs")
	}

	lib := New(t)
	lib.Commit("lib", map[string]string{"lib.go": "package lib"})
	r.Submodule("libs/lib", lib)
	if !strings.Contains(r.Git("submodule", "status"), "libs/lib") {
		t.Error("submodule missing")
	}

	wt := r.Worktree("feature")
	if branch := wt.Git("branch", "--show-current"); branch != "feature" {
		t.Errorf("worktree branch = %q", branch)
	}
}
