package jobs

import (
	"context"
	"errors"
	"sync/atomic"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func newManager(t *testing.T, concurrency int) (*Manager, <-chan core.Event) {
	t.Helper()
	bus := core.NewBus(nil)
	events, unsubscribe := bus.Subscribe(core.Names(core.EventJobFinished), 64)
	m := NewManager(bus, nil, core.SystemClock{}, concurrency)
	t.Cleanup(func() {
		_ = m.Shutdown(context.Background())
		unsubscribe()
		bus.Close()
	})
	return m, events
}

func waitFinished(t *testing.T, events <-chan core.Event) core.JobFinished {
	t.Helper()
	select {
	case evt := <-events:
		return evt.Payload.(core.JobFinished)
	case <-time.After(5 * time.Second):
		t.Fatal("job did not finish")
	}
	return core.JobFinished{}
}

func TestJobLifecycle(t *testing.T) {
	m, events := newManager(t, 2)
	id, err := m.Submit(Spec{Kind: "test", Run: func(ctx context.Context, j *Job) error {
		j.Progress(1, 2, "phase", "")
		return nil
	}})
	if err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.ID != id || got.State != core.JobSucceeded {
		t.Fatalf("got %+v", got)
	}
	if len(m.List()) != 0 {
		t.Fatal("finished job still listed")
	}

	if _, err := m.Submit(Spec{Kind: "test", Run: func(context.Context, *Job) error { return core.E(core.CodeTimeout, nil) }}); err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.State != core.JobFailed || got.Code != core.CodeTimeout {
		t.Fatalf("got %+v", got)
	}

	if _, err := m.Submit(Spec{Kind: "test", Run: func(context.Context, *Job) error { panic("boom") }}); err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.State != core.JobFailed || got.Code != core.CodeInternal {
		t.Fatalf("panic not contained: %+v", got)
	}
}

func blocking(started chan<- struct{}) func(ctx context.Context, j *Job) error {
	return func(ctx context.Context, j *Job) error {
		if started != nil {
			started <- struct{}{}
		}
		<-ctx.Done()
		return ctx.Err()
	}
}

func TestDeduplicationAndCancel(t *testing.T) {
	m, events := newManager(t, 1)
	started := make(chan struct{}, 1)
	id, _ := m.Submit(Spec{Kind: "scan", Target: "all", Run: blocking(started)})
	<-started
	if _, err := m.Submit(Spec{Kind: "scan", Target: "all", Run: blocking(nil)}); core.CodeOf(err) != core.CodeJobAlreadyRunning {
		t.Fatalf("duplicate accepted: %v", err)
	}
	queued, err := m.Submit(Spec{Kind: "scan", Target: "other", Run: blocking(nil)})
	if err != nil {
		t.Fatal(err)
	}
	if err := m.Cancel(queued); err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.ID != queued || got.State != core.JobCancelled {
		t.Fatalf("got %+v", got)
	}
	if err := m.Cancel(id); err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.ID != id || got.State != core.JobCancelled {
		t.Fatalf("got %+v", got)
	}
	if err := m.Cancel(id); core.CodeOf(err) != core.CodeNotFound {
		t.Fatalf("got %v", err)
	}
}

func TestPriorityOrder(t *testing.T) {
	m, events := newManager(t, 1)
	started := make(chan struct{}, 1)
	first, _ := m.Submit(Spec{Kind: "block", Run: blocking(started)})
	<-started
	var order []string
	record := func(name string) func(context.Context, *Job) error {
		return func(context.Context, *Job) error { order = append(order, name); return nil }
	}
	_, _ = m.Submit(Spec{Kind: "low", Priority: PriorityLow, Run: record("low")})
	_, _ = m.Submit(Spec{Kind: "high", Priority: PriorityHigh, Run: record("high")})
	_, _ = m.Submit(Spec{Kind: "normal", Priority: PriorityNormal, Run: record("normal")})
	_ = m.Cancel(first)
	for range 4 {
		waitFinished(t, events)
	}
	if len(order) != 3 || order[0] != "high" || order[1] != "normal" || order[2] != "low" {
		t.Fatalf("order %v", order)
	}
}

func TestPauseAndResume(t *testing.T) {
	m, events := newManager(t, 1)
	var steps atomic.Int32
	paused := make(chan struct{})
	release := make(chan struct{})
	id, _ := m.Submit(Spec{Kind: "steps", Run: func(ctx context.Context, j *Job) error {
		for i := range 3 {
			if i == 1 {
				close(paused)
				<-release
			}
			if err := j.Checkpoint(ctx); err != nil {
				return err
			}
			steps.Add(1)
		}
		return nil
	}})
	<-paused
	if err := m.Pause(id); err != nil {
		t.Fatal(err)
	}
	close(release)
	time.Sleep(100 * time.Millisecond)
	if steps.Load() != 1 {
		t.Fatalf("job advanced while paused: %d", steps.Load())
	}
	if m.List()[0].State != core.JobPaused {
		t.Fatal("state not paused")
	}
	if err := m.Resume(id); err != nil {
		t.Fatal(err)
	}
	if got := waitFinished(t, events); got.State != core.JobSucceeded || steps.Load() != 3 {
		t.Fatalf("got %+v after %d steps", got, steps.Load())
	}
}

func TestShutdownCancelsAndWaits(t *testing.T) {
	m, _ := newManager(t, 2)
	started := make(chan struct{}, 2)
	var stopped atomic.Bool
	_, _ = m.Submit(Spec{Kind: "a", Run: func(ctx context.Context, j *Job) error {
		started <- struct{}{}
		<-ctx.Done()
		stopped.Store(true)
		return ctx.Err()
	}})
	<-started
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	if err := m.Shutdown(ctx); err != nil || !stopped.Load() {
		t.Fatalf("shutdown %v stopped=%v", err, stopped.Load())
	}
	if _, err := m.Submit(Spec{Kind: "late", Run: blocking(nil)}); core.CodeOf(err) != core.CodeCancelled {
		t.Fatalf("submit after shutdown: %v", err)
	}

	stuck := NewManager(core.NewBus(nil), nil, core.SystemClock{}, 1)
	never := make(chan struct{})
	_, _ = stuck.Submit(Spec{Kind: "stuck", Run: func(context.Context, *Job) error { <-never; return nil }})
	short, cancelShort := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancelShort()
	if err := stuck.Shutdown(short); !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("bounded wait: %v", err)
	}
	close(never)
}
