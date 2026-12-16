package main

import (
	"github.com/wailsapp/wails/v3/pkg/application"

	"github.com/AbdelRMB/NEXORA/internal/app"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
)

// registeredUIEvents lists the events registered below. It must match
// app.UIEventNames (tested).
var registeredUIEvents = []core.EventName{
	core.EventAppReady, core.EventSettingsChanged, core.EventJobProgress, core.EventJobFinished, app.EventResync,
	app.EventDatabaseDamaged, app.EventProjectOpened,
	discovery.EventStarted, discovery.EventProgress, discovery.EventRootCompleted, discovery.EventProjectsDiscovered,
	discovery.EventProjectsMissing, discovery.EventProjectsVerified, discovery.EventLanguagesDetected,
	discovery.EventCompleted, discovery.EventFailed,
	git.EventStatusChanged, discovery.EventRemotesChanged, app.EventGitCommitCreated, app.EventGitOperationCompleted,
	app.EventGitHubRepositoriesChanged, app.EventTerminalCloseRequested, github.EventAccountChanged, github.EventConnectionChanged, github.EventRateLimited,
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
	application.RegisterEvent[app.DatabaseDamaged](string(app.EventDatabaseDamaged))
	application.RegisterEvent[app.ProjectOpened](string(app.EventProjectOpened))
	application.RegisterEvent[discovery.Started](string(discovery.EventStarted))
	application.RegisterEvent[discovery.Progress](string(discovery.EventProgress))
	application.RegisterEvent[discovery.RootCompleted](string(discovery.EventRootCompleted))
	application.RegisterEvent[discovery.ProjectsDiscovered](string(discovery.EventProjectsDiscovered))
	application.RegisterEvent[discovery.ProjectsMissing](string(discovery.EventProjectsMissing))
	application.RegisterEvent[discovery.Verified](string(discovery.EventProjectsVerified))
	application.RegisterEvent[discovery.LanguagesDetected](string(discovery.EventLanguagesDetected))
	application.RegisterEvent[discovery.Completed](string(discovery.EventCompleted))
	application.RegisterEvent[discovery.Failed](string(discovery.EventFailed))
	application.RegisterEvent[git.StatusChanged](string(git.EventStatusChanged))
	application.RegisterEvent[discovery.RemotesChanged](string(discovery.EventRemotesChanged))
	application.RegisterEvent[app.GitCommitCreated](string(app.EventGitCommitCreated))
	application.RegisterEvent[app.GitOperationCompleted](string(app.EventGitOperationCompleted))
	application.RegisterEvent[app.GitHubRepositoriesChanged](string(app.EventGitHubRepositoriesChanged))
	application.RegisterEvent[app.TerminalCloseRequested](string(app.EventTerminalCloseRequested))
	application.RegisterEvent[github.AccountChanged](string(github.EventAccountChanged))
	application.RegisterEvent[github.ConnectionChanged](string(github.EventConnectionChanged))
	application.RegisterEvent[github.RateLimit](string(github.EventRateLimited))
}
