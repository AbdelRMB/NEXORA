package github

import (
	"context"
	"sync"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// prioritySlots bounds the requests in flight; a freed slot goes to the
// most urgent waiting request, oldest first.
type prioritySlots struct {
	mu      sync.Mutex
	free    int
	waiting []*waiter
	seq     uint64
}

type waiter struct {
	p     Priority
	seq   uint64
	ready chan struct{}
}

func newPrioritySlots(n int) *prioritySlots { return &prioritySlots{free: n} }

func (s *prioritySlots) acquire(ctx context.Context, p Priority) (func(), error) {
	s.mu.Lock()
	if s.free > 0 && len(s.waiting) == 0 {
		s.free--
		s.mu.Unlock()
		return s.release, nil
	}
	s.seq++
	w := &waiter{p: p, seq: s.seq, ready: make(chan struct{})}
	s.waiting = append(s.waiting, w)
	s.mu.Unlock()
	select {
	case <-w.ready:
		return s.release, nil
	case <-ctx.Done():
		s.mu.Lock()
		for i, x := range s.waiting {
			if x == w {
				s.waiting = append(s.waiting[:i], s.waiting[i+1:]...)
				s.mu.Unlock()
				return nil, core.AsAppError(context.Cause(ctx))
			}
		}
		s.mu.Unlock()
		// The slot was given meanwhile: give it back.
		<-w.ready
		s.release()
		return nil, core.AsAppError(context.Cause(ctx))
	}
}

func (s *prioritySlots) release() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.waiting) == 0 {
		s.free++
		return
	}
	best := 0
	for i, w := range s.waiting {
		b := s.waiting[best]
		if w.p < b.p || (w.p == b.p && w.seq < b.seq) {
			best = i
		}
	}
	w := s.waiting[best]
	s.waiting = append(s.waiting[:best], s.waiting[best+1:]...)
	close(w.ready)
}
