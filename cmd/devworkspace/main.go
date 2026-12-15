// Command devworkspace is the desktop application entry point.
//
// It is the composition root: every service is built here and injected
// explicitly. No package keeps global mutable state.
package main

import (
	"log"

	"github.com/wailsapp/wails/v3/pkg/application"

	devworkspace "github.com/AbdelRMB/NEXORA"
	"github.com/AbdelRMB/NEXORA/internal/app"
)

const (
	appName       = "Dev Workspace"
	minWidth      = 1024
	minHeight     = 640
	defaultWidth  = 1280
	defaultHeight = 800
)

func main() {
	wailsApp := application.New(application.Options{
		Name:        appName,
		Description: "Developer control center",
		Services: []application.Service{
			application.NewService(app.NewAppService()),
		},
		Assets: application.AssetOptions{
			Handler: application.AssetFileServerFS(devworkspace.FrontendAssets),
		},
		Mac: application.MacOptions{
			ApplicationShouldTerminateAfterLastWindowClosed: true,
		},
	})

	wailsApp.Window.NewWithOptions(application.WebviewWindowOptions{
		Title:            appName,
		Width:            defaultWidth,
		Height:           defaultHeight,
		MinWidth:         minWidth,
		MinHeight:        minHeight,
		BackgroundColour: application.NewRGB(17, 17, 19),
		URL:              "/",
	})

	if err := wailsApp.Run(); err != nil {
		log.Fatal(err)
	}
}
