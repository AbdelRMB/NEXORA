package jobs

import (
	"context"
	"sync/atomic"
	"testing"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

func waitFor(t *testing.T, what string, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for !cond() {
		if time.Now().After(deadline) {
			t.Fatalf("timeout waiting for %s", what)
		}
		time.Sleep(5 * time.Millisecond)
	}
}

func TestSchedulerRunsDueReadyTasks(t *testing.T) {
	clock := core.NewFakeClock(time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC))
	s := NewScheduler(clock, nil, time.Hour) // the test drives Check
	var runs, gated atomic.Int32
	var ready atomic.Bool
	interval := atomic.Int64{}
	interval.Store(int64(15 * time.Minute))
	s.Add(Task{
		Name: "check", Interval: func() time.Duration { return time.Duration(interval.Load()) },
		FirstDelay: time.Minute,
		Run:        func(context.Context) error { runs.Add(1); return nil },
	})
	s.Add(Task{
		Name: "gated", Interval: func() time.Duration { return time.Hour },
		Ready: ready.Load,
		Run:   func(context.Context) error { gated.Add(1); return nil },
	})
	s.Start(context.Background())
	defer s.Stop()

	// Before the first delay: the gated task is due but not ready.
	ctx := context.Background()
	s.Check(ctx)
	if runs.Load() != 0 || gated.Load() != 0 {
		t.Fatalf("runs %d, gated %d", runs.Load(), gated.Load())
	}
	clock.Advance(time.Minute)
	s.Check(ctx)
	waitFor(t, "first run", func() bool { return runs.Load() == 1 })
	ready.Store(true)
	s.Check(ctx)
	waitFor(t, "gated run", func() bool { return gated.Load() == 1 })

	// Not due again before its interval.
	clock.Advance(14 * time.Minute)
	s.Check(ctx)
	clock.Advance(time.Minute)
	s.Check(ctx)
	waitFor(t, "second run", func() bool { return runs.Load() == 2 })

	// An interval of 0 turns the task off.
	interval.Store(0)
	clock.Advance(time.Hour)
	s.Check(ctx)
	time.Sleep(20 * time.Millisecond)
	if runs.Load() != 2 {
		t.Errorf("disabled task ran: %d", runs.Load())
	}
}

func TestSchedulerNeverOverlapsAndStops(t *testing.T) {
	clock := core.NewFakeClock(time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC))
	s := NewScheduler(clock, nil, time.Hour)
	var running, maxRunning atomic.Int32
	release := make(chan struct{})
	s.Add(Task{
		Name: "slow", Interval: func() time.Duration { return time.Minute },
		Run: func(ctx context.Context) error {
			n := running.Add(1)
			if n > maxRunning.Load() {
				maxRunning.Store(n)
			}
			defer running.Add(-1)
			select {
			case <-release:
			case <-ctx.Done():
			}
			return ctx.Err()
		},
	})
	s.Start(context.Background())
	waitFor(t, "start", func() bool { return running.Load() == 1 })
	for range 3 {
		clock.Advance(time.Minute)
		s.Check(context.Background())
	}
	if maxRunning.Load() != 1 {
		t.Errorf("task ran %d times at once", maxRunning.Load())
	}
	done := make(chan struct{})
	go func() { s.Stop(); close(done) }()
	select {
	case <-done:
	case <-time.After(5 * time.Second):
		t.Fatal("Stop did not cancel the running task")
	}
	close(release)
}

func TestSchedulerRecoversFromPanics(t *testing.T) {
	clock := core.NewFakeClock(time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC))
	s := NewScheduler(clock, nil, time.Hour)
	var runs atomic.Int32
	s.Add(Task{Name: "panics", Interval: func() time.Duration { return time.Minute }, Run: func(context.Context) error {
		runs.Add(1)
		panic("boom")
	}})
	s.Start(context.Background())
	defer s.Stop()
	waitFor(t, "first run", func() bool { return runs.Load() == 1 })
	time.Sleep(20 * time.Millisecond)
	clock.Advance(time.Minute)
	s.Check(context.Background())
	waitFor(t, "run after a panic", func() bool { return runs.Load() == 2 })
}
