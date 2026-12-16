// Command nexora is the desktop application entry point.
//
// It is the composition root: every service is built here and injected
// explicitly. No package keeps global mutable state.
//
// Startup order: logs, directories, database and migrations, settings,
// secrets, services, then the window. Work that is not needed for the first
// display starts after the window is shown (Runtime.Ready).
package main

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"slices"
	"strconv"
	"sync/atomic"
	"time"

	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"

	nexora "github.com/AbdelRMB/NEXORA"
	"github.com/AbdelRMB/NEXORA/internal/app"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/editors"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/i18n"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
	"github.com/AbdelRMB/NEXORA/internal/settings"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

const (
	appName = "NEXORA"
	// appID identifies the application (single-instance lock, Windows
	// manifest). It must never change: data folders depend on it.
	appID = "com.nexora.app"
	// startupTimeout bounds opening and migrating the database.
	startupTimeout = 30 * time.Second
	// jobConcurrency is the number of background jobs run at once.
	jobConcurrency = 4
)

func main() {
	if err := run(); err != nil {
		showStartupError(err)
		os.Exit(1)
	}
}

func run() error {
	if err := platform.LoadDevEnv(); err != nil {
		return fmt.Errorf("load .env: %w", err)
	}
	// Restarted by the previous instance (restore of a backup): wait for it
	// to end, so that the single-instance lock and the database are free.
	if pid := afterPID(os.Args[1:]); pid > 0 {
		platform.WaitProcessExit(pid, 15*time.Second)
	}
	paths, err := platform.ResolvePaths(os.Getenv)
	if err != nil {
		return err
	}
	if err := paths.Ensure(); err != nil {
		return err
	}

	clock := core.SystemClock{}
	logging := app.NewLogging(paths.Logs, platform.DevBuild, clock, os.Getenv)
	defer logging.Close() //nolint:errcheck // flushed on exit
	logger := logging.Logger
	logger.Info("starting", slog.String("version", core.Version), slog.String("commit", core.Commit),
		slog.String("os", platform.CurrentOS().OS), slog.String("osVersion", platform.CurrentOS().Version))

	ctx, cancel := context.WithTimeout(context.Background(), startupTimeout)
	defer cancel()
	restored, err := db.ApplyPendingRestore(paths.DatabaseFile(), paths.Backups, clock)
	if err != nil {
		logger.Error("cannot restore the backup", slog.Any("error", err))
	} else if restored != "" {
		logger.Info("backup restored", slog.String("backup", restored))
	}
	database, err := db.Open(ctx, paths.DatabaseFile())
	if err != nil {
		logger.Error("cannot open the database", slog.Any("error", err))
		return err
	}
	defer database.Close() //nolint:errcheck // closed on exit
	migration, err := db.Migrate(ctx, database, paths.Backups, clock)
	if err != nil {
		logger.Error("cannot migrate the database", slog.Any("error", err))
		return err
	}
	if migration.From != migration.To {
		logger.Info("database migrated", slog.Int64("from", migration.From), slog.Int64("to", migration.To),
			slog.String("backup", migration.Backup))
	}

	bus := core.NewBus(clock)
	registry := settings.NewRegistry(database, bus, clock)
	definitions := slices.Concat(settings.CoreDefinitions(), settings.DiscoveryDefinitions(), settings.GitDefinitions(), settings.TerminalDefinitions(), settings.BackupDefinitions(), settings.EditorDefinitions(), settings.GitHubDefinitions())
	if err := registry.Define(definitions...); err != nil {
		return err
	}
	if err := registry.Load(ctx); err != nil {
		return err
	}

	runner := process.NewRunner(logger)
	runner.SetLimit(git.ProcessCategory, 4)
	runner.SetLimit("tools", 2)

	terminals := terminal.NewManager(terminal.NewDetector(runner, logger), clock, logger, func() terminal.CustomShell {
		return terminal.CustomShell{
			Path: settings.Get[string](registry, settings.KeyTerminalCustomShellPath),
			Args: settings.Get[string](registry, settings.KeyTerminalCustomShellArgs),
		}
	})

	// The editors are detected again at each use: installing one needs no
	// restart.
	installedEditors := func() ([]editors.Editor, string) {
		return editors.Detect(editors.DefaultSystem(), settings.Get[string](registry, settings.KeyEditorCustom)),
			settings.Get[string](registry, settings.KeyEditorDefault)
	}
	terminals.SetEditor(func() (editors.Editor, bool) {
		list, preferred := installedEditors()
		return editors.Pick(list, preferred)
	})

	home, _ := os.UserHomeDir()
	scanner := discovery.NewService(discovery.Config{
		DB: database, Bus: bus, Clock: clock, Logger: logger, Getenv: os.Getenv, Home: home,
		AppDirs: []string{paths.Data, paths.Backups, paths.Logs, paths.Cache},
	})

	vault := secrets.NewSystemStore()
	githubAuth := github.NewAuth(github.AuthConfig{
		DB: database, Store: vault, Bus: bus, Clock: clock, Logger: logger, ClientID: core.GitHubClientID,
	})
	githubClient := github.NewClient(github.Config{DB: database, Bus: bus, Clock: clock, Tokens: githubAuth, Logger: logger})
	githubAuth.Attach(githubClient)

	runtime := app.NewRuntime(app.Deps{
		Paths:     paths,
		Logging:   logging,
		Clock:     clock,
		DB:        database,
		Bus:       bus,
		Settings:  registry,
		Secrets:   vault,
		GitHub:    app.GitHubParts{Auth: githubAuth, Client: githubClient},
		Runner:    runner,
		Jobs:      jobs.NewManager(bus, logger, clock, jobConcurrency),
		Discovery: scanner,
		Projects:  projects.NewRepository(database, clock),
		Git:       git.NewStatuses(git.New(runner, logger), database, bus, clock, logger),
		Terminal:  terminals,
		Backups:   db.NewBackups(database, paths.Backups, clock),
		Editors:   installedEditors,
		Relaunch: func() error {
			exe, err := os.Executable()
			if err != nil {
				return core.E(core.CodeInternal, err)
			}
			if err := runner.Launch(process.LaunchCmd{
				Program: exe, Args: []string{"--after-pid", strconv.Itoa(os.Getpid())},
			}); err != nil {
				return err
			}
			if quit := quitApp.Load(); quit != nil {
				(*quit)()
			}
			return nil
		},
		Quit: func() {
			if quit := quitApp.Load(); quit != nil {
				(*quit)()
			}
		},
		Restored: restored,
		// Every launch looks for the GitHub repositories of the computer.
		ScanOnStartup: true,
	})

	registerUIEvents()

	var window *application.WebviewWindow
	wailsApp := application.New(application.Options{
		Name:        appName,
		Description: "Developer control center",
		Logger:      logging.QuietLogger("wails"),
		// Keep in sync with app.BoundServiceTypes (checked by a test).
		Services: []application.Service{
			application.NewService(runtime.App),
			application.NewService(runtime.Settings),
			application.NewService(runtime.Jobs),
			application.NewService(runtime.Discovery),
			application.NewService(runtime.Projects),
			application.NewService(runtime.Git),
			application.NewService(runtime.Terminal),
			application.NewService(runtime.Backup),
			application.NewService(runtime.GitHub),
		},
		MarshalError: app.MarshalError,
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
		OnShutdown: runtime.Shutdown,
		Windows:    application.WindowsOptions{AdditionalBrowserArgs: devBrowserArgs()},
		Mac: application.MacOptions{
			ApplicationShouldTerminateAfterLastWindowClosed: true,
		},
	})
	quit := wailsApp.Quit
	quitApp.Store(&quit)
	runtime.Start(wailsApp.Event)
	// Terminal input and output: binary, ordered frames with backpressure,
	// reachable only from the application window.
	wailsApp.HandleStream(terminal.StreamName, func(conn *application.StreamConn) { terminals.Serve(conn) })

	window = newMainWindow(wailsApp, paths.WindowStateFile(), logger, func() bool {
		return runtime.AllowClose(context.Background())
	})
	wailsApp.Event.OnApplicationEvent(events.Common.ApplicationStarted, func(*application.ApplicationEvent) {
		runtime.Ready(context.Background())
	})
	err = wailsApp.Run()
	// On Windows, closing the last window ends Run without the OnShutdown
	// hooks (they only run on Quit): stop the background work here too.
	runtime.Shutdown()
	return err
}

// quitApp ends the application; set once the Wails application exists.
var quitApp atomic.Pointer[func()]

// afterPID reads "--after-pid <pid>" from the arguments: the instance that
// asked for this restart.
func afterPID(args []string) int {
	for i := 0; i+1 < len(args); i++ {
		if args[i] == "--after-pid" {
			if pid, err := strconv.Atoi(args[i+1]); err == nil && pid > 0 {
				return pid
			}
		}
	}
	return 0
}

// showStartupError tells the user why the application cannot start, in their
// language, with a native dialog (no window exists yet).
func showStartupError(err error) {
	catalog, cerr := i18n.Load(nexora.Locales, "frontend/src/locales")
	if cerr != nil {
		platform.ShowFatalError(appName, err.Error())
		return
	}
	lang := catalog.Match(platform.UserLocale())
	message := err.Error()
	if appErr, ok := errors.AsType[*core.AppError](err); ok {
		message = catalog.T(lang, "common:errors."+string(appErr.Code), appErr.Params)
	}
	platform.ShowFatalError(catalog.T(lang, "common:startup.failed", nil), message)
}
