package app

import (
	"context"
	"strings"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
)

func TestProjectsServiceListsGitHubAndManualProjects(t *testing.T) {
	_, deps := newRuntime(t)
	ctx := context.Background()
	exec := func(query string, args ...any) {
		t.Helper()
		if _, err := deps.DB.Writer().ExecContext(ctx, query, args...); err != nil {
			t.Fatal(err)
		}
	}
	manual, other, hub := core.NewID().String(), core.NewID().String(), core.NewID().String()
	for _, p := range []struct{ id, name, source string }{
		{manual, "manual", "manual"}, {other, "gitlab", "discovered"}, {hub, "hub", "discovered"},
	} {
		exec(`INSERT INTO projects (id, name, path, path_key, source, is_git, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, 1, 1, 1)`, p.id, p.name, "/x/"+p.name, "/x/"+p.name, p.source)
		exec(`INSERT INTO git_repositories (id, project_id, kind, git_dir, head_branch) VALUES (?, ?, 'repository', '.git', 'main')`,
			"r"+p.id, p.id)
	}
	exec(`INSERT INTO git_remotes (id, repository_id, name, fetch_url, provider, host, owner, repo_name, is_primary)
		VALUES ('m1', ?, 'origin', 'u', 'github', 'github.com', 'me', 'hub', 1),
		       ('m2', ?, 'origin', 'u', 'gitlab', 'gitlab.com', 'me', 'gitlab', 1)`, "r"+hub, "r"+other)

	svc := NewProjectsService(projects.NewRepository(deps.DB, deps.Clock), nil)
	page, err := svc.List(ctx, dto.ProjectFilter{})
	if err != nil {
		t.Fatal(err)
	}
	if page.Total != 2 || page.HasMore || len(page.Items) != 2 {
		t.Fatalf("page = %+v", page)
	}
	for _, p := range page.Items {
		if p.ID == other {
			t.Error("a discovered repository outside GitHub is listed")
		}
		if p.ID == hub && (p.Remote == nil || !p.Remote.GitHub || p.Git == nil || p.Git.Branch != "main") {
			t.Errorf("GitHub project = %+v", p)
		}
	}

	if err := svc.SetFavorite(ctx, hub, true); err != nil {
		t.Fatal(err)
	}
	got, err := svc.Get(ctx, hub)
	if err != nil || !got.Summary.Favorite || got.Summary.Title != "hub" {
		t.Errorf("Get = %+v, %v", got, err)
	}
	for _, err := range []error{
		func() error { _, err := svc.Get(ctx, "../x"); return err }(),
		svc.SetFavorite(ctx, "not an id", true),
		func() error { _, err := svc.List(ctx, dto.ProjectFilter{GitStates: []string{"dirty"}}); return err }(),
	} {
		if core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("error = %v, want INVALID_ARGUMENT", err)
		}
	}
}

func TestGitServiceWithoutGit(t *testing.T) {
	_, deps := newRuntime(t)
	t.Setenv("PATH", t.TempDir())
	statuses := git.NewStatuses(git.New(process.NewRunner(nil), nil), deps.DB, deps.Bus, deps.Clock, nil)
	svc := NewGitService(statuses, deps.Jobs, nil)
	info := svc.Info(context.Background())
	if info.Available || info.ErrorCode != string(core.CodeGitNotInstalled) || info.Minimum != git.MinVersion.String() {
		t.Errorf("info = %+v", info)
	}
	if _, err := svc.Status(context.Background(), "x"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("Status(x) = %v", err)
	}
}

func TestToGitStatusTruncates(t *testing.T) {
	s := git.Status{Head: git.Head{Branch: "main"}}
	for range maxStatusEntries + 3 {
		s.Entries = append(s.Entries, git.Entry{Kind: git.EntryUntracked, Path: "f", Index: '.', Worktree: '.'})
	}
	out := toGitStatus(s)
	if !out.Truncated || len(out.Entries) != maxStatusEntries || out.Untracked != maxStatusEntries+3 {
		t.Errorf("truncated = %v, entries = %d, untracked = %d", out.Truncated, len(out.Entries), out.Untracked)
	}
	if e := out.Entries[0]; e.Index != "." || !strings.EqualFold(e.Kind, "untracked") {
		t.Errorf("entry = %+v", e)
	}
}
