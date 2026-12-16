package projects

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
)

func openDB(tb testing.TB) *db.DB {
	tb.Helper()
	ctx := context.Background()
	d, err := db.Open(ctx, filepath.Join(tb.TempDir(), "nexora.db"))
	if err != nil {
		tb.Fatal(err)
	}
	tb.Cleanup(func() { _ = d.Close() })
	if _, err := db.Migrate(ctx, d, tb.TempDir(), core.SystemClock{}); err != nil {
		tb.Fatal(err)
	}
	return d
}

func exec(tb testing.TB, d *db.DB, query string, args ...any) {
	tb.Helper()
	if _, err := d.Writer().ExecContext(context.Background(), query, args...); err != nil {
		tb.Fatalf("%s: %v", query, err)
	}
}

type fixture struct {
	id, name, status, source string
	favorite                 bool
	volume                   string
	techs                    []string
	tags                     []string
	github                   bool
	git                      string // "" (no repository), "clean", "dirty", "ahead", "conflict", "error"
}

func insert(tb testing.TB, d *db.DB, f fixture) {
	tb.Helper()
	if f.status == "" {
		f.status = "active"
	}
	if f.source == "" {
		f.source = "discovered"
	}
	path := filepath.Join(tb.TempDir(), f.name)
	exec(tb, d, `INSERT INTO projects (id, name, path, path_key, source, status, is_favorite, is_git, volume_id,
		description, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULLIF(?, ''), ?, 1, 1)`,
		f.id, f.name, path, path, f.source, f.status, boolInt(f.favorite), boolInt(f.git != ""), f.volume,
		"about "+f.name)
	for _, tech := range f.techs {
		exec(tb, d, `INSERT INTO project_technologies (project_id, technology) VALUES (?, ?)`, f.id, tech)
	}
	for _, tag := range f.tags {
		exec(tb, d, `INSERT INTO tags (id, name, color) VALUES (?, ?, '#ff0000') ON CONFLICT DO NOTHING`, "tag-"+tag, tag)
		exec(tb, d, `INSERT INTO project_tags (project_id, tag_id) VALUES (?, ?)`, f.id, "tag-"+tag)
	}
	if f.git == "" {
		return
	}
	repo := "r-" + f.id
	exec(tb, d, `INSERT INTO git_repositories (id, project_id, kind, git_dir, head_branch) VALUES (?, ?, 'repository', '.git', 'main')`,
		repo, f.id)
	switch f.git {
	case "clean":
		exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, ahead = 0, behind = 0 WHERE id = ?`, repo)
	case "dirty":
		exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, unstaged_count = 2, untracked_count = 1 WHERE id = ?`, repo)
	case "ahead":
		exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, upstream = 'origin/main', ahead = 3, behind = 1 WHERE id = ?`, repo)
	case "conflict":
		exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, conflict_count = 1 WHERE id = ?`, repo)
	case "error":
		exec(tb, d, `UPDATE git_repositories SET status_checked_at = 1, status_error = 'GIT_DUBIOUS_OWNERSHIP' WHERE id = ?`, repo)
	}
	if f.github {
		exec(tb, d, `INSERT INTO git_remotes (id, repository_id, name, fetch_url, provider, host, owner, repo_name, is_primary)
			VALUES (?, ?, 'origin', 'https://github.com/o/r', 'github', 'github.com', 'owner', ?, 1)`, "m-"+f.id, repo, f.name)
	}
}

func ids(page Page) []string {
	out := []string{}
	for _, p := range page.Items {
		out = append(out, p.ID)
	}
	slices.Sort(out)
	return out
}

func ptr[T any](v T) *T { return &v }

func TestListFilters(t *testing.T) {
	d := openDB(t)
	for _, f := range []fixture{
		{id: "a", name: "alpha", techs: []string{"node", "typescript"}, tags: []string{"work"}, github: true, git: "clean", volume: "v1"},
		{id: "b", name: "beta", techs: []string{"go"}, favorite: true, github: true, git: "dirty"},
		{id: "c", name: "gamma", techs: []string{"rust"}, git: "ahead", tags: []string{"perso"}},
		{id: "d", name: "delta", source: "manual", git: "conflict"},
		{id: "e", name: "epsilon", status: "missing", git: "error", github: true},
		{id: "f", name: "zeta", status: "archived", techs: []string{"python"}},
		{id: "g", name: "eta", status: "hidden"},
	} {
		insert(t, d, f)
	}
	repo := NewRepository(d, core.SystemClock{})
	tests := []struct {
		name   string
		filter Filter
		want   []string
	}{
		{"default statuses", Filter{}, []string{"a", "b", "c", "d", "e"}},
		{"all statuses", Filter{AllStatuses: true}, []string{"a", "b", "c", "d", "e", "f", "g"}},
		{"archived", Filter{Statuses: []Status{StatusArchived}}, []string{"f"}},
		{"text in name", Filter{Text: "ALP"}, []string{"a"}},
		{"text in description", Filter{Text: "about gam"}, []string{"c"}},
		{"text in tag", Filter{Text: "wor"}, []string{"a"}},
		{"favorites", Filter{FavoritesOnly: true}, []string{"b"}},
		{"volume", Filter{VolumeID: "v1"}, []string{"a"}},
		{"tags", Filter{Tags: []string{"tag-perso", "tag-work"}}, []string{"a", "c"}},
		{"languages", Filter{Languages: []string{"typescript", "go"}}, []string{"a", "b"}},
		{"technologies", Filter{Technologies: []string{"rust"}}, []string{"c"}},
		{"github", Filter{GitHub: ptr(true)}, []string{"a", "b", "e"}},
		{"not github", Filter{GitHub: ptr(false)}, []string{"c", "d"}},
		{"github or manual", Filter{GitHubOrManual: true}, []string{"a", "b", "d", "e"}},
		{"modified", Filter{GitStates: []GitState{GitModified}}, []string{"b"}},
		{"ahead or behind", Filter{GitStates: []GitState{GitAhead, GitBehind}}, []string{"c"}},
		{"conflicts", Filter{GitStates: []GitState{GitConflicts}}, []string{"d"}},
		{"clean", Filter{GitStates: []GitState{GitClean}}, []string{"a", "c"}},
		{"combined", Filter{GitHub: ptr(true), GitStates: []GitState{GitModified, GitClean}}, []string{"a", "b"}},
		{"injection is data", Filter{Text: "' OR 1=1 --"}, []string{}},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			page, err := repo.List(context.Background(), tt.filter)
			if err != nil {
				t.Fatal(err)
			}
			if got := ids(page); !slices.Equal(got, tt.want) {
				t.Errorf("ids = %v, want %v", got, tt.want)
			}
			if page.Total != len(tt.want) {
				t.Errorf("total = %d, want %d", page.Total, len(tt.want))
			}
		})
	}
}

func TestListContent(t *testing.T) {
	d := openDB(t)
	insert(t, d, fixture{id: "a", name: "alpha", techs: []string{"typescript", "node"}, tags: []string{"work"}, github: true, git: "ahead"})
	insert(t, d, fixture{id: "b", name: "Beta", favorite: true})
	repo := NewRepository(d, core.SystemClock{})
	page, err := repo.List(context.Background(), Filter{})
	if err != nil {
		t.Fatal(err)
	}
	// Favorites first, then by name.
	if got := []string{page.Items[0].ID, page.Items[1].ID}; !slices.Equal(got, []string{"b", "a"}) {
		t.Fatalf("order = %v", got)
	}
	a := page.Items[1]
	if a.Language != "typescript" || !slices.Equal(a.Technologies, []string{"node", "typescript"}) {
		t.Errorf("language %q, technologies %v", a.Language, a.Technologies)
	}
	if len(a.Tags) != 1 || a.Tags[0] != (Tag{ID: "tag-work", Name: "work", Color: "#ff0000"}) {
		t.Errorf("tags = %+v", a.Tags)
	}
	if a.Git == nil || a.Git.Branch != "main" || !a.Git.HasAheadBehind || a.Git.Ahead != 3 || a.Git.Behind != 1 ||
		a.Git.Upstream != "origin/main" {
		t.Errorf("git = %+v", a.Git)
	}
	if a.Remote == nil || !a.Remote.IsGitHub() || a.Remote.Owner != "owner" {
		t.Errorf("remote = %+v", a.Remote)
	}
	b := page.Items[0]
	if b.Git != nil || b.Remote != nil || b.Language != "" || len(b.Tags) != 0 || b.Technologies == nil {
		t.Errorf("project without Git = %+v", b)
	}
}

func TestListPagination(t *testing.T) {
	d := openDB(t)
	for i := range 25 {
		insert(t, d, fixture{id: fmt.Sprintf("p%02d", i), name: fmt.Sprintf("project %02d", i)})
	}
	repo := NewRepository(d, core.SystemClock{})
	ctx := context.Background()
	var all []string
	for offset := 0; ; offset += 10 {
		page, err := repo.List(ctx, Filter{Limit: 10, Offset: offset})
		if err != nil {
			t.Fatal(err)
		}
		if page.Total != 25 {
			t.Fatalf("total = %d", page.Total)
		}
		for _, p := range page.Items {
			all = append(all, p.ID)
		}
		if !page.HasMore() {
			break
		}
	}
	if len(all) != 25 || !slices.IsSorted(all) {
		t.Errorf("pages = %v", all)
	}
	past, err := repo.List(ctx, Filter{Limit: 10, Offset: 100})
	if err != nil || len(past.Items) != 0 || past.Total != 25 || past.HasMore() {
		t.Errorf("past the end = %+v, %v", past, err)
	}
	for _, f := range []Filter{
		{Limit: MaxPageSize + 1},
		{Limit: -1},
		{Offset: -1},
		{Statuses: []Status{"deleted"}},
		{GitStates: []GitState{"dirty"}},
		{Text: string(make([]byte, 201))},
	} {
		if _, err := repo.List(ctx, f); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("List(%+v) error = %v, want INVALID_ARGUMENT", f, err)
		}
	}
}

func TestChanges(t *testing.T) {
	d := openDB(t)
	clock := core.NewFakeClock(time.UnixMilli(5000))
	repo := NewRepository(d, clock)
	ctx := context.Background()

	folder := t.TempDir()
	marker := filepath.Join(folder, "keep.txt")
	if err := os.WriteFile(marker, []byte("data"), 0o600); err != nil {
		t.Fatal(err)
	}
	p, err := repo.Create(ctx, NewProject{Path: folder, Source: SourceManual})
	if err != nil {
		t.Fatal(err)
	}
	if p.Name != filepath.Base(folder) || p.Status != StatusActive || p.Source != SourceManual || p.CreatedAt != 5000 {
		t.Errorf("created = %+v", p)
	}
	if _, err := repo.Create(ctx, NewProject{Path: folder, Source: SourceManual}); core.CodeOf(err) != core.CodeConflict {
		t.Errorf("second Create = %v, want CONFLICT", err)
	}
	if _, err := repo.Create(ctx, NewProject{Path: filepath.Join(folder, "nope"), Source: SourceManual}); core.CodeOf(err) != core.CodePathNotFound {
		t.Errorf("Create(missing) = %v, want PATH_NOT_FOUND", err)
	}

	if err := repo.Update(ctx, p.ID, Metadata{DisplayName: " Mine ", Description: "d", Color: "#AABBCC"}); err != nil {
		t.Fatal(err)
	}
	if err := repo.SetFavorite(ctx, p.ID, true); err != nil {
		t.Fatal(err)
	}
	got, err := repo.Get(ctx, p.ID)
	if err != nil {
		t.Fatal(err)
	}
	if got.Title() != "Mine" || got.Description != "d" || !got.Favorite {
		t.Errorf("after update = %+v", got)
	}
	for _, m := range []Metadata{{Color: "red"}, {DisplayName: string(make([]rune, 121))}, {Icon: "a\x00"}} {
		if err := repo.Update(ctx, p.ID, m); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("Update(%+v) = %v, want INVALID_ARGUMENT", m, err)
		}
	}

	if err := repo.SetStatus(ctx, p.ID, StatusArchived); err != nil {
		t.Fatal(err)
	}
	if page, _ := repo.List(ctx, Filter{}); len(page.Items) != 0 {
		t.Error("an archived project is listed by default")
	}
	if err := repo.SetStatus(ctx, p.ID, StatusMissing); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("SetStatus(missing) = %v", err)
	}
	exec(t, d, `UPDATE projects SET status = 'missing' WHERE id = ?`, p.ID)
	if err := repo.SetStatus(ctx, p.ID, StatusActive); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("SetStatus of a missing project = %v, want NOT_FOUND", err)
	}

	if err := repo.Remove(ctx, p.ID); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.Get(ctx, p.ID); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("Get after Remove = %v", err)
	}
	if data, err := os.ReadFile(marker); err != nil || string(data) != "data" {
		t.Errorf("Remove touched the folder: %q %v", data, err)
	}
	for _, err := range []error{
		repo.Remove(ctx, p.ID), repo.SetFavorite(ctx, "x", true), repo.Update(ctx, "x", Metadata{}),
	} {
		if core.CodeOf(err) != core.CodeNotFound {
			t.Errorf("change of an unknown project = %v, want NOT_FOUND", err)
		}
	}
}

func TestMainLanguage(t *testing.T) {
	tests := []struct {
		primary string
		techs   []string
		want    string
	}{
		{"", []string{"docker", "node", "typescript"}, "typescript"},
		{"", []string{"gradle", "kotlin"}, "kotlin"},
		{"", []string{"docker", "make"}, ""},
		{"go", []string{"rust"}, "go"},
	}
	for _, tt := range tests {
		if got := MainLanguage(tt.primary, tt.techs); got != tt.want {
			t.Errorf("MainLanguage(%q, %v) = %q, want %q", tt.primary, tt.techs, got, tt.want)
		}
	}
}

// BenchmarkList5000 measures a filtered list over 5,000 projects (target:
// well under 100 ms).
func BenchmarkList5000(b *testing.B) {
	d := openDB(b)
	for i := range 5000 {
		f := fixture{id: fmt.Sprintf("p%05d", i), name: fmt.Sprintf("project %05d", i), techs: []string{"go"}}
		if i%3 == 0 {
			f.git, f.github = "dirty", true
		}
		insert(b, d, f)
	}
	repo := NewRepository(d, core.SystemClock{})
	ctx := context.Background()
	b.ResetTimer()
	for b.Loop() {
		if _, err := repo.List(ctx, Filter{Text: "project 4", GitHubOrManual: true}); err != nil {
			b.Fatal(err)
		}
	}
}
