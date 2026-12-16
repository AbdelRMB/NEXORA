package git

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
)

func TestValidateCloneURL(t *testing.T) {
	for _, ok := range []string{"https://github.com/a/b.git", "git@github.com:a/b.git", "ssh://git@github.com/a/b"} {
		if err := ValidateCloneURL(ok); err != nil {
			t.Errorf("%s refused: %v", ok, err)
		}
	}
	for _, bad := range []string{"", "-uhttps://x", "ext::sh -c touch", "file:///c/x", `C:\repo`, "/tmp/x", "http://x/y", "https://x/y z"} {
		if err := ValidateCloneURL(bad); err == nil {
			t.Errorf("%q accepted", bad)
		}
	}
}

func TestCloneInitAndRemotes(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	src := gitrepo.New(t)
	src.Commit("init", map[string]string{"a.txt": "a\n"})
	parent := t.TempDir()
	dir, err := g.clone(ctx, src.Dir, parent, "copy", nil)
	if err != nil || filepath.Base(dir) != "copy" {
		t.Fatalf("clone = %s, %v", dir, err)
	}
	if _, err := g.clone(ctx, src.Dir, parent, "copy", nil); core.CodeOf(err) != core.CodeConflict {
		t.Fatalf("existing folder = %v", err)
	}
	if _, err := g.Clone(ctx, src.Dir, parent, "other", nil); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("local path = %v", err)
	}
	if err := g.RenameRemote(ctx, dir, "origin", "upstream"); err != nil {
		t.Fatal(err)
	}
	if err := g.AddRemote(ctx, dir, "origin", "https://github.com/me/fork.git"); err != nil {
		t.Fatal(err)
	}
	if err := g.SetRemoteURL(ctx, dir, "origin", "git@github.com:me/renamed.git"); err != nil {
		t.Fatal(err)
	}
	remotes, _ := g.Remotes(ctx, dir)
	if len(remotes) != 2 || remotes[0].Name != "origin" || remotes[0].FetchURL != "git@github.com:me/renamed.git" {
		t.Fatalf("remotes = %+v", remotes)
	}
	fresh, err := g.Init(ctx, parent, "new", "main")
	if err != nil {
		t.Fatal(err)
	}
	if s := status(t, g, fresh); !s.Head.Unborn || s.Head.Branch != "main" {
		t.Fatalf("init = %+v", s)
	}
	if _, err := g.Init(ctx, parent, "../escape", "main"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("escape = %v", err)
	}
}

func TestUndoCherryPickRevertTag(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	remote := gitrepo.NewBare(t)
	r := gitrepo.New(t)
	first := r.Commit("init", map[string]string{"a.txt": "a\n"})
	r.Remote("origin", remote, true)
	// Already pushed: kept.
	if err := g.UndoLastCommit(ctx, r.Dir); core.CodeOf(err) != core.CodeGitCommitPushed {
		t.Fatalf("pushed = %v", err)
	}
	second := r.Commit("second", map[string]string{"b.txt": "b\n"})
	if err := g.UndoLastCommit(ctx, r.Dir); err != nil {
		t.Fatal(err)
	}
	if s := status(t, g, r.Dir); s.Head.Commit != first || s.Counts().Staged != 1 {
		t.Fatalf("undo = %+v", s)
	}
	r.Git("commit", "-q", "-m", "again")
	if err := g.Revert(ctx, r.Dir, r.Head()); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(r.Path("b.txt")); !os.IsNotExist(err) {
		t.Fatal("revert kept the file")
	}
	r.Git("checkout", "-q", "-b", "topic", first)
	if err := g.CherryPick(ctx, r.Dir, second); err == nil {
		// second was undone, its object still exists: applied.
		if _, err := os.Stat(r.Path("b.txt")); err != nil {
			t.Fatal("cherry-pick did not apply")
		}
	}
	if err := g.CreateTag(ctx, r.Dir, "v1.0", first, "First"); err != nil {
		t.Fatal(err)
	}
	if out := r.Git("tag", "-n1"); !strings.Contains(out, "v1.0") {
		t.Fatalf("tags = %s", out)
	}
	if err := g.CreateTag(ctx, r.Dir, "-f", first, ""); core.CodeOf(err) != core.CodeGitRefInvalid {
		t.Fatalf("tag option = %v", err)
	}
}

func TestMergeConflictResolveAndCompare(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "base\n", "c.txt": "c\n"})
	r.Branch("topic").Checkout("topic")
	r.Commit("topic", map[string]string{"a.txt": "topic\n", "t.txt": "t\n"})
	r.Checkout("main")
	r.Commit("main", map[string]string{"a.txt": "main\n"})

	cmp, err := g.CompareBranches(ctx, r.Dir, "main", "topic")
	if err != nil || cmp.Ahead != 1 || cmp.Behind != 1 || len(cmp.Commits) != 1 || len(cmp.Files) != 2 {
		t.Fatalf("compare = %+v, %v", cmp, err)
	}
	if err := g.Merge(ctx, r.Dir, "topic", false); core.CodeOf(err) != core.CodeGitConflict {
		t.Fatalf("merge = %v", err)
	}
	state, _ := g.ReadState(ctx, r.Dir)
	if state.Operation != OperationMerge {
		t.Fatalf("operation = %s", state.Operation)
	}
	if err := g.ResolveConflict(ctx, r.Dir, "a.txt", "theirs"); err != nil {
		t.Fatal(err)
	}
	if data, _ := os.ReadFile(r.Path("a.txt")); string(data) != "topic\n" {
		t.Fatalf("resolved = %q", data)
	}
	if err := g.Continue(ctx, r.Dir, false); err != nil {
		t.Fatal(err)
	}
	if state, _ := g.ReadState(ctx, r.Dir); state.Operation != OperationNone {
		t.Fatalf("still %s", state.Operation)
	}

	// A rebase that conflicts, then aborted.
	r.Checkout("topic")
	r.Commit("topic 2", map[string]string{"c.txt": "topic\n"})
	r.Checkout("main")
	r.Commit("main 2", map[string]string{"c.txt": "main\n"})
	r.Checkout("topic")
	if err := g.Rebase(ctx, r.Dir, "main"); err == nil {
		t.Fatal("rebase without conflict")
	}
	if err := g.Continue(ctx, r.Dir, true); err != nil {
		t.Fatal(err)
	}
	if err := g.Continue(ctx, r.Dir, true); core.CodeOf(err) != core.CodeConflict {
		t.Fatalf("nothing in progress = %v", err)
	}

	// Squash merge leaves the changes staged.
	r.Checkout("main")
	r.Git("reset", "-q", "--hard")
	r.Branch("feature").Checkout("feature")
	r.Commit("f1", map[string]string{"f.txt": "1\n"})
	r.Checkout("main")
	if err := g.Merge(ctx, r.Dir, "feature", true); err != nil {
		t.Fatal(err)
	}
	if c := status(t, g, r.Dir).Counts(); c.Staged != 1 {
		t.Fatalf("squash = %+v", c)
	}
}

func TestIgnoreAndLeftChanges(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	r.Write("debug.log", "x")
	if err := g.Ignore(ctx, r.Dir, "*.log"); err != nil {
		t.Fatal(err)
	}
	if err := g.Ignore(ctx, r.Dir, "*.log"); err != nil {
		t.Fatal(err)
	}
	if data, _ := os.ReadFile(r.Path(".gitignore")); string(data) != "*.log\n" {
		t.Fatalf(".gitignore = %q", data)
	}
	if err := g.Ignore(ctx, r.Dir, "a\nb"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatal(err)
	}
	r.Write("a.txt", "changed\n")
	if err := g.StashPush(ctx, r.Dir, StashOptions{Message: LeftChangesPrefix + "main", Untracked: true}); err != nil {
		t.Fatal(err)
	}
	if i, err := g.LeftChanges(ctx, r.Dir, "main"); err != nil || i != 0 {
		t.Fatalf("left = %d, %v", i, err)
	}
	if i, _ := g.LeftChanges(ctx, r.Dir, "other"); i != -1 {
		t.Fatalf("other = %d", i)
	}
	if h, _ := g.HeadOf(ctx, r.Dir, "main"); h != r.Head() {
		t.Fatalf("head = %s", h)
	}
}
