package projects

import (
	"context"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/testutil/testdb"
)

func TestTags(t *testing.T) {
	ctx := context.Background()
	d := openDB(t)
	r := NewRepository(d, core.SystemClock{})
	insert(t, d, fixture{id: "a", name: "alpha"})
	insert(t, d, fixture{id: "b", name: "beta"})

	work, err := r.CreateTag(ctx, "  Work  ", "#FF0000")
	if err != nil || work.Name != "Work" || work.Color != "#ff0000" {
		t.Fatalf("create: %+v, %v", work, err)
	}
	if same, err := r.CreateTag(ctx, "work", ""); err != nil || same.ID != work.ID {
		t.Errorf("same name, other case: %+v, %v", same, err)
	}
	perso, _ := r.CreateTag(ctx, "perso", "")
	if err := r.TagProjects(ctx, []string{"a", "b"}, work.ID, true); err != nil {
		t.Fatal(err)
	}
	if err := r.TagProjects(ctx, []string{"b"}, perso.ID, true); err != nil {
		t.Fatal(err)
	}
	if err := r.UpdateTag(ctx, perso.ID, "WORK", ""); core.CodeOf(err) != core.CodeTagNameTaken {
		t.Errorf("rename to a taken name: %v", err)
	}
	if err := r.UpdateTag(ctx, perso.ID, "personal", "#00ff00"); err != nil {
		t.Fatal(err)
	}
	for _, bad := range []struct{ name, color string }{{"", ""}, {"x", "red"}, {string(make([]rune, 41)), ""}} {
		if _, err := r.CreateTag(ctx, bad.name, bad.color); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("%q %q accepted: %v", bad.name, bad.color, err)
		}
	}

	// Merge personal into work: b keeps one tag.
	if err := r.MergeTags(ctx, perso.ID, work.ID); err != nil {
		t.Fatal(err)
	}
	tags, err := r.ListTags(ctx)
	if err != nil || len(tags) != 1 || tags[0].Projects != 2 {
		t.Fatalf("tags after merge: %+v, %v", tags, err)
	}
	if err := r.TagProjects(ctx, []string{"a"}, work.ID, false); err != nil {
		t.Fatal(err)
	}
	if p, _ := r.Get(ctx, "a"); len(p.Tags) != 0 {
		t.Errorf("tag not removed: %+v", p.Tags)
	}
	if err := r.DeleteTag(ctx, work.ID); err != nil {
		t.Fatal(err)
	}
	if err := r.DeleteTag(ctx, work.ID); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("second delete: %v", err)
	}
}

func TestMetadataAndActivity(t *testing.T) {
	ctx := context.Background()
	clock := core.NewFakeClock(time.Date(2026, 3, 1, 0, 0, 0, 0, time.UTC))
	d := testdb.OpenWithClock(t, clock)
	r := NewRepository(d, clock)
	testdb.InsertProject(t, d, testdb.Project{ID: "a", Name: "alpha"})

	if err := r.Update(ctx, "a", Metadata{DisplayName: "Alpha", Notes: "Run task dev", Editor: "cursor", Color: "#ABCDEF", Icon: "rocket"}); err != nil {
		t.Fatal(err)
	}
	p, err := r.Get(ctx, "a")
	if err != nil || p.Title() != "Alpha" || p.Notes != "Run task dev" || p.Editor != "cursor" || p.Color != "#abcdef" || p.Icon != "rocket" {
		t.Fatalf("metadata = %+v, %v", p, err)
	}
	if err := r.Update(ctx, "a", Metadata{Notes: string(make([]rune, maxNotes+1))}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Errorf("long notes: %v", err)
	}

	if err := r.MarkOpened(ctx, "a", map[string]string{"editor": "Cursor"}); err != nil {
		t.Fatal(err)
	}
	clock.Advance(time.Hour)
	if err := r.RecordActivity(ctx, "a", ActivityTerminal, map[string]string{"shell": "pwsh"}); err != nil {
		t.Fatal(err)
	}
	list, err := r.ListActivity(ctx, "a", 10)
	if err != nil || len(list) != 2 || list[0].Kind != ActivityTerminal || list[1].Params["editor"] != "Cursor" {
		t.Fatalf("activity = %+v, %v", list, err)
	}
	if p, _ := r.Get(ctx, "a"); p.LastOpenedAt == 0 {
		t.Error("last opened not set")
	}
	clock.Advance(ActivityRetention)
	if n, err := r.PurgeActivity(ctx); err != nil || n != 1 {
		t.Errorf("purged %d, %v", n, err)
	}
	if err := r.MarkOpened(ctx, "missing", nil); core.CodeOf(err) != core.CodeNotFound {
		t.Errorf("open unknown project: %v", err)
	}
}
