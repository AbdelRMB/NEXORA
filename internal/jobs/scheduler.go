package jobs

import (
	"context"
	"log/slog"
	"sync"
	"time"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// Task is periodic background work.
type Task struct {
	Name string
	// Interval returns the time between two runs, read at every check (it
	// usually comes from a setting). 0 or less turns the task off.
	Interval func() time.Duration
	// FirstDelay is the wait before the first run, counted from Start.
	FirstDelay time.Duration
	// Ready reports whether the conditions to run hold now (user inactive,
	// mains power…). A due task that is not ready waits for the next
	// check. Nil means always ready.
	Ready func() bool
	// Run does the work. A task never runs twice at the same time.
	Run func(ctx context.Context) error
}

// DefaultSchedulerTick is how often the scheduler checks its tasks.
const DefaultSchedulerTick = 30 * time.Second

// Scheduler runs tasks periodically under conditions. It is safe for
// concurrent use.
type Scheduler struct {
	clock  core.Clock
	logger *slog.Logger
	tick   time.Duration

	mu      sync.Mutex
	tasks   []*scheduled
	started time.Time
	cancel  context.CancelFunc
	wg      sync.WaitGroup
}

type scheduled struct {
	task    Task
	next    time.Time // zero until the scheduler starts
	running bool
}

// NewScheduler returns a stopped scheduler checking its tasks every tick
// (DefaultSchedulerTick when tick is 0).
func NewScheduler(clock core.Clock, logger *slog.Logger, tick time.Duration) *Scheduler {
	if tick <= 0 {
		tick = DefaultSchedulerTick
	}
	return &Scheduler{clock: clock, logger: core.ModuleLogger(logger, "scheduler"), tick: tick}
}

// Add registers a task. Tasks added after Start are scheduled from the
// moment they are added.
func (s *Scheduler) Add(t Task) {
	s.mu.Lock()
	defer s.mu.Unlock()
	st := &scheduled{task: t}
	if !s.started.IsZero() {
		st.next = s.clock.Now().Add(t.FirstDelay)
	}
	s.tasks = append(s.tasks, st)
}

// Start checks the tasks every tick until Stop or ctx ends.
func (s *Scheduler) Start(ctx context.Context) {
	s.mu.Lock()
	if s.cancel != nil {
		s.mu.Unlock()
		return
	}
	ctx, s.cancel = context.WithCancel(ctx)
	s.started = s.clock.Now()
	for _, st := range s.tasks {
		st.next = s.started.Add(st.task.FirstDelay)
	}
	s.mu.Unlock()
	s.wg.Go(func() {
		ticker := time.NewTicker(s.tick)
		defer ticker.Stop()
		for {
			s.Check(ctx)
			select {
			case <-ctx.Done():
				return
			case <-ticker.C:
			}
		}
	})
}

// Check runs the tasks that are due and ready, each in its own goroutine.
// The loop of Start calls it; tests call it directly.
func (s *Scheduler) Check(ctx context.Context) {
	now := s.clock.Now()
	s.mu.Lock()
	var due []*scheduled
	for _, st := range s.tasks {
		interval := st.task.Interval()
		if interval <= 0 || st.running || st.next.IsZero() || now.Before(st.next) {
			continue
		}
		if st.task.Ready != nil && !st.task.Ready() {
			continue
		}
		st.running = true
		st.next = now.Add(interval)
		due = append(due, st)
	}
	s.mu.Unlock()
	for _, st := range due {
		s.wg.Go(func() {
			defer func() {
				if r := recover(); r != nil {
					s.logger.Error("task panicked", slog.String("task", st.task.Name), slog.Any("panic", r))
				}
				s.mu.Lock()
				st.running = false
				s.mu.Unlock()
			}()
			if err := st.task.Run(ctx); err != nil && ctx.Err() == nil {
				s.logger.Info("task failed", slog.String("task", st.task.Name), slog.Any("error", err))
			}
		})
	}
}

// Stop ends the loop and waits for the running tasks, whose context is
// cancelled.
func (s *Scheduler) Stop() {
	s.mu.Lock()
	cancel := s.cancel
	s.mu.Unlock()
	if cancel != nil {
		cancel()
	}
	s.wg.Wait()
}
