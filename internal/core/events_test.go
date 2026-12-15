package core

import (
	"context"
	"slices"
	"sync"
	"testing"
	"time"
)

func TestBusDeliversFilteredEvents(t *testing.T) {
	bus := NewBus(nil)
	defer bus.Close()
	ch, unsubscribe := bus.Subscribe(Names(EventSettingsChanged), 4)
	defer unsubscribe()

	ctx := WithCorrelation(context.Background(), "req-1")
	bus.Publish(ctx, EventJobProgress, nil)
	bus.Publish(ctx, EventSettingsChanged, SettingsChanged{Keys: []string{"a"}})

	evt := <-ch
	if evt.Name != EventSettingsChanged || evt.Correlation != "req-1" {
		t.Fatalf("unexpected event %+v", evt)
	}
	select {
	case extra := <-ch:
		t.Fatalf("filtered event delivered: %+v", extra)
	default:
	}
}

func TestSlowSubscriberNeverBlocksPublisher(t *testing.T) {
	bus := NewBus(nil)
	defer bus.Close()
	ch, unsubscribe := bus.Subscribe(nil, 4)
	defer unsubscribe()

	done := make(chan struct{})
	go func() {
		for i := range 1000 {
			bus.Publish(context.Background(), EventJobProgress, i)
		}
		close(done)
	}()
	select {
	case <-done:
	case <-time.After(5 * time.Second):
		t.Fatal("publisher blocked by a slow subscriber")
	}

	var names []EventName
	var last any
	for range len(ch) {
		evt := <-ch
		names = append(names, evt.Name)
		last = evt.Payload
	}
	if !slices.Contains(names, EventBusLagged) {
		t.Fatalf("a BusLagged event must be queued, got %v", names)
	}
	if last != 999 {
		t.Fatalf("newest event must be kept, got %v", last)
	}

	// Once caught up, a new overflow emits a new BusLagged.
	for range 10 {
		bus.Publish(context.Background(), EventJobProgress, 0)
	}
	names = names[:0]
	for range len(ch) {
		names = append(names, (<-ch).Name)
	}
	if !slices.Contains(names, EventBusLagged) {
		t.Fatalf("expected a new BusLagged, got %v", names)
	}
}

func TestBusCloseAndUnsubscribe(t *testing.T) {
	bus := NewBus(nil)
	ch1, unsubscribe := bus.Subscribe(nil, 0)
	ch2, _ := bus.Subscribe(nil, 0)

	unsubscribe()
	unsubscribe() // idempotent
	if _, open := <-ch1; open {
		t.Fatal("unsubscribe must close the channel")
	}
	bus.Close()
	if _, open := <-ch2; open {
		t.Fatal("Close must close every channel")
	}
	bus.Publish(context.Background(), EventAppReady, nil) // no panic
	ch3, _ := bus.Subscribe(nil, 0)
	if _, open := <-ch3; open {
		t.Fatal("subscribing to a closed bus returns a closed channel")
	}
}

func TestBusConcurrentUse(t *testing.T) {
	bus := NewBus(nil)
	var wg sync.WaitGroup
	for range 8 {
		wg.Go(func() {
			ch, unsubscribe := bus.Subscribe(nil, 8)
			for range 50 {
				bus.Publish(context.Background(), EventJobProgress, nil)
				select {
				case <-ch:
				default:
				}
			}
			unsubscribe()
		})
	}
	wg.Go(bus.Close)
	wg.Wait()
}

func TestFakeClock(t *testing.T) {
	start := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
	clock := NewFakeClock(start)
	clock.Advance(time.Hour)
	if got := clock.Now(); !got.Equal(start.Add(time.Hour)) {
		t.Fatalf("got %v", got)
	}
	if UnixMilli(start) != 1767225600000 {
		t.Fatal("UnixMilli")
	}
}
