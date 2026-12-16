package app

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db/sqlc"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
	"github.com/AbdelRMB/NEXORA/internal/testutil/gitrepo"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

const ghToken = "fake-token-for-tests"

type ghFixture struct {
	svc      *GitHubService
	statuses *git.Statuses
	disc     *discovery.Service
	mux      *http.ServeMux
	sha      atomic.Value // remote head of main
}

func newGHFixture(t *testing.T) *ghFixture {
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
	f := &ghFixture{mux: http.NewServeMux()}
	server := httptest.NewServer(f.mux)
	t.Cleanup(server.Close)
	f.mux.HandleFunc("GET /user", func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer "+ghToken {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		w.Header().Set("X-OAuth-Scopes", "repo, read:org, user:email")
		_, _ = w.Write([]byte(`{"id":7,"login":"ada","name":"Ada"}`))
	})
	f.mux.HandleFunc("GET /user/emails", func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write([]byte(`[{"email":"ada@example.com","primary":true,"verified":true}]`))
	})
	f.mux.HandleFunc("GET /repos/me/app", func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write([]byte(`{"full_name":"me/app","description":"The app","visibility":"public","default_branch":"main","permissions":{"push":true},"html_url":"https://github.com/me/app"}`))
	})
	f.mux.HandleFunc("GET /repos/me/gone", func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusNotFound) })
	f.mux.HandleFunc("GET /repos/me/app/branches/main", func(w http.ResponseWriter, _ *http.Request) {
		sha, _ := f.sha.Load().(string)
		_, _ = w.Write([]byte(`{"commit":{"sha":"` + sha + `"}}`))
	})
	f.mux.HandleFunc("GET /repos/me/app/compare/", func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write([]byte(`{"status":"ahead","ahead_by":2,"behind_by":0}`))
	})
	store := secrets.NewMemoryStore()
	auth := github.NewAuth(github.AuthConfig{DB: d, Store: store, Bus: bus, Clock: clock})
	client := github.NewClient(github.Config{BaseURL: server.URL, DB: d, Bus: bus, Clock: clock, Tokens: auth})
	auth.Attach(client)
	f.statuses = git.NewStatuses(git.New(process.NewRunner(nil), nil), d, bus, clock, nil)
	f.disc = discovery.NewService(discovery.Config{
		DB: d, Bus: bus, Clock: clock, Logger: core.DiscardLogger(),
		Getenv: func(string) string { return "" }, Volumes: func() ([]platform.Volume, error) { return nil, nil },
	})
	f.svc = NewGitHubService(GitHubDeps{
		Auth: auth, Client: client, DB: d, Bus: bus, Clock: clock, Jobs: jobs.NewManager(bus, core.DiscardLogger(), clock, 2),
		Statuses: f.statuses, Discovery: f.disc,
	}, nil)
	return f
}

// repo creates a repository whose origin is url, tracking origin/main.
func (f *ghFixture) repo(t *testing.T, url string) (string, *gitrepo.Repo) {
	t.Helper()
	r := gitrepo.New(t)
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	r.Git("remote", "add", "origin", url)
	r.Git("update-ref", "refs/remotes/origin/main", "HEAD")
	r.Git("branch", "--set-upstream-to=origin/main")
	id, err := f.disc.AddProject(context.Background(), r.Dir)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.statuses.Read(context.Background(), id); err != nil {
		t.Fatal(err)
	}
	return id, r
}

func find(t *testing.T, list dto.GitHubRepositories, id string) dto.GitHubRepo {
	t.Helper()
	for _, it := range list.Items {
		if it.ProjectID == id {
			return it
		}
	}
	t.Fatalf("project %s not listed in %+v", id, list.Items)
	return dto.GitHubRepo{}
}

func TestGitHubClassificationAndSync(t *testing.T) {
	f := newGHFixture(t)
	ctx := context.Background()
	app, r := f.repo(t, "https://github.com/me/app.git")
	gone, _ := f.repo(t, "git@github.com:me/gone.git")
	local := gitrepo.New(t)
	local.Commit("init", nil)
	if _, err := f.disc.AddProject(ctx, local.Dir); err != nil {
		t.Fatal(err)
	}

	// Not connected: level 2, never "synced".
	list, err := f.svc.Repositories(ctx)
	if err != nil || list.Connected || list.LocalOnly != 1 || len(list.Items) != 2 {
		t.Fatalf("list = %+v, %v", list, err)
	}
	if it := find(t, list, app); it.Level != 2 || it.Sync != "UNKNOWN" || it.SyncSource != "fetch" {
		t.Fatalf("not verified = %+v", it)
	}
	if _, err := f.svc.Refresh(ctx, app); core.CodeOf(err) != core.CodeGitHubNotConnected {
		t.Fatalf("refresh not connected = %v", err)
	}

	acc, err := f.svc.LoginWithToken(ctx, ghToken)
	if err != nil || acc.Login != "ada" {
		t.Fatalf("login = %+v, %v", acc, err)
	}
	status, _ := f.svc.Status(ctx)
	if b, _ := json.Marshal(status); strings.Contains(string(b), ghToken) {
		t.Fatal("token in the status")
	}

	f.sha.Store(r.Head())
	it, err := f.svc.Refresh(ctx, app)
	if err != nil || it.Level != 3 || it.Sync != "SYNCED" || it.SyncSource != "github" || it.Description != "The app" || !it.CanPush {
		t.Fatalf("verified = %+v, %v", it, err)
	}
	f.sha.Store(strings.Repeat("b", 40))
	it, _ = f.svc.Refresh(ctx, app)
	if it.Sync != "REMOTE_CHANGED_SINCE_FETCH" || it.RemoteBehind != 2 {
		t.Fatalf("remote changed = %+v", it)
	}
	if it, _ := f.svc.Refresh(ctx, gone); it.Level != 4 || it.Access != "not_found" {
		t.Fatalf("gone = %+v", it)
	}

	// No upstream: never synced.
	r.Git("branch", "--unset-upstream")
	if _, err := f.statuses.Read(ctx, app); err != nil {
		t.Fatal(err)
	}
	if it, _ := f.svc.Project(ctx, app); it.Sync != "NO_UPSTREAM" {
		t.Fatalf("no upstream = %+v", it)
	}

	// Attribution: the test identity is not an address of the account.
	attr, err := f.svc.Attribution(ctx, app)
	if err != nil || attr.Matches || attr.NoReply != "7+ada@users.noreply.github.com" || len(attr.AccountEmails) != 1 {
		t.Fatalf("attribution = %+v, %v", attr, err)
	}
}

func TestSSHAliasAndCreate(t *testing.T) {
	f := newGHFixture(t)
	ctx := context.Background()
	id, _ := f.repo(t, "git@github-work:me/app.git")
	if list, _ := f.svc.Repositories(ctx); len(list.Items) != 0 {
		t.Fatalf("unknown alias listed: %+v", list.Items)
	}
	if err := f.svc.db.Tx(ctx, func(q *sqlc.Queries) error {
		return q.UpsertSSHAlias(ctx, sqlc.UpsertSSHAliasParams{Alias: "github-work", Hostname: "github.com", CheckedAt: 1})
	}); err != nil {
		t.Fatal(err)
	}
	list, _ := f.svc.Repositories(ctx)
	if it := find(t, list, id); it.Owner != "me" || it.Name != "app" {
		t.Fatalf("alias = %+v", it)
	}

	parent := t.TempDir()
	newID, err := f.svc.CreateRepository(ctx, dto.GitHubCreateRequest{Parent: parent, Name: "fresh", Description: "New", Readme: true})
	if err != nil || newID == "" {
		t.Fatalf("create = %s, %v", newID, err)
	}
	if data, _ := os.ReadFile(filepath.Join(parent, "fresh", "README.md")); string(data) != "# fresh\n\nNew\n" {
		t.Fatalf("readme = %q", data)
	}
	if _, err := f.svc.CreateRepository(ctx, dto.GitHubCreateRequest{Parent: parent, Name: "../x"}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("bad name = %v", err)
	}
	if _, err := f.svc.Clone(ctx, "file:///etc", parent, "x"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("clone local = %v", err)
	}
}
