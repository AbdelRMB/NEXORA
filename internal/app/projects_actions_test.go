package app

import (
	"context"
	"os"
	"path/filepath"
	"testing"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/editors"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

type actionsFixture struct {
	s        *ProjectsService
	launched []process.LaunchCmd
	revealed []string
	editors  []editors.Editor
}

func newActionsFixture(t *testing.T) (*actionsFixture, []string) {
	t.Helper()
	d := testdb.Open(t)
	bus := core.NewBus(core.SystemClock{})
	t.Cleanup(bus.Close)
	svc := discovery.NewService(discovery.Config{
		DB: d, Bus: bus, Clock: core.SystemClock{}, Logger: core.DiscardLogger(),
		Getenv: func(string) string { return "" }, Volumes: func() ([]platform.Volume, error) { return nil, nil },
	})
	f := &actionsFixture{}
	f.s = NewProjectsService(projects.NewRepository(d, core.SystemClock{}), nil)
	f.s.actions = &projectActions{
		discovery: svc, bus: bus,
		editors: func() ([]editors.Editor, string) { return f.editors, "" },
		launch:  func(c process.LaunchCmd) error { f.launched = append(f.launched, c); return nil },
		reveal:  func(p string) error { f.revealed = append(f.revealed, p); return nil },
	}
	var ids []string
	for _, name := range []string{"one", "two"} {
		dir := filepath.Join(t.TempDir(), name)
		if err := os.MkdirAll(dir, 0o750); err != nil {
			t.Fatal(err)
		}
		id, err := svc.AddProject(context.Background(), dir)
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, id)
	}
	return f, ids
}

func TestRemoveNeverTouchesTheDisk(t *testing.T) {
	f, ids := newActionsFixture(t)
	ctx := context.Background()
	paths := make([]string, len(ids))
	for i, id := range ids {
		p, _ := f.s.Get(ctx, id)
		paths[i] = p.Summary.Path
	}
	if err := f.s.Remove(ctx, ids[:1], false); err != nil {
		t.Fatal(err)
	}
	if err := f.s.Remove(ctx, ids[1:], true); err != nil {
		t.Fatal(err)
	}
	for _, p := range paths {
		if _, err := os.Stat(p); err != nil {
			t.Errorf("%s touched: %v", p, err)
		}
	}
	ignored, err := f.s.actions.discovery.IgnoredPaths(ctx)
	if err != nil || len(ignored) != 1 || ignored[0].Path != paths[1] {
		t.Errorf("ignored = %+v, %v", ignored, err)
	}
	if err := f.s.Remove(ctx, []string{"not-an-id"}, false); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("invalid id: %v", err)
	}
}

func TestOpenProject(t *testing.T) {
	f, ids := newActionsFixture(t)
	ctx := context.Background()
	if err := f.s.Open(ctx, ids[0], "editor"); core.CodeOf(err) != core.CodeEditorNotFound {
		t.Errorf("no editor: %v", err)
	}
	f.editors = []editors.Editor{
		{ID: "vscode", Kind: editors.KindVSCode, Path: `C:\Code.exe`},
		{ID: "cursor", Kind: editors.KindVSCode, Path: `C:\Cursor.exe`, Name: "Cursor"},
	}
	// The editor of the project wins over the default one.
	if err := f.s.Update(ctx, ids[0], dto.ProjectMetadata{Editor: "cursor"}); err != nil {
		t.Fatal(err)
	}
	if err := f.s.Open(ctx, ids[0], "editor"); err != nil {
		t.Fatal(err)
	}
	if err := f.s.Open(ctx, ids[1], "explorer"); err != nil {
		t.Fatal(err)
	}
	p, _ := f.s.Get(ctx, ids[0])
	if len(f.launched) != 1 || f.launched[0].Program != `C:\Cursor.exe` || f.launched[0].Args[0] != p.Summary.Path {
		t.Errorf("launched %+v", f.launched)
	}
	if len(f.revealed) != 1 || p.Summary.LastOpenedAt == 0 {
		t.Errorf("revealed %v, last opened %d", f.revealed, p.Summary.LastOpenedAt)
	}
	activity, err := f.s.Activity(ctx, ids[0])
	if err != nil || len(activity) != 1 || activity[0].Params["editor"] != "Cursor" {
		t.Errorf("activity = %+v, %v", activity, err)
	}
	if err := f.s.Open(ctx, ids[0], "browser"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("unknown target: %v", err)
	}
}

func TestStatusesAndRelocate(t *testing.T) {
	f, ids := newActionsFixture(t)
	ctx := context.Background()
	if err := f.s.SetStatus(ctx, ids, "archived"); err != nil {
		t.Fatal(err)
	}
	if p, _ := f.s.Get(ctx, ids[0]); p.Summary.Status != "archived" {
		t.Errorf("status = %s", p.Summary.Status)
	}
	if err := f.s.SetStatus(ctx, ids, "missing"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("status set by discovery: %v", err)
	}
	if err := f.s.SetFavorites(ctx, ids, true); err != nil {
		t.Fatal(err)
	}

	// The folder moved: point the project to it.
	p, _ := f.s.Get(ctx, ids[1])
	moved := p.Summary.Path + "-moved"
	if err := os.Rename(p.Summary.Path, moved); err != nil {
		t.Fatal(err)
	}
	if err := f.s.Relocate(ctx, ids[1], moved); err != nil {
		t.Fatal(err)
	}
	if p, _ := f.s.Get(ctx, ids[1]); p.Summary.Path != moved {
		t.Errorf("path = %s", p.Summary.Path)
	}
	other, _ := f.s.Get(ctx, ids[0])
	if err := f.s.Relocate(ctx, ids[1], other.Summary.Path); core.CodeOf(err) != core.CodeConflict {
		t.Errorf("relocate onto another project: %v", err)
	}
}
