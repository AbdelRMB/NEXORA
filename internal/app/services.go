package app

import (
	"context"
	"log/slog"
	"path/filepath"
	"reflect"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/editors"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/process"
	"github.com/AbdelRMB/NEXORA/internal/projects"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
	"github.com/AbdelRMB/NEXORA/internal/settings"
	"github.com/AbdelRMB/NEXORA/internal/terminal"
)

// BoundServiceTypes lists the type of every service bound to the frontend.
//
// cmd/nexora must bind exactly the services of Runtime, in this order. The list feeds the
// IPC surface report in docs/SECURITY.md (go run ./scripts/ipcsurface),
// which is reviewed in every pull request.
func BoundServiceTypes() []reflect.Type {
	return []reflect.Type{
		reflect.TypeFor[*AppService](),
		reflect.TypeFor[*SettingsService](),
		reflect.TypeFor[*JobsService](),
		reflect.TypeFor[*DiscoveryService](),
		reflect.TypeFor[*ProjectsService](),
		reflect.TypeFor[*GitService](),
		reflect.TypeFor[*TerminalService](),
		reflect.TypeFor[*BackupService](),
		reflect.TypeFor[*GitHubService](),
	}
}

// Deps are the infrastructure components built by the composition root.
type Deps struct {
	Paths     platform.Paths
	Logging   *Logging
	Clock     core.Clock
	DB        *db.DB
	Bus       *core.Bus
	Settings  *settings.Registry
	Secrets   secrets.Store
	Runner    *process.Runner
	Jobs      *jobs.Manager
	Discovery *discovery.Service
	Projects  *projects.Repository
	Git       *git.Statuses
	Terminal  *terminal.Manager
	Backups   *db.Backups
	GitHub    GitHubParts
	// Editors lists the installed editors and the ID of the default one
	// (settings).
	Editors func() ([]editors.Editor, string)
	// Relaunch starts the application again and quits this instance
	// (restoring a backup).
	Relaunch func() error
	// Quit ends the application (after a confirmation of the user).
	Quit func()
	// Restored is the backup applied at this start, empty when none: the
	// database is checked at once.
	Restored string
	// ScanOnStartup starts a discovery scan once the window is shown.
	ScanOnStartup bool
}

// Runtime holds the bound services and the lifecycle of the application.
type Runtime struct {
	// Bound services.
	App       *AppService
	Settings  *SettingsService
	Jobs      *JobsService
	Discovery *DiscoveryService
	Projects  *ProjectsService
	Git       *GitService
	Terminal  *TerminalService
	Backup    *BackupService
	GitHub    *GitHubService

	deps     Deps
	logger   *slog.Logger
	bridge   *Bridge
	shutdown sync.Once
	// stopWatch ends the goroutine that follows the scans.
	stopWatch func()
	watching  sync.WaitGroup
	// bg runs the periodic work once the window is shown.
	bg atomic.Pointer[background]
	// gitQueue reads the Git statuses in the background, most urgent first.
	gitQueue *git.Queue
}

// NewRuntime builds the bound services from deps and applies the settings
// that the core itself consumes (log level).
func NewRuntime(deps Deps) *Runtime {
	logger := deps.Logging.Logger
	r := &Runtime{deps: deps, logger: core.ModuleLogger(logger, "app")}
	r.App = NewAppService(deps.Paths, logger)
	r.Settings = NewSettingsService(deps.Settings, logger)
	r.Jobs = NewJobsService(deps.Jobs, logger)
	r.Discovery = NewDiscoveryService(deps.Discovery, deps.Jobs, deps.Settings, logger)
	r.Projects = NewProjectsService(deps.Projects, logger)
	if deps.Discovery != nil && deps.Runner != nil {
		r.Projects.actions = &projectActions{
			discovery: deps.Discovery, bus: deps.Bus, editors: deps.Editors, launch: deps.Runner.Launch,
			reveal: platform.Reveal,
		}
	}
	r.Git = NewGitService(deps.Git, deps.Jobs, logger)
	if deps.Git != nil {
		r.gitQueue = git.NewQueue(deps.Git, git.DefaultRefreshConcurrency)
		r.Git.deps = &gitDeps{
			bus: deps.Bus, discovery: deps.Discovery, projects: deps.Projects, settings: deps.Settings, queue: r.gitQueue,
			backupDir: discardedDir(deps.Paths.Data),
		}
	}
	r.GitHub = NewGitHubService(GitHubDeps{
		Auth: deps.GitHub.Auth, Client: deps.GitHub.Client, DB: deps.DB, Bus: deps.Bus, Clock: deps.Clock, Jobs: deps.Jobs,
		Statuses: deps.Git, Discovery: deps.Discovery,
	}, logger)
	r.Terminal = NewTerminalService(deps.Terminal, deps.Projects, logger)
	if deps.Terminal != nil && deps.DB != nil {
		store := terminal.NewStore(deps.DB, deps.Clock)
		r.Terminal.deps = &terminalDeps{store: store, settings: deps.Settings, bus: deps.Bus, quit: deps.Quit}
		deps.Terminal.SetLimits(func() (int, int) {
			return int(settings.Get[int64](deps.Settings, settings.KeyTerminalMaxSessions)),
				int(settings.Get[int64](deps.Settings, settings.KeyTerminalScrollback)) << 20
		})
		deps.Terminal.SetDefaultShell(func() string { return settings.Get[string](deps.Settings, settings.KeyTerminalDefaultShell) })
		deps.Terminal.OnExit(func(s *terminal.Session, code int) {
			if !s.RunsCommand {
				return // a command typed in a shell has no exit code of its own
			}
			if err := store.RecordExit(context.Background(), s.ID.String(), code); err != nil {
				logger.Debug("exit code not recorded", slog.Any("error", err))
			}
		})
	}
	r.Backup = NewBackupService(deps.Backups, deps.Paths.Data, deps.Relaunch, logger)
	// Favourite repositories are watched: follow the changes at once.
	r.Projects.onFavoriteChanged = func() {
		if bg := r.bg.Load(); bg != nil {
			go bg.syncWatch(context.Background())
		}
	}
	deps.Logging.SetLevel(settings.Get[string](deps.Settings, settings.KeyLogLevel))
	gitPath := func() string { return settings.Get[string](deps.Settings, settings.KeyGitPath) }
	if deps.Git != nil {
		deps.Git.Git().SetProgram(gitPath())
	}
	deps.Settings.OnChange(func(keys []string) {
		if slices.Contains(keys, settings.KeyLogLevel) {
			deps.Logging.SetLevel(settings.Get[string](deps.Settings, settings.KeyLogLevel))
		}
		if deps.Git != nil && slices.Contains(keys, settings.KeyGitPath) {
			deps.Git.Git().SetProgram(gitPath())
		}
	})
	return r
}

// Services returns the bound services, in BoundServiceTypes order.
func (r *Runtime) Services() []any {
	return []any{r.App, r.Settings, r.Jobs, r.Discovery, r.Projects, r.Git, r.Terminal, r.Backup, r.GitHub}
}

// Start forwards events to the frontend. It is called once Wails runs.
func (r *Runtime) Start(emitter Emitter) {
	r.bridge = StartBridge(r.deps.Bus, emitter, r.deps.Logging.Logger)
}

// Ready is called once the window is shown. Deferred work (scans, fetches)
// is started from here so that it never delays the first display.
func (r *Runtime) Ready(ctx context.Context) {
	// Scans interrupted by the previous session (application closed or
	// killed) are recorded as cancelled.
	if err := r.deps.Discovery.CloseInterrupted(ctx); err != nil {
		r.logger.Warn("cannot close interrupted scans", slog.Any("error", err))
	}
	// The Git status of the repositories is read after each scan, which
	// also brings the new repositories; without a startup scan, at once.
	r.watchScans() //nolint:contextcheck // background job
	scanning := false
	if r.deps.ScanOnStartup {
		if _, err := r.Discovery.Start(ctx); err != nil {
			r.logger.Warn("cannot start the startup scan", slog.Any("error", err))
		} else {
			scanning = true
		}
	}
	if !scanning && r.gitQueue != nil {
		// Spread over time by the queue, after the favourites.
		if err := r.gitQueue.RequestAll(ctx); err != nil {
			r.logger.Info("Git statuses not queued", slog.Any("error", err))
		}
	}
	// Periodic work outlives this call: it gets its own context.
	bg := newBackground(r)
	bg.start(context.Background(), scanning) //nolint:contextcheck // runs until shutdown
	r.bg.Store(bg)
	publishReady(ctx, r.deps.Bus)
	r.logger.Info("application ready", slog.String("version", core.Version))
}

// shutdownTimeout bounds the wait for background jobs on exit.
const shutdownTimeout = 5 * time.Second

// Shutdown stops the background work. The caller then closes the database
// and the log file. It runs once: later calls do nothing.
func (r *Runtime) Shutdown() {
	r.shutdown.Do(r.stop)
}

// watchScans refreshes the Git statuses whenever a scan ends.
func (r *Runtime) watchScans() {
	if r.deps.Git == nil || r.stopWatch != nil {
		return
	}
	events, unsubscribe := r.deps.Bus.Subscribe(core.Names(discovery.EventCompleted, discovery.EventFailed), 4)
	r.stopWatch = unsubscribe
	r.watching.Go(func() {
		for range events {
			r.refreshGitStatuses()
		}
	})
}

func (r *Runtime) refreshGitStatuses() {
	if r.deps.Git == nil {
		return
	}
	if _, err := r.Git.startRefresh(); err != nil {
		r.logger.Info("Git statuses not refreshed", slog.Any("error", err))
	}
}

func (r *Runtime) stop() {
	ctx, cancel := context.WithTimeout(context.Background(), shutdownTimeout)
	defer cancel()
	if bg := r.bg.Load(); bg != nil {
		bg.stop()
	}
	if r.stopWatch != nil {
		r.stopWatch()
		r.watching.Wait()
	}
	// Terminals end first: no shell or program started from one survives.
	if r.deps.Terminal != nil {
		r.deps.Terminal.CloseAll()
	}
	if err := r.deps.Jobs.Shutdown(ctx); err != nil {
		r.logger.Warn("background jobs did not stop in time", slog.Any("error", err))
	}
	if r.bridge != nil {
		r.bridge.Stop()
	}
	r.deps.Bus.Close()
	r.logger.Info("application stopped")
}

// GitHubParts are the GitHub client and authentication (nil in tests that
// do not use GitHub).
type GitHubParts struct {
	Auth   *github.Auth
	Client *github.Client
}

// discardedDir is where the files whose changes are discarded are copied.
func discardedDir(data string) string {
	if data == "" {
		return ""
	}
	return filepath.Join(data, "discarded")
}

// AllowClose tells whether the window may close now: not while programs
// run in terminals, until the user confirmed it (the interface is asked).
func (r *Runtime) AllowClose(ctx context.Context) bool {
	return r.Terminal.allowClose(ctx)
}
