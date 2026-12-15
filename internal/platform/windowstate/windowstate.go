// Package windowstate saves and restores the main window size and position,
// and keeps the window visible when a screen has been disconnected.
package windowstate

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
)

// Rect is a rectangle in screen coordinates.
type Rect struct {
	X      int `json:"x"`
	Y      int `json:"y"`
	Width  int `json:"width"`
	Height int `json:"height"`
}

// State is the persisted window state.
type State struct {
	Bounds    Rect `json:"bounds"`
	Maximised bool `json:"maximised"`
}

// minVisible is the part of the window, in pixels, that must remain on a
// screen for a saved position to be reused.
const minVisible = 100

// Load reads the state file. ok is false when no usable state exists.
func Load(path string) (state State, ok bool, err error) {
	data, err := os.ReadFile(path) //nolint:gosec // path is built by the application
	if errors.Is(err, fs.ErrNotExist) {
		return State{}, false, nil
	}
	if err != nil {
		return State{}, false, err
	}
	if err := json.Unmarshal(data, &state); err != nil {
		// A corrupted file is discarded rather than blocking startup.
		return State{}, false, nil //nolint:nilerr // intentional fallback
	}
	if state.Bounds.Width <= 0 || state.Bounds.Height <= 0 {
		return State{}, false, nil
	}
	return state, true, nil
}

// Save writes the state file atomically.
func Save(path string, state State) error {
	data, err := json.MarshalIndent(state, "", "  ")
	if err != nil {
		return err
	}
	tmp, err := os.CreateTemp(filepath.Dir(path), ".window-*.json")
	if err != nil {
		return err
	}
	if _, err := tmp.Write(data); err != nil {
		_ = tmp.Close()
		_ = os.Remove(tmp.Name())
		return err
	}
	if err := tmp.Close(); err != nil {
		_ = os.Remove(tmp.Name())
		return err
	}
	if err := os.Rename(tmp.Name(), path); err != nil {
		_ = os.Remove(tmp.Name())
		return fmt.Errorf("save window state: %w", err)
	}
	return nil
}

// Fit adapts saved bounds to the current screens (their work areas).
//
// The size is clamped between min and the largest screen. If less than
// minVisible pixels of the window would be visible in each direction on any
// screen (for example because that screen was disconnected), the window is
// centred on the primary screen. ok is false when screens is empty.
func Fit(saved Rect, screens []Rect, primary int, minWidth, minHeight int) (Rect, bool) {
	if len(screens) == 0 || primary < 0 || primary >= len(screens) {
		return Rect{}, false
	}

	maxW, maxH := 0, 0
	for _, s := range screens {
		maxW = max(maxW, s.Width)
		maxH = max(maxH, s.Height)
	}
	fitted := saved
	fitted.Width = clamp(saved.Width, minWidth, maxW)
	fitted.Height = clamp(saved.Height, minHeight, maxH)

	for _, s := range screens {
		if overlap(fitted.X, fitted.Width, s.X, s.Width) >= min(minVisible, fitted.Width) &&
			overlap(fitted.Y, fitted.Height, s.Y, s.Height) >= min(minVisible, fitted.Height) {
			return fitted, true
		}
	}

	p := screens[primary]
	fitted.Width = min(fitted.Width, p.Width)
	fitted.Height = min(fitted.Height, p.Height)
	fitted.X = p.X + (p.Width-fitted.Width)/2
	fitted.Y = p.Y + (p.Height-fitted.Height)/2
	return fitted, true
}

func clamp(v, lo, hi int) int {
	if hi < lo {
		hi = lo
	}
	return min(max(v, lo), hi)
}

func overlap(start, length, otherStart, otherLength int) int {
	return max(0, min(start+length, otherStart+otherLength)-max(start, otherStart))
}
