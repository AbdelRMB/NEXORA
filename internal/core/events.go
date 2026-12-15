package core

import (
	"context"
	"sync"
	"time"
)

// EventName identifies an event type. The catalogue is in events_catalog.go.
type EventName string

// Event is a typed notification published on the Bus.
//
// Payload must never contain a secret or file content: events are logged and
// may be forwarded to the frontend.
type Event struct {
	Name        EventName `json:"name"`
	Version     int       `json:"version"`
	Time        time.Time `json:"time"`
	Correlation string    `json:"correlation,omitempty"`
	Payload     any       `json:"payload,omitempty"`
}

// DefaultSubscriberBuffer is the queue size of a subscriber.
const DefaultSubscriberBuffer = 256

// Bus is an in-process publish/subscribe event bus.
//
// Publish never blocks: when a subscriber's queue is full, its oldest event
// is dropped and a BusLagged event is queued so it can resynchronise.
type Bus struct {
	clock  Clock
	mu     sync.RWMutex
	subs   map[*subscriber]struct{}
	closed bool
}

type subscriber struct {
	filter func(EventName) bool
	ch     chan Event
	mu     sync.Mutex // serialises sends to ch and its closing
	closed bool
	lagged bool
}

// NewBus returns an empty bus.
func NewBus(clock Clock) *Bus {
	if clock == nil {
		clock = SystemClock{}
	}
	return &Bus{clock: clock, subs: map[*subscriber]struct{}{}}
}

// Publish delivers an event to every matching subscriber. It fills in the
// time and the correlation identifier of ctx.
func (b *Bus) Publish(ctx context.Context, name EventName, payload any) {
	evt := Event{
		Name:        name,
		Version:     1,
		Time:        b.clock.Now(),
		Correlation: CorrelationOf(ctx),
		Payload:     payload,
	}
	b.mu.RLock()
	defer b.mu.RUnlock()
	if b.closed {
		return
	}
	for sub := range b.subs {
		if sub.filter == nil || sub.filter(name) {
			sub.send(evt, b.clock)
		}
	}
}

func (s *subscriber) send(evt Event, clock Clock) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return
	}
	select {
	case s.ch <- evt:
		// Room was available: any previous lag episode is over.
		s.lagged = false
		return
	default:
	}
	// Queue full: drop the oldest events to make room for the new event and,
	// once per lag episode, a BusLagged marker. A dropped marker is queued
	// again so the subscriber always learns that it must resynchronise.
	need := 1
	if !s.lagged {
		need = 2
	}
	for dropped := 0; dropped < need; dropped++ {
		select {
		case old := <-s.ch:
			if old.Name == EventBusLagged && s.lagged {
				s.lagged = false
				need = 2
			}
		default:
			dropped = need
		}
	}
	if !s.lagged {
		s.lagged = true
		s.ch <- Event{Name: EventBusLagged, Version: 1, Time: clock.Now()}
	}
	s.ch <- evt
}

// Subscribe returns a channel receiving the events accepted by filter (all
// events when filter is nil) and a function that ends the subscription and
// closes the channel. buffer <= 0 uses DefaultSubscriberBuffer.
func (b *Bus) Subscribe(filter func(EventName) bool, buffer int) (<-chan Event, func()) {
	if buffer <= 0 {
		buffer = DefaultSubscriberBuffer
	}
	sub := &subscriber{filter: filter, ch: make(chan Event, max(buffer, 2))}
	b.mu.Lock()
	if b.closed {
		b.mu.Unlock()
		close(sub.ch)
		return sub.ch, func() {}
	}
	b.subs[sub] = struct{}{}
	b.mu.Unlock()

	var once sync.Once
	return sub.ch, func() {
		once.Do(func() {
			b.mu.Lock()
			delete(b.subs, sub)
			b.mu.Unlock()
			sub.close()
		})
	}
}

func (s *subscriber) close() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if !s.closed {
		s.closed = true
		close(s.ch)
	}
}

// Close ends every subscription. Later publications are ignored.
func (b *Bus) Close() {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.closed {
		return
	}
	b.closed = true
	for sub := range b.subs {
		sub.close()
	}
	clear(b.subs)
}

// Names returns a filter accepting only the given event names.
func Names(names ...EventName) func(EventName) bool {
	set := make(map[EventName]struct{}, len(names))
	for _, n := range names {
		set[n] = struct{}{}
	}
	return func(n EventName) bool {
		_, ok := set[n]
		return ok
	}
}
