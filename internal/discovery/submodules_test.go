package discovery

import (
	"context"
	"os"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/testutil/fstree"
)

func submoduleTree(t *testing.T) *fstree.Tree {
	t.Helper()
	tr := fstree.New(t)
	tr.Repo("code/app", fstree.RepoOptions{Origin: "https://github.com/owner/app.git"}).
		Submodule("code/app", "libs/ui", fstree.RepoOptions{Origin: "https://gitlab.com/team/ui.git"})
	// A .gitmodules entry leaving the repository is ignored.
	gm, err := os.ReadFile(tr.Path("code/app/.gitmodules"))
	if err != nil {
		t.Fatal(err)
	}
	gm = append(gm, []byte("[submodule \"evil\"]\n\tpath = ../../outside\n")...)
	tr.File("code/app/.gitmodules", string(gm))
	tr.Repo("outside", fstree.RepoOptions{Origin: "https://github.com/x/outside.git"})
	return tr
}

func TestSubmodulesAreListedUnderTheirRepository(t *testing.T) {
	tr := submoduleTree(t)
	f := newFixture(t, tr.Path("code"))
	opts := defaultOptions()
	opts.GitHubOnly = true
	if err := f.svc.Run(context.Background(), opts, nil, nil); err != nil {
		t.Fatal(err)
	}
	got := found(t, f, tr.Root)
	if got["code/app"] == "" || got["code/app/libs/ui"] != "active submodule gitlab:team/ui" || got["outside"] != "" {
		t.Fatalf("found %v", got)
	}

	repo := projects.NewRepository(f.db, core.SystemClock{})
	page, err := repo.List(context.Background(), projects.Filter{})
	if err != nil {
		t.Fatal(err)
	}
	if len(page.Items) != 1 || page.Items[0].Path != tr.Path("code/app") || page.Items[0].Submodules != 1 {
		t.Fatalf("list = %+v", page.Items)
	}
	// Still reachable by its ID.
	var childID string
	if err := f.db.Writer().QueryRow(`SELECT id FROM projects WHERE parent_project_id IS NOT NULL`).Scan(&childID); err != nil {
		t.Fatal(err)
	}
	if _, err := repo.Get(context.Background(), childID); err != nil {
		t.Errorf("get submodule: %v", err)
	}
}

func TestSubmodulesAsProjects(t *testing.T) {
	tr := submoduleTree(t)
	f := newFixture(t, tr.Path("code"))
	opts := defaultOptions()
	opts.SubmodulesAsProjects = true
	if err := f.svc.Run(context.Background(), opts, nil, nil); err != nil {
		t.Fatal(err)
	}
	var children int
	if err := f.db.Writer().QueryRow(`SELECT COUNT(*) FROM projects WHERE parent_project_id IS NOT NULL`).Scan(&children); err != nil {
		t.Fatal(err)
	}
	if children != 0 {
		t.Errorf("%d submodules linked to a parent", children)
	}
	if found(t, f, tr.Root)["code/app/libs/ui"] == "" {
		t.Error("submodule not found")
	}
}

func TestMonorepoModulesAreStored(t *testing.T) {
	tr := fstree.New(t)
	tr.Repo("mono", fstree.RepoOptions{}).
		File("mono/package.json", `{"name":"mono"}`).
		File("mono/pnpm-workspace.yaml", "packages:\n  - apps/*\n").
		Dir("mono/apps/web").Dir("mono/apps/api")
	f := newFixture(t, tr.Root)
	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	page, err := projects.NewRepository(f.db, core.SystemClock{}).List(context.Background(), projects.Filter{})
	if err != nil || len(page.Items) != 1 {
		t.Fatalf("list = %+v, %v", page.Items, err)
	}
	ws := page.Items[0].Workspace
	if ws.Kind != "pnpm" || len(ws.Modules) != 2 || ws.Modules[0] != "apps/api" {
		t.Errorf("workspace = %+v", ws)
	}

	// No longer a monorepo: the modules go away on the next scan.
	if err := os.Remove(tr.Path("mono/pnpm-workspace.yaml")); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	page, _ = projects.NewRepository(f.db, core.SystemClock{}).List(context.Background(), projects.Filter{})
	if page.Items[0].Workspace.Kind != "" || len(page.Items[0].Workspace.Modules) != 0 {
		t.Errorf("stale workspace %+v", page.Items[0].Workspace)
	}
}
