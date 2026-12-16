package git

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
)

func wantCode(t *testing.T, err error, code core.ErrorCode) {
	t.Helper()
	if got := core.CodeOf(err); got != code {
		t.Fatalf("error = %v (%s), want %s", err, got, code)
	}
}

func TestStageCommitAndHistory(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)

	// An empty repository: no history, unstage without HEAD.
	if log, err := g.Log(ctx, r.Dir, LogOptions{}); err != nil || len(log) != 0 {
		t.Fatalf("empty log = %v, %v", log, err)
	}
	r.Write("a.txt", "one\n").Write("b.txt", "b\n").Write("[ab].txt", "glob\n")
	if err := g.Stage(ctx, r.Dir, []string{"[ab].txt"}); err != nil {
		t.Fatal(err)
	}
	// The pathspec is literal: only the file named "[ab].txt" is staged.
	if c := status(t, g, r.Dir).Counts(); c.Staged != 1 || c.Untracked != 2 {
		t.Fatalf("counts = %+v", c)
	}
	if err := g.Unstage(ctx, r.Dir, []string{"[ab].txt"}); err != nil {
		t.Fatal(err)
	}
	if err := g.StageAll(ctx, r.Dir); err != nil {
		t.Fatal(err)
	}
	_, err := g.Commit(ctx, r.Dir, "  ", false)
	wantCode(t, err, core.CodeInvalidArgument)
	hash, err := g.Commit(ctx, r.Dir, "--first\n\nbody with $(whoami)", false)
	if err != nil {
		t.Fatal(err)
	}
	_, err = g.Commit(ctx, r.Dir, "again", false)
	wantCode(t, err, core.CodeGitNothingToCommit)

	r.Write("a.txt", "one\ntwo\n")
	if err := g.Stage(ctx, r.Dir, []string{"a.txt"}); err != nil {
		t.Fatal(err)
	}
	if err := g.Unstage(ctx, r.Dir, []string{"a.txt"}); err != nil {
		t.Fatal(err)
	}
	d, err := g.FileDiff(ctx, r.Dir, DiffOptions{Path: "a.txt"})
	if err != nil || d.File.Additions != 1 || len(d.File.Hunks) != 1 || d.File.Hunks[0].Lines[1].Text != "two" {
		t.Fatalf("diff = %+v, %v", d, err)
	}
	if err := g.StageAll(ctx, r.Dir); err != nil {
		t.Fatal(err)
	}
	staged, err := g.FileDiff(ctx, r.Dir, DiffOptions{Path: "a.txt", Staged: true})
	if err != nil || staged.File.Additions != 1 {
		t.Fatalf("staged diff = %+v, %v", staged, err)
	}
	second, err := g.Commit(ctx, r.Dir, "second", false)
	if err != nil {
		t.Fatal(err)
	}
	amended, err := g.Commit(ctx, r.Dir, "second, amended", true)
	if err != nil || amended == second {
		t.Fatalf("amend = %s, %v", amended, err)
	}

	r.Write("new file.txt", "x\ny\n")
	u, err := g.FileDiff(ctx, r.Dir, DiffOptions{Path: "new file.txt", Untracked: true})
	if err != nil || u.File.Status != FileAdded || u.File.Additions != 2 {
		t.Fatalf("untracked diff = %+v, %v", u, err)
	}
	_, err = g.FileDiff(ctx, r.Dir, DiffOptions{Path: "../outside"})
	wantCode(t, err, core.CodePathInvalid)

	log, err := g.Log(ctx, r.Dir, LogOptions{})
	if err != nil || len(log) != 2 || log[0].Subject != "second, amended" || log[1].Hash != hash || log[0].Parents[0] != hash {
		t.Fatalf("log = %+v, %v", log, err)
	}
	found, err := g.Log(ctx, r.Dir, LogOptions{Search: "FIRST"})
	if err != nil || len(found) != 1 || found[0].Hash != hash {
		t.Fatalf("search = %+v, %v", found, err)
	}
	byHash, err := g.Log(ctx, r.Dir, LogOptions{Search: hash[:8]})
	if err != nil || len(byHash) == 0 || byHash[0].Hash != hash {
		t.Fatalf("hash search = %+v, %v", byHash, err)
	}
	files, _, err := g.CommitDiff(ctx, r.Dir, amended)
	if err != nil || len(files) != 1 || files[0].Path != "a.txt" {
		t.Fatalf("commit diff = %+v, %v", files, err)
	}
	last, ok, err := g.LastCommit(ctx, r.Dir)
	if err != nil || !ok || last.Hash != amended || last.AuthorName != "Test" {
		t.Fatalf("last = %+v %v %v", last, ok, err)
	}
	if _, err := g.Log(ctx, r.Dir, LogOptions{Ref: "--output=x"}); core.CodeOf(err) != core.CodeGitRefInvalid {
		t.Fatalf("option as ref = %v", err)
	}
}

func TestDiscardAndVersions(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	r.Write("a.txt", "changed\n").Write("junk.txt", "junk")

	before, after, err := g.FileVersions(ctx, r.Dir, "a.txt", false)
	if err != nil || string(before) != "a\n" || string(after) != "changed\n" {
		t.Fatalf("versions = %q %q %v", before, after, err)
	}

	var trashed []string
	trash = func(p string) error { trashed = append(trashed, p); return os.Remove(p) }
	t.Cleanup(func() { trash = platform.MoveToTrash })
	if err := g.Discard(ctx, r.Dir, []string{"a.txt"}, []string{"junk.txt"}, false); err != nil {
		t.Fatal(err)
	}
	if !status(t, g, r.Dir).Clean() || len(trashed) != 1 {
		t.Fatalf("not clean, trashed = %v", trashed)
	}
	trash = func(string) error { return platform.ErrTrashUnsupported }
	r.Write("junk.txt", "junk")
	err = g.Discard(ctx, r.Dir, nil, []string{"junk.txt"}, false)
	wantCode(t, err, core.CodeTrashFailed)
	if err := g.Discard(ctx, r.Dir, nil, []string{"junk.txt"}, true); err != nil {
		t.Fatal(err)
	}
	for _, root := range []string{".", "junk.txt/..", "./"} {
		if err := g.Discard(ctx, r.Dir, nil, []string{root}, true); err == nil {
			t.Fatalf("the repository itself was discarded (%q)", root)
		}
	}
	if _, err := os.Stat(filepath.Join(r.Dir, "a.txt")); err != nil {
		t.Fatal("the repository was touched:", err)
	}
}

func TestBranchesAndStash(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})

	if err := g.CreateBranch(ctx, r.Dir, "feature", "", true); err != nil {
		t.Fatal(err)
	}
	wantCode(t, g.CreateBranch(ctx, r.Dir, "feature", "", false), core.CodeGitBranchExists)
	wantCode(t, g.CreateBranch(ctx, r.Dir, "-D", "", false), core.CodeGitRefInvalid)
	wantCode(t, g.CreateBranch(ctx, r.Dir, "x", "--upload-pack=evil", false), core.CodeGitRefInvalid)
	r.Commit("work", map[string]string{"b.txt": "b\n"})
	if err := g.Switch(ctx, r.Dir, "main"); err != nil {
		t.Fatal(err)
	}
	err := g.DeleteBranch(ctx, r.Dir, "feature", false)
	wantCode(t, err, core.CodeGitBranchNotMerged)
	if core.AsAppError(err).Params["commits"] != "1" {
		t.Fatalf("params = %v", core.AsAppError(err).Params)
	}
	if err := g.RenameBranch(ctx, r.Dir, "feature", "topic"); err != nil {
		t.Fatal(err)
	}
	branches, err := g.Branches(ctx, r.Dir)
	if err != nil || len(branches) != 2 || !slices.ContainsFunc(branches, func(b Branch) bool { return b.Name == "main" && b.Current }) {
		t.Fatalf("branches = %+v, %v", branches, err)
	}
	if err := g.DeleteBranch(ctx, r.Dir, "topic", true); err != nil {
		t.Fatal(err)
	}

	// Stash.
	r.Write("a.txt", "dirty\n").Write("new.txt", "n")
	if err := g.StashPush(ctx, r.Dir, StashOptions{Message: "wip", Untracked: true}); err != nil {
		t.Fatal(err)
	}
	if st := status(t, g, r.Dir); !st.Clean() {
		t.Fatalf("not stashed: %+v", st)
	}
	wantCode(t, g.StashPush(ctx, r.Dir, StashOptions{}), core.CodeGitNothingToCommit)
	list, err := g.Stashes(ctx, r.Dir)
	if err != nil || len(list) != 1 || list[0].Index != 0 || !strings.Contains(list[0].Message, "wip") {
		t.Fatalf("stashes = %+v, %v", list, err)
	}
	if files, err := g.StashDiff(ctx, r.Dir, 0); err != nil || len(files) != 1 {
		t.Fatalf("stash diff = %+v, %v", files, err)
	}
	wantCode(t, g.StashDrop(ctx, r.Dir, -1), core.CodeInvalidArgument)
	if err := g.StashApply(ctx, r.Dir, 0, true); err != nil {
		t.Fatal(err)
	}
	if list, _ := g.Stashes(ctx, r.Dir); len(list) != 0 || status(t, g, r.Dir).Clean() {
		t.Fatalf("pop: %+v", list)
	}
}

func TestFetchPullPush(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	remote := gitrepo.NewBare(t)
	a := gitrepo.New(t)
	a.Commit("init", map[string]string{"a.txt": "a\n"})
	a.Remote("origin", remote, true)
	b := remote.Clone()

	a.Commit("from a", map[string]string{"a.txt": "a2\n"})
	if err := g.Push(ctx, a.Dir, PushOptions{}, nil); err != nil {
		t.Fatal(err)
	}
	var lines []string
	if err := g.Fetch(ctx, b.Dir, "", func(l string) { lines = append(lines, l) }); err != nil {
		t.Fatal(err)
	}
	if s := status(t, g, b.Dir); s.Behind != 1 {
		t.Fatalf("behind = %d", s.Behind)
	}
	state, err := g.ReadState(ctx, b.Dir)
	if err != nil || state.FetchedAt.IsZero() || state.Operation != OperationNone {
		t.Fatalf("state = %+v, %v", state, err)
	}
	b.Write("a.txt", "local\n")
	wantCode(t, g.Pull(ctx, b.Dir, PullFastForward, false, nil), core.CodeGitDirty)
	b.Git("checkout", "--", "a.txt")
	if err := g.Pull(ctx, b.Dir, PullFastForward, false, nil); err != nil {
		t.Fatal(err)
	}

	// Diverged branches: fast-forward refused, push rejected.
	a.Commit("a again", map[string]string{"x.txt": "x"})
	if err := g.Push(ctx, a.Dir, PushOptions{}, nil); err != nil {
		t.Fatal(err)
	}
	b.Commit("b", map[string]string{"y.txt": "y"})
	wantCode(t, g.Push(ctx, b.Dir, PushOptions{}, nil), core.CodeGitNonFastForward)
	wantCode(t, g.Pull(ctx, b.Dir, PullFastForward, false, nil), core.CodeGitDiverged)
	if err := g.Pull(ctx, b.Dir, PullRebase, false, nil); err != nil {
		t.Fatal(err)
	}
	if err := g.Push(ctx, b.Dir, PushOptions{}, nil); err != nil {
		t.Fatal(err)
	}

	// A new branch has no upstream until it is published.
	if err := g.CreateBranch(ctx, b.Dir, "topic", "", true); err != nil {
		t.Fatal(err)
	}
	wantCode(t, g.Push(ctx, b.Dir, PushOptions{}, nil), core.CodeGitNoUpstream)
	wantCode(t, g.Push(ctx, b.Dir, PushOptions{SetUpstream: true, Remote: "--exec=x"}, nil), core.CodeGitRefInvalid)
	if err := g.Push(ctx, b.Dir, PushOptions{SetUpstream: true}, nil); err != nil {
		t.Fatal(err)
	}
	if err := g.Fetch(ctx, a.Dir, "origin", nil); err != nil {
		t.Fatal(err)
	}
	if name, err := g.SwitchRemote(ctx, a.Dir, "origin/topic"); err != nil || name != "topic" {
		t.Fatalf("switch remote = %s, %v", name, err)
	}
	if err := g.DeleteRemoteBranch(ctx, b.Dir, "origin/topic"); err != nil {
		t.Fatal(err)
	}
	remotes, err := g.Remotes(ctx, a.Dir)
	if err != nil || len(remotes) != 1 || remotes[0].Name != "origin" {
		t.Fatalf("remotes = %+v, %v", remotes, err)
	}
	id, err := g.ReadIdentity(ctx, a.Dir)
	if err != nil {
		t.Fatal(err)
	}
	_ = id
	if err := g.SetIdentity(ctx, a.Dir, Identity{Name: "Dev", Email: "dev@example.com"}, false); err != nil {
		t.Fatal(err)
	}
	if id, _ := g.ReadIdentity(ctx, a.Dir); id.Name != "Dev" {
		t.Fatalf("identity = %+v", id)
	}
	wantCode(t, g.SetIdentity(ctx, a.Dir, Identity{Name: "x\ny", Email: "a@b"}, false), core.CodeInvalidArgument)
	size, err := g.ReadSize(ctx, a.Dir)
	if err != nil || size.TrackedFiles != 3 || size.Large() {
		t.Fatalf("size = %+v, %v", size, err)
	}
}

func TestWritesAreSerialisedAndLocksDetected(t *testing.T) {
	g := newRealGit(t)
	ctx := context.Background()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	if err := os.WriteFile(r.Path(".git/index.lock"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	r.Write("a.txt", "b\n")
	wantCode(t, g.StageAll(ctx, r.Dir), core.CodeGitLocked)
	if err := os.Remove(r.Path(".git/index.lock")); err != nil {
		t.Fatal(err)
	}

	unlock, err := g.locks.lock(ctx, r.Dir)
	if err != nil {
		t.Fatal(err)
	}
	waiting, cancel := context.WithCancel(ctx)
	cancel()
	if err := g.StageAll(waiting, r.Dir); !errors.Is(err, context.Canceled) && core.CodeOf(err) != core.CodeCancelled {
		t.Fatalf("write did not wait: %v", err)
	}
	// Reads never wait for writes.
	if _, err := g.Status(ctx, r.Dir); err != nil {
		t.Fatal(err)
	}
	unlock()
}
