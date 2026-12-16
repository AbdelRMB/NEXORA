package app

import (
	"context"
	"slices"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/settings"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

type gitFixture struct {
	svc      *GitService
	repo     *projects.Repository
	queue    *git.Queue
	events   <-chan core.Event
	statuses *git.Statuses
}

func newGitFixture(t *testing.T) *gitFixture {
	t.Helper()
	if !gitrepo.Available() {
		t.Skip("git is not installed")
	}
	for k, v := range gitrepo.Env() {
		t.Setenv(k, v)
	}
	d := testdb.Open(t)
	clock := core.SystemClock{}
	bus := core.NewBus(clock)
	t.Cleanup(bus.Close)
	registry := settings.NewRegistry(d, bus, clock)
	if err := registry.Define(settings.GitDefinitions()...); err != nil {
		t.Fatal(err)
	}
	disc := discovery.NewService(discovery.Config{
		DB: d, Bus: bus, Clock: clock, Logger: core.DiscardLogger(),
		Getenv: func(string) string { return "" }, Volumes: func() ([]platform.Volume, error) { return nil, nil },
	})
	statuses := git.NewStatuses(git.New(process.NewRunner(nil), nil), d, bus, clock, nil)
	manager := jobs.NewManager(bus, core.DiscardLogger(), clock, 2)
	f := &gitFixture{svc: NewGitService(statuses, manager, nil), repo: projects.NewRepository(d, clock), statuses: statuses}
	f.queue = git.NewQueue(statuses, 2)
	f.svc.deps = &gitDeps{bus: bus, discovery: disc, projects: f.repo, settings: registry, queue: f.queue}
	events, unsubscribe := bus.Subscribe(core.Names(EventGitCommitCreated, EventGitOperationCompleted,
		discovery.EventRemotesChanged, git.EventStatusChanged), 256)
	t.Cleanup(unsubscribe)
	f.events = events
	return f
}

func (f *gitFixture) add(t *testing.T, dir string) string {
	t.Helper()
	id, err := f.svc.deps.discovery.AddProject(context.Background(), dir)
	if err != nil {
		t.Fatal(err)
	}
	return id
}

// waitEvent waits for an event of the given name.
func (f *gitFixture) waitEvent(t *testing.T, name core.EventName) core.Event {
	t.Helper()
	timeout := time.After(10 * time.Second)
	for {
		select {
		case e := <-f.events:
			if e.Name == name {
				return e
			}
		case <-timeout:
			t.Fatalf("no %s event", name)
		}
	}
}

func TestGitServiceDailyCycle(t *testing.T) {
	f := newGitFixture(t)
	ctx := context.Background()
	remote := gitrepo.NewBare(t)
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	r.Remote("origin", remote, true)
	id := f.add(t, r.Dir)

	r.Write("a.txt", "a\nb\n").Write(".env", "TOKEN=x")
	details, err := f.svc.Details(ctx, id)
	if err != nil {
		t.Fatal(err)
	}
	if details.Status.Unstaged != 1 || details.Status.Untracked != 1 || details.LastCommit == nil ||
		details.LastCommit.Subject != "init" || !details.Protected || len(details.Remotes) != 1 || details.TrackedFiles != 1 {
		t.Fatalf("details = %+v", details)
	}
	diff, err := f.svc.Diff(ctx, id, dto.GitDiffRequest{Path: "a.txt", Side: "unstaged"})
	if err != nil || diff.File.Additions != 1 {
		t.Fatalf("diff = %+v, %v", diff, err)
	}
	if _, err := f.svc.Diff(ctx, id, dto.GitDiffRequest{Path: "a.txt", Side: "both"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("side = %v", err)
	}
	if err := f.svc.StageAll(ctx, id); err != nil {
		t.Fatal(err)
	}
	if e := f.waitEvent(t, EventGitOperationCompleted).Payload.(GitOperationCompleted); !e.OK || e.Operation != "stage" {
		t.Fatalf("completed = %+v", e)
	}
	warnings, err := f.svc.CommitWarnings(ctx, id)
	if err != nil || len(warnings) != 1 || warnings[0].Path != ".env" || warnings[0].Reason != "secret" {
		t.Fatalf("warnings = %+v, %v", warnings, err)
	}
	if err := f.svc.Unstage(ctx, id, []string{".env"}); err != nil {
		t.Fatal(err)
	}
	hash, err := f.svc.Commit(ctx, id, "add b\n\nbody", false)
	if err != nil {
		t.Fatal(err)
	}
	if e := f.waitEvent(t, EventGitCommitCreated).Payload.(GitCommitCreated); e.Hash != hash || e.Subject != "add b" {
		t.Fatalf("commit event = %+v", e)
	}
	activity, err := f.repo.ListActivity(ctx, id, 10)
	if err != nil || len(activity) == 0 || activity[0].Kind != projects.ActivityCommit {
		t.Fatalf("activity = %+v, %v", activity, err)
	}
	if err := f.svc.Push(ctx, id, dto.GitPushRequest{}); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.Fetch(ctx, id, ""); err != nil {
		t.Fatal(err)
	}
	after, _ := f.svc.Details(ctx, id)
	if after.FetchedAt == 0 || after.Status.Ahead != 0 {
		t.Fatalf("after push = %+v", after)
	}

	log, err := f.svc.Log(ctx, id, dto.GitLogRequest{})
	if err != nil || len(log) != 2 || log[0].Hash != hash {
		t.Fatalf("log = %+v, %v", log, err)
	}
	detail, err := f.svc.CommitDetail(ctx, id, hash)
	if err != nil || len(detail.Files) != 1 || detail.Files[0].Path != "a.txt" {
		t.Fatalf("detail = %+v, %v", detail, err)
	}

	// Branches and stash.
	if err := f.svc.CreateBranch(ctx, id, "topic", "", true); err != nil {
		t.Fatal(err)
	}
	r.Write("a.txt", "dirty\n")
	if err := f.svc.Switch(ctx, id, "main", false, true); err != nil {
		t.Fatal(err)
	}
	stashes, err := f.svc.Stashes(ctx, id)
	if err != nil || len(stashes) != 1 {
		t.Fatalf("stashes = %+v, %v", stashes, err)
	}
	branches, err := f.svc.Branches(ctx, id)
	if err != nil || !slices.ContainsFunc(branches, func(b dto.GitBranch) bool { return b.Name == "origin/main" && b.Remote }) {
		t.Fatalf("branches = %+v, %v", branches, err)
	}
	if err := f.svc.StashDrop(ctx, id, 0); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.DeleteBranch(ctx, id, "topic", false); err != nil {
		t.Fatal(err)
	}

	// The saved summary carries the last commit.
	p, err := f.repo.Get(ctx, id)
	if err != nil || p.Git == nil || p.Git.LastCommitSubject != "add b" || p.Git.LastCommitAt == 0 {
		t.Fatalf("project git = %+v, %v", p.Git, err)
	}
}

func TestGitQueueAndRemotes(t *testing.T) {
	f := newGitFixture(t)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	a, b := gitrepo.New(t), gitrepo.New(t)
	a.Commit("init", nil)
	b.Commit("init", nil)
	ida, idb := f.add(t, a.Dir), f.add(t, b.Dir)

	go f.queue.Run(ctx)
	if err := f.svc.RequestStatuses(ctx, []string{ida, idb, ida}); err != nil {
		t.Fatal(err)
	}
	seen := map[string]bool{}
	for !seen[ida] || !seen[idb] {
		e := f.waitEvent(t, git.EventStatusChanged).Payload.(git.StatusChanged)
		for _, id := range e.ProjectIDs {
			seen[id] = true
		}
	}
	if err := f.svc.RequestStatuses(ctx, []string{"../x"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("bad id = %v", err)
	}

	// A remote added outside NEXORA is saved and announced.
	remote := gitrepo.NewBare(t)
	a.Remote("upstream", remote, false)
	if _, err := f.svc.Details(ctx, ida); err != nil {
		t.Fatal(err)
	}
	if e := f.waitEvent(t, discovery.EventRemotesChanged).Payload.(discovery.RemotesChanged); e.ProjectID != ida {
		t.Fatalf("remotes event = %+v", e)
	}
}
