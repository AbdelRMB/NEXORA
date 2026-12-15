package main

import (
	"github.com/wailsapp/wails/v3/pkg/application"

	"github.com/AbdelRMB/NEXORA/internal/app"
	"github.com/AbdelRMB/NEXORA/internal/core"
)

// registeredUIEvents lists the events registered below. It must match
// app.UIEventNames (tested).
var registeredUIEvents = []core.EventName{
	core.EventAppReady, core.EventSettingsChanged, core.EventJobProgress, core.EventJobFinished, app.EventResync,
}

// registerUIEvents declares every event forwarded to the frontend with its
// payload type: Wails generates typed bindings for them and rejects an
// emission with another type. The calls must stay direct for the binding
// generator to see them.
func registerUIEvents() {
	application.RegisterEvent[core.AppReady](string(core.EventAppReady))
	application.RegisterEvent[core.SettingsChanged](string(core.EventSettingsChanged))
	application.RegisterEvent[core.JobProgress](string(core.EventJobProgress))
	application.RegisterEvent[core.JobFinished](string(core.EventJobFinished))
	application.RegisterEvent[app.Resync](string(app.EventResync))
}
