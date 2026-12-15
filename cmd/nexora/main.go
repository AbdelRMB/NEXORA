// Command nexora is the desktop application entry point.
//
// It is the composition root: every service is built here and injected
// explicitly. No package keeps global mutable state.
//
// Startup order: environment, directories, database and migrations,
// services, then the window.
package main

import (
	"context"
	"fmt"
	"log"
	"os"
	"time"

	"github.com/wailsapp/wails/v3/pkg/application"

	nexora "github.com/AbdelRMB/NEXORA"
	"github.com/AbdelRMB/NEXORA/internal/app"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/platform"
)

const (
	appName = "NEXORA"
	// appID identifies the application (single-instance lock, Windows
	// manifest). It must never change: data folders depend on it.
	appID = "com.nexora.app"
)

func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}

func run() error {
	if err := platform.LoadDevEnv(); err != nil {
		return fmt.Errorf("load .env: %w", err)
	}

	paths, err := platform.ResolvePaths(os.Getenv)
	if err != nil {
		return err
	}
	if err := paths.Ensure(); err != nil {
		return err
	}

	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	conn, err := db.Open(ctx, paths.DatabaseFile())
	if err != nil {
		return err
	}
	defer conn.Close() //nolint:errcheck // closed on exit
	if _, err := db.Migrate(ctx, conn); err != nil {
		return err
	}

	var window *application.WebviewWindow
	wailsApp := application.New(application.Options{
		Name:        appName,
		Description: "Developer control center",
		Services: []application.Service{
			application.NewService(app.NewAppService(paths)),
		},
		Assets: application.AssetOptions{
			Handler: application.AssetFileServerFS(nexora.FrontendAssets),
		},
		SingleInstance: &application.SingleInstanceOptions{
			UniqueID: appID,
			OnSecondInstanceLaunch: func(application.SecondInstanceData) {
				if window != nil {
					window.UnMinimise()
					window.Show()
					window.Focus()
				}
			},
		},
		Mac: application.MacOptions{
			ApplicationShouldTerminateAfterLastWindowClosed: true,
		},
	})

	window = newMainWindow(wailsApp, paths.WindowStateFile())
	return wailsApp.Run()
}
