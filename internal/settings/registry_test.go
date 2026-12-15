package settings

import (
	"context"
	"path/filepath"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
)

func newRegistry(t *testing.T) (*Registry, *db.DB, *core.Bus) {
	t.Helper()
	ctx := context.Background()
	d, err := db.Open(ctx, filepath.Join(t.TempDir(), "nexora.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = d.Close() })
	clock := core.NewFakeClock(time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC))
	if _, err := db.Migrate(ctx, d, t.TempDir(), clock); err != nil {
		t.Fatal(err)
	}
	bus := core.NewBus(clock)
	t.Cleanup(bus.Close)
	r := NewRegistry(d, bus, clock)
	if err := r.Define(CoreDefinitions()...); err != nil {
		t.Fatal(err)
	}
	if err := r.Define(Definition{Key: "test.count", Kind: Int, Default: 5, Min: 1, Max: 10}); err != nil {
		t.Fatal(err)
	}
	return r, d, bus
}

func TestDefaultsAndTypedGet(t *testing.T) {
	r, _, _ := newRegistry(t)
	if Get[string](r, KeyTheme) != "system" || Get[int64](r, "test.count") != 5 || Get[bool](r, KeyReduceMotion) {
		t.Fatal("defaults")
	}
	if len(r.Schema()) != len(CoreDefinitions())+1 {
		t.Fatal("schema")
	}
}

func TestSetValidatesAndPersists(t *testing.T) {
	r, d, bus := newRegistry(t)
	ctx := context.Background()
	events, unsubscribe := bus.Subscribe(core.Names(core.EventSettingsChanged), 4)
	defer unsubscribe()
	var notified []string
	r.OnChange(func(keys []string) { notified = keys })

	err := r.Set(ctx, map[string]any{KeyTheme: "dark", "test.count": float64(7), KeyAccent: "#AABBCC"})
	if err != nil {
		t.Fatal(err)
	}
	if len(notified) != 3 {
		t.Fatalf("listeners got %v", notified)
	}
	evt := <-events
	if keys := evt.Payload.(core.SettingsChanged).Keys; len(keys) != 3 || keys[0] != KeyAccent {
		t.Fatalf("event keys %v", keys)
	}

	invalid := []map[string]any{
		{KeyTheme: "purple"},
		{"test.count": float64(11)},
		{"test.count": 2.5},
		{KeyAccent: "red"},
		{KeyReduceMotion: "yes"},
		{"unknown.key": true},
	}
	for _, change := range invalid {
		if err := r.Set(ctx, change); core.CodeOf(err) != core.CodeInvalidArgument {
			t.Errorf("Set(%v) = %v", change, err)
		}
	}
	// A failed batch changes nothing.
	if err := r.Set(ctx, map[string]any{KeyTheme: "light", "test.count": 99.0}); err == nil || Get[string](r, KeyTheme) != "dark" {
		t.Fatal("partial batch applied")
	}

	// Values survive a reload; defaults are not stored.
	if err := r.Set(ctx, map[string]any{"test.count": 5.0}); err != nil {
		t.Fatal(err)
	}
	rows, _ := d.Read().ListSettings(ctx)
	if len(rows) != 2 {
		t.Fatalf("stored rows %v", rows)
	}
	reloaded := NewRegistry(d, nil, core.SystemClock{})
	_ = reloaded.Define(CoreDefinitions()...)
	_ = reloaded.Define(Definition{Key: "test.count", Kind: Int, Default: 5, Min: 1, Max: 10})
	if err := reloaded.Load(ctx); err != nil {
		t.Fatal(err)
	}
	if Get[string](reloaded, KeyTheme) != "dark" || Get[string](reloaded, KeyAccent) != "#AABBCC" {
		t.Fatal("reload")
	}

	if err := r.Reset(ctx, nil); err != nil {
		t.Fatal(err)
	}
	if rows, _ := d.Read().ListSettings(ctx); len(rows) != 0 || Get[string](r, KeyTheme) != "system" {
		t.Fatal("reset")
	}
}

func TestLoadIgnoresStaleValues(t *testing.T) {
	r, d, _ := newRegistry(t)
	ctx := context.Background()
	if _, err := d.Writer().ExecContext(ctx, `INSERT INTO settings VALUES ('appearance.theme', '"sepia"', 0), ('gone.key', '1', 0), ('test.count', '3', 0)`); err != nil {
		t.Fatal(err)
	}
	if err := r.Load(ctx); err != nil {
		t.Fatal(err)
	}
	if Get[string](r, KeyTheme) != "system" || Get[int64](r, "test.count") != 3 {
		t.Fatal("stale values must fall back to the default")
	}
}

func TestDefineRejectsMistakes(t *testing.T) {
	r, _, _ := newRegistry(t)
	for _, def := range []Definition{
		{Key: KeyTheme, Kind: Bool, Default: false},
		{Key: "Bad Key", Kind: Bool, Default: false},
		{Key: "x.y", Kind: Enum, Default: "c", Options: []string{"a"}},
	} {
		if err := r.Define(def); err == nil {
			t.Errorf("Define(%+v) accepted", def)
		}
	}
}
