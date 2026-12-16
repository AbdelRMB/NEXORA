package git

import (
	"context"
	"log/slog"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/db"
)

// Priority orders the status reads waiting in the queue.
type Priority int

// Priorities, most urgent first.
const (
	PriorityActive   Priority = iota // the project shown
	PriorityVisible                  // projects visible on the screen
	PriorityFavorite                 // favourites, watched repositories
	PriorityRest                     // everything else (startup refresh)
)

// Queue pacing.
const (
	// restPace spreads the reads of PriorityRest over time: a worker waits
	// this long after each of them, so that they never load the computer.
	restPace = 150 * time.Millisecond
	// flushDelay groups the announced changes.
	flushDelay = 300 * time.Millisecond
)

type pendingRead struct {
	priority Priority
	seq      uint64
}

// Queue reads the status of repositories in the background, most urgent
// first, a few at a time. A repository requested several times is read
// once; one requested while being read is read again afterwards.
type Queue struct {
	statuses *Statuses
	workers  int

	mu      sync.Mutex
	pending map[string]pendingRead
	running map[string]bool
	again   map[string]Priority
	seq     uint64
	wake    chan struct{}
	changed []string
	timer   *time.Timer
	ctx     context.Context //nolint:containedctx // context of Run, for the delayed publication
}

// NewQueue returns a queue that reads with the given number of workers.
func NewQueue(s *Statuses, workers int) *Queue {
	if workers <= 0 {
		workers = DefaultRefreshConcurrency
	}
	return &Queue{
		statuses: s, workers: workers, wake: make(chan struct{}, 1),
		pending: map[string]pendingRead{}, running: map[string]bool{}, again: map[string]Priority{},
	}
}

// Request queues the given projects. A pending request keeps the most
// urgent of its priorities.
func (q *Queue) Request(p Priority, projectIDs ...string) {
	q.mu.Lock()
	for _, id := range projectIDs {
		if q.running[id] {
			if old, ok := q.again[id]; !ok || p < old {
				q.again[id] = p
			}
			continue
		}
		q.push(id, p)
	}
	q.mu.Unlock()
	q.signal()
}

// push is called with mu held.
func (q *Queue) push(id string, p Priority) {
	if old, ok := q.pending[id]; ok && old.priority <= p {
		return
	}
	q.seq++
	q.pending[id] = pendingRead{priority: p, seq: q.seq}
}

func (q *Queue) signal() {
	select {
	case q.wake <- struct{}{}:
	default:
	}
}

// RequestAll queues every repository of the catalogue: favourites first,
// the others at PriorityRest.
func (q *Queue) RequestAll(ctx context.Context) error {
	repos, err := q.statuses.db.Read().ListStatusRepositories(ctx)
	if err != nil {
		return db.Err(err)
	}
	q.mu.Lock()
	for _, r := range repos {
		p := PriorityRest
		if r.IsFavorite == 1 {
			p = PriorityFavorite
		}
		if !q.running[r.ID] {
			q.push(r.ID, p)
		}
	}
	q.mu.Unlock()
	q.signal()
	return nil
}

// Pending returns the number of repositories waiting.
func (q *Queue) Pending() int {
	q.mu.Lock()
	defer q.mu.Unlock()
	return len(q.pending)
}

// next takes the most urgent request, oldest first.
func (q *Queue) next() (string, Priority, bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	best, found := "", false
	var bestRead pendingRead
	for id, r := range q.pending {
		if !found || r.priority < bestRead.priority || (r.priority == bestRead.priority && r.seq < bestRead.seq) {
			best, bestRead, found = id, r, true
		}
	}
	if !found {
		return "", 0, false
	}
	delete(q.pending, best)
	q.running[best] = true
	return best, bestRead.priority, true
}

// Run reads the queued repositories until ctx ends.
func (q *Queue) Run(ctx context.Context) {
	q.mu.Lock()
	q.ctx = ctx
	q.mu.Unlock()
	var wg sync.WaitGroup
	for range q.workers {
		wg.Go(func() { q.work(ctx) })
	}
	wg.Wait()
}

func (q *Queue) work(ctx context.Context) {
	for {
		id, p, ok := q.next()
		if !ok {
			select {
			case <-ctx.Done():
				return
			case <-q.wake:
				q.signal() // let the other workers look too
				continue
			}
		}
		q.read(ctx, id)
		if p == PriorityRest {
			select {
			case <-ctx.Done():
				return
			case <-time.After(restPace):
			}
		}
	}
}

func (q *Queue) read(ctx context.Context, id string) {
	repo, err := q.statuses.db.Read().GetStatusRepository(ctx, id)
	if err == nil && repo.Kind != "bare" && repo.Status != "missing" && repo.Status != "volume_unavailable" {
		if _, err := q.statuses.refreshOne(ctx, id, repo.Path); err != nil && core.CodeOf(err) != core.CodeCancelled {
			q.statuses.logger.Debug("queued status not read", slog.String("project", id), slog.Any("error", err))
		}
	}
	q.mu.Lock()
	delete(q.running, id)
	if p, again := q.again[id]; again {
		delete(q.again, id)
		q.push(id, p)
	}
	q.changed = append(q.changed, id)
	if q.timer == nil {
		q.timer = time.AfterFunc(flushDelay, q.flush)
	}
	q.mu.Unlock()
	q.signal()
}

// flush announces the repositories read since the last flush.
func (q *Queue) flush() {
	q.mu.Lock()
	ids, ctx := q.changed, q.ctx
	q.changed, q.timer = nil, nil
	q.mu.Unlock()
	if len(ids) > 0 && ctx != nil {
		q.statuses.bus.Publish(context.WithoutCancel(ctx), EventStatusChanged, StatusChanged{ProjectIDs: ids})
	}
}
