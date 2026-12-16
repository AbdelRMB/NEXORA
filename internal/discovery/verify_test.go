package discovery

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/testutil/fstree"
)

func TestVerifyKnownProjects(t *testing.T) {
	root := tree(t)
	f := newFixture(t, root)
	ctx := context.Background()
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	events, unsubscribe := f.bus.Subscribe(core.Names(EventProjectsVerified), 4)
	defer unsubscribe()

	app := filepath.Join(root, "code", "app")
	moved := filepath.Join(root, "code", "app-moved")
	if err := os.Rename(app, moved); err != nil {
		t.Fatal(err)
	}
	// Another branch in a present repository.
	if err := os.WriteFile(filepath.Join(root, "dup", "app-copy", ".git", "HEAD"), []byte("ref: refs/heads/feature\n"), 0o600); err != nil {
		t.Fatal(err)
	}

	res, err := f.svc.Verify(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if res.Checked == 0 || len(res.Missing) != 1 || len(res.Restored) != 0 {
		t.Fatalf("verify = %+v", res)
	}
	if got := found(t, f, root)["code/app"]; got != "missing repository github:Owner/App" {
		t.Errorf("code/app = %q", got)
	}
	var branch string
	if err := f.db.Writer().QueryRow(`SELECT g.head_branch FROM git_repositories g JOIN projects p ON p.id = g.project_id
		WHERE p.path = ?`, filepath.Join(root, "dup", "app-copy")).Scan(&branch); err != nil || branch != "feature" {
		t.Errorf("branch = %q, %v", branch, err)
	}
	select {
	case e := <-events:
		if v, ok := e.Payload.(Verified); !ok || len(v.Missing) != 1 {
			t.Errorf("event payload %+v", e.Payload)
		}
	default:
		t.Error("no event")
	}

	// Back where it was: active again.
	if err := os.Rename(moved, app); err != nil {
		t.Fatal(err)
	}
	res, err = f.svc.Verify(ctx)
	if err != nil || len(res.Restored) != 1 || len(res.Missing) != 0 {
		t.Fatalf("second verify = %+v, %v", res, err)
	}
	if got := found(t, f, root)["code/app"]; got != "active repository github:Owner/App" {
		t.Errorf("restored code/app = %q", got)
	}
}

func TestDetectLanguages(t *testing.T) {
	tr := fstree.New(t)
	tr.Repo("code/app", fstree.RepoOptions{}).File("code/app/go.mod", "module app")
	for i := range 5 {
		tr.File(fmt.Sprintf("code/app/pkg/f%d.go", i), "package pkg")
	}
	f := newFixture(t, tr.Root)
	ctx := context.Background()
	if err := f.svc.Run(ctx, defaultOptions(), nil, nil); err != nil {
		t.Fatal(err)
	}
	n, err := f.svc.DetectLanguages(ctx, 10)
	if err != nil || n != 1 {
		t.Fatalf("detected %d, %v", n, err)
	}
	var lang string
	if err := f.db.Writer().QueryRow(`SELECT detected_language FROM projects`).Scan(&lang); err != nil || lang != "go" {
		t.Errorf("language = %q, %v", lang, err)
	}
	// Recently examined: not examined again.
	if n, _ := f.svc.DetectLanguages(ctx, 10); n != 0 {
		t.Errorf("examined again: %d", n)
	}
}
