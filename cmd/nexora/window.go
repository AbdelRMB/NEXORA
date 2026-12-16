package main

import (
	"log/slog"

	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"

	"github.com/AbdelRMB/NEXORA/internal/platform/windowstate"
)

const (
	minWidth      = 1024
	minHeight     = 640
	defaultWidth  = 1280
	defaultHeight = 800
)

// newMainWindow creates the main window hidden, restores its saved size and
// position once the screens are known, and saves them when it closes.
// allowClose tells whether the window may close now; when it may not (a
// program runs in a terminal), the interface asks for a confirmation.
func newMainWindow(a *application.App, statePath string, logger *slog.Logger, allowClose func() bool) *application.WebviewWindow {
	window := a.Window.NewWithOptions(application.WebviewWindowOptions{
		Title:            appName,
		Width:            defaultWidth,
		Height:           defaultHeight,
		MinWidth:         minWidth,
		MinHeight:        minHeight,
		Hidden:           true,
		BackgroundColour: application.NewRGB(17, 17, 19),
		URL:              "/",
	})

	saved, hasSaved, err := windowstate.Load(statePath)
	if err != nil {
		logger.Warn("window state", slog.Any("error", err))
	}

	a.Event.OnApplicationEvent(events.Common.ApplicationStarted, func(*application.ApplicationEvent) {
		if hasSaved {
			restore(a, window, saved)
		}
		window.Show()
	})

	window.RegisterHook(events.Common.WindowClosing, func(e *application.WindowEvent) {
		if !allowClose() {
			e.Cancel()
			return
		}
		state := windowstate.State{Maximised: window.IsMaximised()}
		if state.Maximised && hasSaved {
			// Keep the size the window had before it was maximised.
			state.Bounds = saved.Bounds
		} else {
			b := window.Bounds()
			state.Bounds = windowstate.Rect{X: b.X, Y: b.Y, Width: b.Width, Height: b.Height}
		}
		if window.IsMinimised() {
			return
		}
		if err := windowstate.Save(statePath, state); err != nil {
			logger.Warn("window state", slog.Any("error", err))
		}
	})

	return window
}

func restore(a *application.App, window *application.WebviewWindow, saved windowstate.State) {
	screens := a.Screen.GetAll()
	areas := make([]windowstate.Rect, 0, len(screens))
	primary := 0
	for i, s := range screens {
		areas = append(areas, windowstate.Rect{X: s.WorkArea.X, Y: s.WorkArea.Y, Width: s.WorkArea.Width, Height: s.WorkArea.Height})
		if s.IsPrimary {
			primary = i
		}
	}
	bounds, ok := windowstate.Fit(saved.Bounds, areas, primary, minWidth, minHeight)
	if !ok {
		return
	}
	window.SetBounds(application.Rect{X: bounds.X, Y: bounds.Y, Width: bounds.Width, Height: bounds.Height})
	if saved.Maximised {
		window.Maximise()
	}
}
