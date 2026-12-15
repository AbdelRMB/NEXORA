package jobs

import (
	"context"
	"fmt"
	"log/slog"
	"runtime/debug"
	"slices"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Priorities. Higher runs first.
const (
	PriorityLow    = 0
	PriorityNormal = 10
	PriorityHigh   = 20
)

// progressInterval bounds how often a job publishes progress events.
const progressInterval = 100 * time.Millisecond

// Spec describes a job to run.
type Spec struct {
	Kind string // e.g. "discovery.scan"
	// Target identifies what the job works on. Two active jobs never share
	// the same Kind and Target: the second submission is refused.
	Target   string
	Priority int
	Run      func(ctx context.Context, j *Job) error
}

// Info is the public state of a job.
type Info struct {
	ID        core.ID       `json:"id"`
	Kind      string        `json:"kind"`
	Target    string        `json:"target"`
	State     core.JobState `json:"state"`
	Done      int64         `json:"done"`
	Total     int64         `json:"total"`
	Phase     string        `json:"phase,omitempty"`
	Message   string        `json:"message,omitempty"`
	CreatedAt time.Time     `json:"createdAt"`
}

// Job is the handle a running job uses to report progress and honour pause.
type Job struct {
	m        *Manager
	spec     Spec
	info     Info
	seq      uint64
	cancel   context.CancelFunc
	resumed  chan struct{} // closed while running, replaced when paused
	lastEmit time.Time
}

// Manager owns every background goroutine of the application.
type Manager struct {
	bus    *core.Bus
	logger *slog.Logger
	clock  core.Clock

	ctx    context.Context
	stop   context.CancelFunc
	wg     sync.WaitGroup
	slots  int
	seq    uint64
	mu     sync.Mutex
	queued []*Job
	active map[core.ID]*Job // queued, running and paused jobs
	closed bool
}

// NewManager returns a manager running at most concurrency jobs at once.
func NewManager(bus *core.Bus, logger *slog.Logger, clock core.Clock, concurrency int) *Manager {
	ctx, stop := context.WithCancel(context.Background())
	return &Manager{
		bus: bus, logger: core.ModuleLogger(logger, "jobs"), clock: clock,
		ctx: ctx, stop: stop, slots: max(concurrency, 1), active: map[core.ID]*Job{},
	}
}

// Submit queues a job and returns its identifier.
func (m *Manager) Submit(spec Spec) (core.ID, error) {
	if spec.Kind == "" || spec.Run == nil {
		return "", core.E(core.CodeInvalidArgument, nil, "field", "spec")
	}
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.closed {
		return "", core.E(core.CodeCancelled, nil)
	}
	for _, j := range m.active {
		if j.spec.Kind == spec.Kind && j.spec.Target == spec.Target {
			return "", core.E(core.CodeJobAlreadyRunning, nil, "kind", spec.Kind)
		}
	}
	m.seq++
	resumed := make(chan struct{})
	close(resumed)
	j := &Job{
		m: m, spec: spec, seq: m.seq, resumed: resumed,
		info: Info{ID: core.NewID(), Kind: spec.Kind, Target: spec.Target, State: core.JobQueued, CreatedAt: m.clock.Now()},
	}
	m.active[j.info.ID] = j
	m.queued = append(m.queued, j)
	m.publishLocked(j, true)
	m.scheduleLocked()
	return j.info.ID, nil
}

func (m *Manager) runningLocked() int {
	n := 0
	for _, j := range m.active {
		if j.info.State == core.JobRunning || j.info.State == core.JobPaused {
			n++
		}
	}
	return n
}

// scheduleLocked starts queued jobs while slots are free, highest priority
// first, then in submission order.
func (m *Manager) scheduleLocked() {
	for len(m.queued) > 0 && m.runningLocked() < m.slots {
		slices.SortStableFunc(m.queued, func(a, b *Job) int {
			if a.spec.Priority != b.spec.Priority {
				return b.spec.Priority - a.spec.Priority
			}
			return int(a.seq) - int(b.seq) //nolint:gosec // small counters
		})
		j := m.queued[0]
		m.queued = m.queued[1:]
		ctx, cancel := context.WithCancel(m.ctx)
		j.cancel = cancel
		j.info.State = core.JobRunning
		m.publishLocked(j, true)
		m.wg.Go(func() { m.run(ctx, j) })
	}
}

func (m *Manager) run(ctx context.Context, j *Job) {
	err := m.safeRun(ctx, j)
	cancelled := ctx.Err() != nil
	j.cancel()

	m.mu.Lock()
	defer m.mu.Unlock()
	finished := core.JobFinished{ID: j.info.ID, Kind: j.info.Kind}
	switch {
	case err == nil:
		j.info.State = core.JobSucceeded
	case cancelled:
		j.info.State = core.JobCancelled
		finished.Code = core.CodeCancelled
	default:
		j.info.State = core.JobFailed
		finished.Code = core.CodeOf(err)
		m.logger.Warn("job failed", slog.String("kind", j.info.Kind), slog.Any("error", err))
	}
	finished.State = j.info.State
	delete(m.active, j.info.ID)
	m.bus.Publish(context.WithoutCancel(ctx), core.EventJobFinished, finished)
	// Queued jobs derive from the manager lifetime, not from the job that
	// just ended.
	m.scheduleLocked() //nolint:contextcheck // see above
}

// safeRun turns a panic in a job into an INTERNAL error with a logged stack.
func (m *Manager) safeRun(ctx context.Context, j *Job) (err error) {
	defer func() {
		if p := recover(); p != nil {
			m.logger.Error("job panicked", slog.String("kind", j.info.Kind),
				slog.Any("panic", p), slog.String("stack", string(debug.Stack())))
			err = core.E(core.CodeInternal, fmt.Errorf("panic: %v", p))
		}
	}()
	return j.spec.Run(ctx, j)
}

func (m *Manager) publishLocked(j *Job, force bool) {
	now := m.clock.Now()
	if !force && now.Sub(j.lastEmit) < progressInterval {
		return
	}
	j.lastEmit = now
	m.bus.Publish(m.ctx, core.EventJobProgress, core.JobProgress{
		ID: j.info.ID, Kind: j.info.Kind, State: j.info.State,
		Done: j.info.Done, Total: j.info.Total, Phase: j.info.Phase, Message: j.info.Message,
	})
}

// ID returns the job identifier.
func (j *Job) ID() core.ID { return j.info.ID }

// Progress reports progress. Events are limited to one per 100 ms; the last
// state is always visible through Manager.List. message must be a
// translation key or a value safe to show (no secret).
func (j *Job) Progress(done, total int64, phase, message string) {
	j.m.mu.Lock()
	defer j.m.mu.Unlock()
	j.info.Done, j.info.Total, j.info.Phase, j.info.Message = done, total, phase, message
	j.m.publishLocked(j, false)
}

// Checkpoint blocks while the job is paused. Long jobs call it between
// units of work. It returns the context error when the job is cancelled.
func (j *Job) Checkpoint(ctx context.Context) error {
	j.m.mu.Lock()
	resumed := j.resumed
	j.m.mu.Unlock()
	select {
	case <-resumed:
		return ctx.Err()
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (m *Manager) find(id core.ID) (*Job, error) {
	j, ok := m.active[id]
	if !ok {
		return nil, core.E(core.CodeNotFound, nil, "id", id.String())
	}
	return j, nil
}

// Cancel stops a queued, running or paused job.
func (m *Manager) Cancel(id core.ID) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	j, err := m.find(id)
	if err != nil {
		return err
	}
	if j.info.State == core.JobQueued {
		m.queued = slices.DeleteFunc(m.queued, func(q *Job) bool { return q == j })
		delete(m.active, id)
		j.info.State = core.JobCancelled
		m.bus.Publish(m.ctx, core.EventJobFinished, core.JobFinished{ID: id, Kind: j.info.Kind, State: core.JobCancelled, Code: core.CodeCancelled})
		return nil
	}
	j.cancel()
	return nil
}

// Pause suspends a running job at its next Checkpoint.
func (m *Manager) Pause(id core.ID) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	j, err := m.find(id)
	if err != nil {
		return err
	}
	if j.info.State != core.JobRunning {
		return core.E(core.CodeConflict, nil, "state", string(j.info.State))
	}
	j.info.State = core.JobPaused
	j.resumed = make(chan struct{})
	m.publishLocked(j, true)
	return nil
}

// Resume restarts a paused job.
func (m *Manager) Resume(id core.ID) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	j, err := m.find(id)
	if err != nil {
		return err
	}
	if j.info.State != core.JobPaused {
		return core.E(core.CodeConflict, nil, "state", string(j.info.State))
	}
	j.info.State = core.JobRunning
	close(j.resumed)
	m.publishLocked(j, true)
	return nil
}

// List returns the active jobs, oldest first.
func (m *Manager) List() []Info {
	m.mu.Lock()
	defer m.mu.Unlock()
	out := make([]Info, 0, len(m.active))
	for _, j := range m.active {
		out = append(out, j.info)
	}
	slices.SortFunc(out, func(a, b Info) int { return a.CreatedAt.Compare(b.CreatedAt) })
	return out
}

// Shutdown cancels every job and waits for them until ctx expires.
func (m *Manager) Shutdown(ctx context.Context) error {
	m.mu.Lock()
	m.closed = true
	m.queued = nil
	for id, j := range m.active {
		if j.info.State == core.JobQueued {
			delete(m.active, id)
		}
	}
	m.mu.Unlock()
	m.stop()

	done := make(chan struct{})
	go func() {
		m.wg.Wait()
		close(done)
	}()
	select {
	case <-done:
		return nil
	case <-ctx.Done():
		return core.E(core.CodeTimeout, ctx.Err())
	}
}
