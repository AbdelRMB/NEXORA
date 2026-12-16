package discovery

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

func TestGitHubOnlyKeepsGitHubRepositories(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	opts := defaultOptions()
	opts.GitHubOnly = true
	if err := f.svc.Run(context.Background(), opts, nil, nil); err != nil {
		t.Fatal(err)
	}
	got := found(t, f, root)
	want := map[string]string{
		"code/app":     "active repository github:Owner/App",
		"dup/app-copy": "active repository github:owner/app",
	}
	if len(got) != len(want) {
		t.Errorf("found %v, want %v", got, want)
	}
	for path, desc := range want {
		if got[path] != desc {
			t.Errorf("%s: got %q, want %q", path, got[path], desc)
		}
	}
}

// projectID returns the ID of the project at path.
func projectID(t *testing.T, f fixture, path string) string {
	t.Helper()
	rows, err := f.svc.Projects(context.Background(), 1000)
	if err != nil {
		t.Fatal(err)
	}
	for _, r := range rows {
		if r.Path == path {
			return r.ID
		}
	}
	t.Fatalf("project %s not found", path)
	return ""
}

func TestDeleteFromDisk(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	if err := f.svc.Run(context.Background(), defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	var trashed []string
	trash = func(p string) error {
		trashed = append(trashed, p)
		return os.RemoveAll(p)
	}
	t.Cleanup(func() { trash = platform.MoveToTrash })

	app := filepath.Join(root, "code", "app")
	if err := f.svc.DeleteFromDisk(context.Background(), projectID(t, f, app)); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(app); !os.IsNotExist(err) {
		t.Errorf("folder still exists: %v", err)
	}
	if got := found(t, f, root)["code/app"]; got != "" {
		t.Errorf("project still listed: %q", got)
	}

	// A project without Git is never deleted.
	web := filepath.Join(root, "web")
	err := f.svc.DeleteFromDisk(context.Background(), projectID(t, f, web))
	if core.CodeOf(err) != core.CodeProjectDeleteRefused {
		t.Errorf("non-repository: err = %v", err)
	}
	if len(trashed) != 1 {
		t.Errorf("trashed %v", trashed)
	}

	// Unknown project.
	if err := f.svc.DeleteFromDisk(context.Background(), string(core.NewID())); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown: err = %v", err)
	}

	// Declining the system warning cancels.
	trash = func(string) error { return platform.ErrTrashAborted }
	lab := filepath.Join(root, "code", "lab")
	if err := f.svc.DeleteFromDisk(context.Background(), projectID(t, f, lab)); !errors.Is(err, platform.ErrTrashAborted) || core.CodeOf(err) != core.CodeCancelled {
		t.Errorf("aborted: err = %v", err)
	}
	if found(t, f, root)["code/lab"] == "" {
		t.Error("cancelled deletion removed the project")
	}
}

func TestCheckDeletableProtectsFolders(t *testing.T) {
	home := t.TempDir()
	appDir := filepath.Join(home, "AppData", "NEXORA")
	inside := filepath.Join(home, "code", "app")
	repo(t, inside, "")
	repo(t, filepath.Join(appDir, "data"), "")
	s := &Service{cfg: Config{Home: home, AppDirs: []string{appDir}}}

	if err := s.checkDeletable(inside, true); err != nil {
		t.Errorf("project inside the profile: %v", err)
	}
	for _, p := range []string{home, filepath.Dir(home), filepath.Join(appDir, "data"), filepath.VolumeName(home) + string(filepath.Separator)} {
		if p == string(filepath.Separator) && filepath.VolumeName(home) != "" {
			continue
		}
		if err := s.checkDeletable(p, false); core.CodeOf(err) != core.CodeProjectDeleteRefused {
			t.Errorf("%s: err = %v, want refused", p, err)
		}
	}
}

func TestAddProjectManually(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	ctx := context.Background()

	// Any folder, even without Git.
	notes := filepath.Join(root, "scripts")
	id, err := f.svc.AddProject(ctx, notes)
	if err != nil {
		t.Fatal(err)
	}
	if got := found(t, f, root)["scripts"]; got != "active " {
		t.Errorf("scripts = %q", got)
	}
	// A repository keeps its Git identity.
	if _, err := f.svc.AddProject(ctx, filepath.Join(root, "code", "lab")); err != nil {
		t.Fatal(err)
	}
	if got := found(t, f, root)["code/lab"]; got != "active repository gitlab:team/lab" {
		t.Errorf("code/lab = %q", got)
	}
	// Adding again keeps the same project.
	again, err := f.svc.AddProject(ctx, notes)
	if err != nil || again != id {
		t.Errorf("second add: id %s, err %v (want %s)", again, err, id)
	}
	// A hidden project comes back when added by hand.
	if err := f.svc.IgnoreProject(ctx, id); err != nil {
		t.Fatal(err)
	}
	if _, err := f.svc.AddProject(ctx, notes); err != nil {
		t.Fatal(err)
	}
	if found(t, f, root)["scripts"] == "" {
		t.Error("hidden project not restored")
	}
	// A folder added by hand stays after a scan, even inside an excluded
	// folder and without GitHub remote.
	private := filepath.Join(root, "private", "secret")
	if _, err := f.svc.AddProject(ctx, private); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.ExcludePath(ctx, filepath.Join(root, "scripts")); err != nil {
		t.Fatal(err)
	}
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	after := found(t, f, root)
	if after["scripts"] != "active " || after["private/secret"] != "active repository" || after["code/lab"] == "" {
		t.Errorf("manual projects after a scan: %v", after)
	}
	// A manual folder without Git can be deleted from the disk.
	trash = os.RemoveAll
	t.Cleanup(func() { trash = platform.MoveToTrash })
	if err := f.svc.DeleteFromDisk(ctx, projectID(t, f, notes)); err != nil {
		t.Errorf("delete manual folder: %v", err)
	}
	if _, err := f.svc.AddProject(ctx, filepath.Join(root, "nope")); core.CodeOf(err) != core.CodePathNotFound {
		t.Errorf("missing folder: err = %v", err)
	}
}

func TestIgnoredPathsAndRestore(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	ctx := context.Background()
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	app := filepath.Join(root, "code", "app")
	gone := filepath.Join(root, "code", "local")
	for _, p := range []string{app, gone} {
		if err := f.svc.IgnoreProject(ctx, projectID(t, f, p)); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.RemoveAll(gone); err != nil {
		t.Fatal(err)
	}
	list, err := f.svc.IgnoredPaths(ctx)
	if err != nil || len(list) != 2 {
		t.Fatalf("ignored = %+v, %v", list, err)
	}
	for _, ig := range list {
		id, err := f.svc.RestoreIgnored(ctx, ig.Key)
		if err != nil {
			t.Fatal(err)
		}
		if (id != "") != (ig.Path == app) {
			t.Errorf("%s restored as %q", ig.Path, id)
		}
	}
	if got := found(t, f, root)["code/app"]; got != "active repository github:Owner/App" {
		t.Errorf("restored project = %q", got)
	}
	if list, _ := f.svc.IgnoredPaths(ctx); len(list) != 0 {
		t.Errorf("still ignored: %+v", list)
	}
	if _, err := f.svc.RestoreIgnored(ctx, "unknown"); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("unknown key: %v", err)
	}
}
