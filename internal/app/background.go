package app

import (
	"context"
	"log/slog"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/settings"
)

const (
	// rescanIdle is the inactivity needed by a scheduled scan.
	rescanIdle = 5 * time.Minute
	// busyIdle and busyLoad define a busy computer: the user typed or moved
	// the mouse recently and the processors are loaded.
	busyIdle = 30 * time.Second
	busyLoad = 0.7
	// regulateInterval is how often the running scan is regulated.
	regulateInterval = 30 * time.Second
	// watchSyncInterval refreshes the list of watched repositories.
	watchSyncInterval = time.Minute
	// verifyDelay defers the first verification after startup.
	verifyDelay = 30 * time.Second
	// busyPause slows a scan down on a busy computer: each folder waits
	// this long.
	busyPause = 2 * time.Millisecond
	// backupCheck is how often the daily backup is checked; integrityDelay
	// defers the integrity check after startup.
	backupCheck    = time.Hour
	integrityDelay = 2 * time.Minute
	// languageInterval and languageBatch pace the detection of languages.
	languageInterval = 5 * time.Minute
	languageBatch    = 100
	// autoFetchLimit bounds the repositories fetched automatically.
	autoFetchLimit = 50
)

// rescanReady tells whether a scheduled scan may start now.
func rescanReady(a platform.Activity, needIdle, needPower, scanning bool) bool {
	if scanning {
		return false
	}
	if needIdle && a.Idle < rescanIdle {
		return false
	}
	return !needPower || !a.OnBattery()
}

// regulation is what a running scan should do.
type regulation struct {
	pause bool // on battery: stop until mains power is back
	slow  bool // busy computer: slow down
}

func regulate(a platform.Activity, load float64, pauseOnBattery, throttle bool) regulation {
	return regulation{
		pause: pauseOnBattery && a.OnBattery(),
		slow:  throttle && a.Idle < busyIdle && load >= busyLoad,
	}
}

// background runs the periodic work of the application: quick
// verification of the known projects, watch of the favourite and recently
// opened repositories, scheduled full scan, and regulation of a running
// scan (battery, busy computer).
type background struct {
	r         *Runtime
	logger    *slog.Logger
	scheduler *jobs.Scheduler
	watcher   *discovery.Watcher
	activity  func() platform.Activity
	cpu       platform.CPUSampler
	cpuMu     sync.Mutex

	// autoPaused is the ID of the scan job paused because of the battery.
	autoPaused atomic.Value // core.ID
	stopEvents func()
	// stopRemotes ends the reclassification of repositories.
	stopRemotes func()
	events      sync.WaitGroup
	// stopQueue ends the Git status queue.
	stopQueue func()
	queue     sync.WaitGroup
	lastFetch atomic.Value // time.Time
}

func newBackground(r *Runtime) *background {
	b := &background{
		r: r, logger: r.logger, activity: platform.CurrentActivity,
		scheduler: jobs.NewScheduler(r.deps.Clock, r.deps.Logging.Logger, 0),
	}
	b.autoPaused.Store(core.ID(""))
	return b
}

func (b *background) setting(key string) int64 { return settings.Get[int64](b.r.deps.Settings, key) }
func (b *background) flag(key string) bool     { return settings.Get[bool](b.r.deps.Settings, key) }

// start registers the tasks and starts the scheduler and the watcher.
func (b *background) start(ctx context.Context, scannedAtStartup bool) {
	d := b.r.deps
	if w, err := discovery.NewWatcher(d.Bus, d.Logging.Logger, discovery.WatchDebounce); err == nil { //nolint:contextcheck // the watcher runs until shutdown
		b.watcher = w
	} else {
		b.logger.Warn("cannot watch the repositories", slog.Any("error", err))
	}
	b.followRepositoryChanges() //nolint:contextcheck // follows events until shutdown
	if q := b.r.gitQueue; q != nil {
		qctx, cancel := context.WithCancel(context.WithoutCancel(ctx))
		b.stopQueue = cancel
		b.queue.Go(func() { q.Run(qctx) })
	}

	b.scheduler.Add(jobs.Task{
		Name: "discovery.verify",
		Interval: func() time.Duration {
			return time.Duration(b.setting(settings.KeyDiscoveryVerifyInterval)) * time.Minute
		},
		FirstDelay: verifyDelay,
		// A scan already checks everything.
		Ready: func() bool { return !b.r.Discovery.Status().Running },
		Run: func(ctx context.Context) error {
			_, err := d.Discovery.Verify(ctx)
			return err
		},
	})
	if d.Backups != nil {
		b.scheduler.Add(jobs.Task{
			Name:       "db.backup",
			Interval:   func() time.Duration { return backupCheck },
			FirstDelay: 5 * time.Minute,
			Ready:      func() bool { return b.flag(settings.KeyBackupDaily) },
			Run: func(ctx context.Context) error {
				made, err := d.Backups.DailyIfDue(ctx, int(b.setting(settings.KeyBackupKeep)))
				if made {
					b.logger.Info("daily backup made")
				}
				return err
			},
		})
		integrityFirst := integrityDelay
		if d.Restored != "" {
			integrityFirst = 0
		}
		b.scheduler.Add(jobs.Task{
			Name:       "db.integrity",
			Interval:   func() time.Duration { return 24 * time.Hour },
			FirstDelay: integrityFirst,
			Run: func(ctx context.Context) error {
				err := db.IntegrityCheck(ctx, d.DB)
				if err != nil {
					b.logger.Error("database damaged", slog.Any("error", err))
					d.Bus.Publish(ctx, EventDatabaseDamaged, DatabaseDamaged{Code: core.CodeOf(err)})
				}
				return err
			},
		})
	}
	if d.Git != nil {
		b.scheduler.Add(jobs.Task{
			Name: "git.autoFetch",
			// Checked every minute: the setting may change at any time.
			Interval:   func() time.Duration { return time.Minute },
			FirstDelay: 2 * time.Minute,
			Ready:      b.autoFetchDue,
			Run:        b.autoFetch,
		})
	}
	if gh := d.GitHub; gh.Auth != nil && gh.Client != nil {
		b.addGitHubTasks() //nolint:contextcheck // the tasks run until shutdown
	}
	if d.Projects != nil {
		b.scheduler.Add(jobs.Task{
			Name:       "projects.activity",
			Interval:   func() time.Duration { return 24 * time.Hour },
			FirstDelay: 10 * time.Minute,
			Run: func(ctx context.Context) error {
				_, err := d.Projects.PurgeActivity(ctx)
				return err
			},
		})
	}
	b.scheduler.Add(jobs.Task{
		Name:       "discovery.languages",
		Interval:   func() time.Duration { return languageInterval },
		FirstDelay: time.Minute,
		Ready:      func() bool { return !b.r.Discovery.Status().Running },
		Run: func(ctx context.Context) error {
			_, err := d.Discovery.DetectLanguages(ctx, languageBatch)
			return err
		},
	})
	b.scheduler.Add(jobs.Task{
		Name:     "discovery.watch",
		Interval: func() time.Duration { return watchSyncInterval },
		Run: func(ctx context.Context) error {
			b.syncWatch(ctx)
			return nil
		},
	})
	rescanFirst := time.Duration(0)
	if scannedAtStartup {
		rescanFirst = time.Duration(b.setting(settings.KeyDiscoveryRescanInterval)) * time.Hour
	}
	b.scheduler.Add(jobs.Task{
		Name:       "discovery.rescan",
		Interval:   func() time.Duration { return time.Duration(b.setting(settings.KeyDiscoveryRescanInterval)) * time.Hour },
		FirstDelay: rescanFirst,
		Ready: func() bool {
			return rescanReady(b.activity(), b.flag(settings.KeyDiscoveryRescanIdle),
				b.flag(settings.KeyDiscoveryRescanOnAC), b.r.Discovery.Status().Running)
		},
		Run: func(ctx context.Context) error {
			_, err := b.r.Discovery.Start(ctx)
			return err
		},
	})
	b.scheduler.Add(jobs.Task{
		Name:     "discovery.regulate",
		Interval: func() time.Duration { return regulateInterval },
		Run: func(context.Context) error {
			b.regulate()
			return nil
		},
	})
	b.scheduler.Start(ctx)
}

// syncWatch watches the favourite and recently opened repositories.
func (b *background) syncWatch(ctx context.Context) {
	if b.watcher == nil {
		return
	}
	targets, err := b.r.deps.Discovery.WatchTargets(ctx, int(b.setting(settings.KeyDiscoveryWatchLimit)))
	if err != nil {
		b.logger.Info("cannot list the repositories to watch", slog.Any("error", err))
		return
	}
	b.watcher.Sync(targets)
}

// followRepositoryChanges reads the Git status of a watched repository
// that changed, and detects its project again when a marker changed.
func (b *background) followRepositoryChanges() {
	d := b.r.deps
	events, unsubscribe := d.Bus.Subscribe(core.Names(discovery.EventRepositoryChanged), 64)
	b.stopEvents = unsubscribe
	b.events.Go(func() {
		for e := range events {
			change, ok := e.Payload.(discovery.RepositoryChanged)
			if !ok {
				continue
			}
			ctx := context.Background()
			if change.Markers {
				if err := d.Discovery.VerifyProject(ctx, change.ProjectID); err != nil {
					b.logger.Info("cannot detect the project again", slog.Any("error", err))
				}
			}
			if change.Git && b.r.gitQueue != nil {
				b.r.gitQueue.Request(git.PriorityFavorite, change.ProjectID)
			}
		}
	})
}

// regulate pauses the running scan on battery (and resumes it on mains
// power), and slows it down while the computer is busy.
func (b *background) regulate() {
	b.cpuMu.Lock()
	load := b.cpu.Sample()
	b.cpuMu.Unlock()
	reg := regulate(b.activity(), load, b.flag(settings.KeyDiscoveryPauseOnBattery), b.flag(settings.KeyDiscoveryThrottle))
	b.r.Discovery.setSlow(reg.slow)

	job, running := b.r.Discovery.activeJob()
	paused, _ := b.autoPaused.Load().(core.ID)
	switch {
	case reg.pause && running && job.State == core.JobRunning:
		if err := b.r.deps.Jobs.Pause(job.ID); err == nil {
			b.autoPaused.Store(job.ID)
			b.logger.Info("scan paused on battery")
		}
	case !reg.pause && paused != "":
		b.autoPaused.Store(core.ID(""))
		if running && job.ID == paused && job.State == core.JobPaused {
			if err := b.r.deps.Jobs.Resume(job.ID); err == nil {
				b.logger.Info("scan resumed on mains power")
			}
		}
	}
}

func (b *background) stop() {
	b.scheduler.Stop()
	if b.stopQueue != nil {
		b.stopQueue()
		b.queue.Wait()
	}
	if b.stopRemotes != nil {
		b.stopRemotes()
	}
	if b.stopEvents != nil {
		b.stopEvents()
	}
	b.events.Wait()
	if b.watcher != nil {
		b.watcher.Close()
	}
}

// autoFetchDue tells whether the periodic fetch is on and its interval has
// passed.
func (b *background) autoFetchDue() bool {
	if !b.flag(settings.KeyGitAutoFetch) {
		return false
	}
	interval := time.Duration(max(b.setting(settings.KeyGitAutoFetchInterval), 5)) * time.Minute
	last, _ := b.lastFetch.Load().(time.Time)
	return b.r.deps.Clock.Now().Sub(last) >= interval
}

// autoFetch fetches the favourite and recently opened repositories, one
// after the other, quietly: a failure (offline, credentials) is only
// logged.
func (b *background) autoFetch(ctx context.Context) error {
	b.lastFetch.Store(b.r.deps.Clock.Now())
	targets, err := b.r.deps.Discovery.WatchTargets(ctx, autoFetchLimit)
	if err != nil {
		return err
	}
	ids := make([]string, 0, len(targets))
	for _, t := range targets {
		ids = append(ids, t.ProjectID)
	}
	return b.r.Git.fetchAll(ctx, ids, nil)
}

// githubInterval reads github.syncInterval; 0 when off.
func (b *background) githubInterval() time.Duration {
	v := settings.Get[string](b.r.deps.Settings, settings.KeyGitHubSyncInterval)
	minutes, err := strconv.Atoi(v)
	if err != nil {
		return 0
	}
	return time.Duration(minutes) * time.Minute
}

// addGitHubTasks registers the GitHub work: periodic refresh of the
// repositories (never a git fetch), profile check every 6 hours, probe
// while offline, cache purge, SSH aliases, and the reclassification of a
// repository whose remotes changed.
func (b *background) addGitHubTasks() {
	d := b.r.deps
	gh := b.r.GitHub
	connected := func() bool {
		acc, err := d.GitHub.Auth.Account(context.Background())
		return err == nil && acc != nil && acc.Status == "connected"
	}
	b.scheduler.Add(jobs.Task{
		Name: "github.sync",
		Interval: func() time.Duration {
			if i := b.githubInterval(); i > 0 {
				return i
			}
			return time.Hour // checked again in an hour
		},
		FirstDelay: 3 * time.Minute,
		Ready:      func() bool { return b.githubInterval() > 0 && d.GitHub.Client.Online() && connected() },
		Run: func(ctx context.Context) error {
			if d.Runner != nil {
				if err := github.ResolveAliases(ctx, d.Runner, d.DB, d.Clock); err != nil {
					b.logger.Debug("SSH aliases not resolved", slog.Any("error", err))
				}
			}
			return gh.syncAll(ctx, nil)
		},
	})
	b.scheduler.Add(jobs.Task{
		Name:       "github.account",
		Interval:   func() time.Duration { return 6 * time.Hour },
		FirstDelay: time.Minute,
		Ready:      connected,
		Run: func(ctx context.Context) error {
			_, err := d.GitHub.Auth.RefreshAccount(ctx)
			return err
		},
	})
	b.scheduler.Add(jobs.Task{
		Name:       "github.probe",
		Interval:   func() time.Duration { return time.Minute },
		FirstDelay: time.Minute,
		Ready:      func() bool { return !d.GitHub.Client.Online() && connected() },
		Run:        d.GitHub.Client.Probe,
	})
	b.scheduler.Add(jobs.Task{
		Name:       "github.cache",
		Interval:   func() time.Duration { return 24 * time.Hour },
		FirstDelay: 15 * time.Minute,
		Run: func(ctx context.Context) error {
			_, err := d.GitHub.Client.PurgeCache(ctx)
			return err
		},
	})
	if d.Runner != nil {
		b.scheduler.Add(jobs.Task{
			Name:       "github.aliases",
			Interval:   func() time.Duration { return 24 * time.Hour },
			FirstDelay: 2 * time.Minute,
			Run: func(ctx context.Context) error {
				return github.ResolveAliases(ctx, d.Runner, d.DB, d.Clock)
			},
		})
	}
	events, unsubscribe := d.Bus.Subscribe(core.Names(discovery.EventRemotesChanged), 32)
	b.stopRemotes = unsubscribe
	b.events.Go(func() {
		for e := range events {
			change, ok := e.Payload.(discovery.RemotesChanged)
			if !ok {
				continue
			}
			ctx := context.Background()
			if !connected() {
				d.Bus.Publish(ctx, EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: []string{change.ProjectID}})
				continue
			}
			if item, err := gh.project(ctx, change.ProjectID); err == nil {
				if err := gh.refreshOne(ctx, github.PriorityBackground, item, false); err != nil {
					b.logger.Debug("repository not reclassified", slog.Any("error", err))
				}
			}
			d.Bus.Publish(ctx, EventGitHubRepositoriesChanged, GitHubRepositoriesChanged{ProjectIDs: []string{change.ProjectID}})
		}
	})
}
