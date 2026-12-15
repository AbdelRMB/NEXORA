package app

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"sync"
	"testing"
	"time"

	nexora "github.com/AbdelRMB/NEXORA"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
	"github.com/AbdelRMB/NEXORA/internal/i18n"
	"github.com/AbdelRMB/NEXORA/internal/jobs"
	"github.com/AbdelRMB/NEXORA/internal/platform"
	"github.com/AbdelRMB/NEXORA/internal/secrets"
	"github.com/AbdelRMB/NEXORA/internal/settings"
)

func newRuntime(t *testing.T) (*Runtime, Deps) {
	t.Helper()
	ctx := context.Background()
	dir := t.TempDir()
	clock := core.SystemClock{}
	logging := NewLogging(dir, false, clock, func(string) string { return "" })
	t.Cleanup(func() { _ = logging.Close() })
	database, err := db.Open(ctx, filepath.Join(dir, "nexora.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = database.Close() })
	if _, err := db.Migrate(ctx, database, dir, clock); err != nil {
		t.Fatal(err)
	}
	bus := core.NewBus(clock)
	registry := settings.NewRegistry(database, bus, clock)
	if err := registry.Define(settings.CoreDefinitions()...); err != nil {
		t.Fatal(err)
	}
	deps := Deps{
		Paths: platform.Paths{Data: dir, Logs: dir}, Logging: logging, Clock: clock, DB: database, Bus: bus,
		Settings: registry, Secrets: secrets.NewMemoryStore(), Jobs: jobs.NewManager(bus, logging.Logger, clock, 2),
	}
	return NewRuntime(deps), deps
}

func TestBoundServicesMatchTheIPCSurface(t *testing.T) {
	r, _ := newRuntime(t)
	var got []reflect.Type
	for _, svc := range r.Services() {
		got = append(got, reflect.TypeOf(svc))
	}
	if !reflect.DeepEqual(got, BoundServiceTypes()) {
		t.Fatalf("Runtime services %v differ from BoundServiceTypes %v", got, BoundServiceTypes())
	}
}

func TestMarshalErrorHidesUntypedMessages(t *testing.T) {
	if got := string(MarshalError(errors.New("open C:\\Users\\x\\secret"))); got != `{"code":"INTERNAL","params":{},"retryable":false}` {
		t.Fatalf("got %s", got)
	}
	got := string(MarshalError(fmt.Errorf("wrap: %w", core.E(core.CodeNotFound, nil, "id", "7"))))
	if got != `{"code":"NOT_FOUND","params":{"id":"7"},"retryable":false}` {
		t.Fatalf("got %s", got)
	}
}

func TestInvokeRecoversPanics(t *testing.T) {
	var buf bytes.Buffer
	logger := slog.New(slog.NewJSONHandler(&buf, nil))
	_, err := invoke(context.Background(), logger, "X.Y", func(context.Context) (int, error) { panic("boom") })
	if core.CodeOf(err) != core.CodeInternal || !strings.Contains(buf.String(), "bound method panicked") {
		t.Fatalf("got %v, log %s", err, buf.String())
	}
}

func TestLogFrontend(t *testing.T) {
	r, deps := newRuntime(t)
	ctx := context.Background()
	if err := r.App.LogFrontend(ctx, "fatal", "x"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("got %v", err)
	}
	long := "render failed ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123 " + strings.Repeat("é", maxFrontendLog)
	if err := r.App.LogFrontend(ctx, "error", long); err != nil {
		t.Fatal(err)
	}
	_ = deps.Logging.Close()
	data, err := os.ReadFile(filepath.Join(deps.Paths.Logs, "nexora.log"))
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(data), "ghp_ABCDEFGHIJ") || !strings.Contains(string(data), `"module":"frontend"`) {
		t.Fatalf("log %s", data)
	}
	if len(data) > 2*maxFrontendLog+1024 {
		t.Fatal("message not truncated")
	}
}

func TestSettingsServiceAndLogLevel(t *testing.T) {
	r, deps := newRuntime(t)
	ctx := context.Background()
	if err := r.Settings.Set(ctx, map[string]any{settings.KeyLogLevel: "debug"}); err != nil {
		t.Fatal(err)
	}
	if deps.Logging.Level() != slog.LevelDebug {
		t.Fatal("log level not applied")
	}
	if err := r.Settings.Set(ctx, map[string]any{"nope.key": 1}); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("got %v", err)
	}
	if r.Settings.GetAll()[settings.KeyLogLevel] != "debug" || len(r.Settings.Schema()) == 0 {
		t.Fatal("GetAll / Schema")
	}
	if err := r.Jobs.Cancel(ctx, "not-an-id"); core.CodeOf(err) != core.CodeInvalidArgument {
		t.Fatalf("got %v", err)
	}

	pinned := NewLogging(t.TempDir(), false, core.SystemClock{}, func(string) string { return "error" })
	defer pinned.Close() //nolint:errcheck // test
	pinned.SetLevel("debug")
	if pinned.Level() != slog.LevelError {
		t.Fatal("the environment must pin the level")
	}
}

func TestQuietLoggerAndIdempotentShutdown(t *testing.T) {
	r, deps := newRuntime(t)
	quiet := deps.Logging.QuietLogger("lib")
	if quiet.Enabled(context.Background(), slog.LevelInfo) || !quiet.Enabled(context.Background(), slog.LevelWarn) {
		t.Fatal("quiet logger must keep only warnings")
	}
	deps.Logging.SetLevel("debug")
	if !quiet.Enabled(context.Background(), slog.LevelDebug) {
		t.Fatal("debug level must show everything")
	}
	r.Shutdown()
	r.Shutdown() // second call is a no-op
}

type recordingEmitter struct {
	mu     sync.Mutex
	events []string
	last   map[string]any
}

func (e *recordingEmitter) Emit(name string, data ...any) bool {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.events = append(e.events, name)
	if e.last == nil {
		e.last = map[string]any{}
	}
	if len(data) > 0 {
		e.last[name] = data[0]
	}
	return false
}

func (e *recordingEmitter) snapshot() ([]string, map[string]any) {
	e.mu.Lock()
	defer e.mu.Unlock()
	last := map[string]any{}
	for k, v := range e.last {
		last[k] = v
	}
	return append([]string(nil), e.events...), last
}

func TestBridgeWhitelistAndThrottle(t *testing.T) {
	bus := core.NewBus(nil)
	defer bus.Close()
	emitter := &recordingEmitter{}
	bridge := StartBridge(bus, emitter, nil)
	defer bridge.Stop()

	// A Go subscriber receives every event, the frontend only the whitelist.
	goSub, unsubscribe := bus.Subscribe(nil, 256)
	defer unsubscribe()
	ctx := context.Background()
	bus.Publish(ctx, core.EventSettingsChanged, core.SettingsChanged{Keys: []string{"a"}})
	bus.Publish(ctx, "internal.only", nil)
	id := core.NewID()
	for i := range 100 {
		bus.Publish(ctx, core.EventJobProgress, core.JobProgress{ID: id, Done: int64(i)})
	}

	if evt := <-goSub; evt.Name != core.EventSettingsChanged {
		t.Fatalf("go subscriber got %v", evt.Name)
	}
	deadline := time.Now().Add(3 * time.Second)
	for {
		events, last := emitter.snapshot()
		if p, ok := last[string(core.EventJobProgress)].(core.JobProgress); ok && p.Done == 99 {
			progress := 0
			for _, name := range events {
				if name == "internal.only" {
					t.Fatal("non-whitelisted event forwarded")
				}
				if name == string(core.EventJobProgress) {
					progress++
				}
			}
			if progress > 3 {
				t.Fatalf("progress not throttled: %d emissions", progress)
			}
			if events[0] != string(core.EventSettingsChanged) {
				t.Fatalf("events %v", events)
			}
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("latest progress never emitted: %v", events)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func TestBridgeAsksForResyncWhenLagging(t *testing.T) {
	emitter := &recordingEmitter{}
	b := &Bridge{emitter: emitter, logger: core.DiscardLogger(), pending: map[string]*throttled{}}
	b.forward(core.Event{Name: core.EventBusLagged})
	if events, _ := emitter.snapshot(); len(events) != 1 || events[0] != string(EventResync) {
		t.Fatalf("got %v", events)
	}
}

// Every error code must have a user message in every language.
func TestEveryErrorCodeIsTranslated(t *testing.T) {
	catalog, err := i18n.Load(nexora.Locales, "frontend/src/locales")
	if err != nil {
		t.Fatal(err)
	}
	for _, lang := range catalog.Languages() {
		for _, code := range core.Codes {
			key := "common:errors." + string(code)
			if msg := catalog.T(lang, key, nil); msg == key {
				t.Errorf("%s: missing translation for %s", lang, code)
			}
		}
	}
	data, _ := json.Marshal(core.Codes)
	if len(core.Codes) < 20 || !strings.Contains(string(data), "DB_NEWER_THAN_APP") {
		t.Fatal("code list incomplete")
	}
}
