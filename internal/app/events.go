package app

import (
	"context"
	"log/slog"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/discovery"
	"github.com/AbdelRMB/NEXORA/internal/git"
	"github.com/AbdelRMB/NEXORA/internal/github"
)

// EventResync tells the frontend that events were lost and that it must
// reload its data. Payload: Resync.
const EventResync core.EventName = "app.resync"

// Resync is the payload of EventResync.
type Resync struct{}

// uiEvent is an event forwarded to the frontend. Frequent events are
// throttled per key: the first one is sent at once, then at most one every
// interval, always ending with the latest value.
type uiEvent struct {
	interval time.Duration
	key      func(payload any) string
}

// uiEvents is the whitelist of events sent to the frontend.
var uiEvents = map[core.EventName]uiEvent{
	core.EventAppReady:        {},
	EventDatabaseDamaged:      {},
	EventProjectOpened:        {},
	core.EventSettingsChanged: {},
	core.EventJobFinished:     {},
	core.EventJobProgress: {
		interval: 250 * time.Millisecond,
		key: func(p any) string {
			if jp, ok := p.(core.JobProgress); ok {
				return jp.ID.String()
			}
			return ""
		},
	},
	discovery.EventStarted:            {},
	discovery.EventRootCompleted:      {},
	discovery.EventProjectsDiscovered: {},
	discovery.EventProjectsMissing:    {},
	discovery.EventProjectsVerified:   {},
	discovery.EventLanguagesDetected:  {},
	discovery.EventCompleted:          {},
	discovery.EventFailed:             {},
	git.EventStatusChanged:            {},
	discovery.EventRemotesChanged:     {},
	EventGitCommitCreated:             {},
	EventGitOperationCompleted:        {},
	EventGitHubRepositoriesChanged:    {},
	EventTerminalCloseRequested:       {},
	github.EventAccountChanged:        {},
	github.EventConnectionChanged:     {},
	github.EventRateLimited:           {},
	discovery.EventProgress: {
		interval: 250 * time.Millisecond,
		key: func(p any) string {
			if dp, ok := p.(discovery.Progress); ok {
				return dp.RunID
			}
			return ""
		},
	},
}

// UIEventNames returns the names of the events sent to the frontend. The
// composition root registers each of them with its payload type so that
// Wails generates typed bindings and validates every emission.
func UIEventNames() []core.EventName {
	names := []core.EventName{EventResync}
	for name := range uiEvents {
		names = append(names, name)
	}
	return names
}

// Emitter sends an event to the frontend (application.EventManager).
type Emitter interface {
	Emit(name string, data ...any) bool
}

// Bridge forwards whitelisted bus events to the frontend.
type Bridge struct {
	emitter Emitter
	logger  *slog.Logger
	mu      sync.Mutex
	pending map[string]*throttled
	wg      sync.WaitGroup
	stop    func()
}

type throttled struct {
	name    core.EventName
	payload any
	dirty   bool
	timer   *time.Timer
}

// StartBridge subscribes to bus and forwards events until Stop is called.
func StartBridge(bus *core.Bus, emitter Emitter, logger *slog.Logger) *Bridge {
	b := &Bridge{emitter: emitter, logger: core.ModuleLogger(logger, "events"), pending: map[string]*throttled{}}
	ch, unsubscribe := bus.Subscribe(func(n core.EventName) bool {
		_, ok := uiEvents[n]
		return ok || n == core.EventBusLagged
	}, 1024)
	b.stop = unsubscribe
	b.wg.Go(func() {
		for evt := range ch {
			b.forward(evt)
		}
	})
	return b
}

func (b *Bridge) forward(evt core.Event) {
	if evt.Name == core.EventBusLagged {
		b.logger.Warn("event bridge lagged, asking the frontend to resync")
		b.emitter.Emit(string(EventResync), Resync{})
		return
	}
	spec := uiEvents[evt.Name]
	if spec.interval == 0 {
		b.emitter.Emit(string(evt.Name), evt.Payload)
		return
	}
	key := string(evt.Name) + "\x00" + spec.key(evt.Payload)
	b.mu.Lock()
	defer b.mu.Unlock()
	if t, ok := b.pending[key]; ok {
		t.payload, t.dirty = evt.Payload, true
		return
	}
	b.emitter.Emit(string(evt.Name), evt.Payload)
	t := &throttled{name: evt.Name}
	t.timer = time.AfterFunc(spec.interval, func() { b.flush(key, spec.interval) })
	b.pending[key] = t
}

func (b *Bridge) flush(key string, interval time.Duration) {
	b.mu.Lock()
	defer b.mu.Unlock()
	t, ok := b.pending[key]
	if !ok {
		return
	}
	if !t.dirty {
		delete(b.pending, key)
		return
	}
	t.dirty = false
	b.emitter.Emit(string(t.name), t.payload)
	t.timer.Reset(interval)
}

// Stop ends the subscription and drops pending throttled events.
func (b *Bridge) Stop() {
	b.stop()
	b.wg.Wait()
	b.mu.Lock()
	defer b.mu.Unlock()
	for key, t := range b.pending {
		t.timer.Stop()
		delete(b.pending, key)
	}
}

// publishReady is called once the window is shown.
func publishReady(ctx context.Context, bus *core.Bus) {
	bus.Publish(ctx, core.EventAppReady, core.AppReady{Version: core.Version})
}
