package windowstate

import (
	"os"
	"path/filepath"
	"testing"
)

var (
	primary   = Rect{X: 0, Y: 0, Width: 1920, Height: 1040}
	secondary = Rect{X: 1920, Y: 0, Width: 2560, Height: 1400}
)

func TestFitKeepsVisibleWindow(t *testing.T) {
	t.Parallel()

	saved := Rect{X: 2000, Y: 100, Width: 1400, Height: 900}
	got, ok := Fit(saved, []Rect{primary, secondary}, 0, 1024, 640)
	if !ok || got != saved {
		t.Fatalf("Fit = %+v, %v; want %+v", got, ok, saved)
	}
}

func TestFitCentresWhenScreenDisconnected(t *testing.T) {
	t.Parallel()

	saved := Rect{X: 2000, Y: 100, Width: 1400, Height: 900}
	got, ok := Fit(saved, []Rect{primary}, 0, 1024, 640)
	want := Rect{X: 260, Y: 70, Width: 1400, Height: 900}
	if !ok || got != want {
		t.Fatalf("Fit = %+v, want %+v", got, want)
	}
}

func TestFitClampsSize(t *testing.T) {
	t.Parallel()

	got, _ := Fit(Rect{X: 0, Y: 0, Width: 500, Height: 9000}, []Rect{primary}, 0, 1024, 640)
	if got.Width != 1024 || got.Height != 1040 {
		t.Fatalf("size = %dx%d, want 1024x1040", got.Width, got.Height)
	}
}

func TestFitWithoutScreens(t *testing.T) {
	t.Parallel()

	if _, ok := Fit(Rect{Width: 1, Height: 1}, nil, 0, 1, 1); ok {
		t.Fatal("expected ok=false")
	}
}

func TestSaveAndLoad(t *testing.T) {
	t.Parallel()

	path := filepath.Join(t.TempDir(), "window.json")
	if _, ok, err := Load(path); ok || err != nil {
		t.Fatalf("missing file: ok=%v err=%v", ok, err)
	}

	want := State{Bounds: Rect{X: 10, Y: 20, Width: 1280, Height: 800}, Maximised: true}
	if err := Save(path, want); err != nil {
		t.Fatal(err)
	}
	got, ok, err := Load(path)
	if err != nil || !ok || got != want {
		t.Fatalf("Load = %+v, %v, %v; want %+v", got, ok, err, want)
	}

	if err := os.WriteFile(path, []byte("{broken"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, ok, err := Load(path); ok || err != nil {
		t.Fatalf("corrupted file: ok=%v err=%v", ok, err)
	}
}
