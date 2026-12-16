//! Periodic background work, run under conditions.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use nexora_core::{AppError, CancelToken, Clock};

/// How often the scheduler checks its tasks when no tick is given.
pub const DEFAULT_TICK: Duration = Duration::from_secs(30);

type Interval = Box<dyn Fn() -> Duration + Send + Sync>;
type Ready = Box<dyn Fn() -> bool + Send + Sync>;
type Run = Arc<dyn Fn(&CancelToken) -> Result<(), AppError> + Send + Sync>;

/// Periodic work.
pub struct Task {
    name: String,
    interval: Interval,
    first_delay: Duration,
    ready: Option<Ready>,
    run: Run,
}

impl std::fmt::Debug for Task {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Task")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Task {
    /// A task named `name`; `interval` is read at every check (it usually
    /// comes from a setting) and zero turns the task off.
    pub fn new(
        name: impl Into<String>,
        interval: impl Fn() -> Duration + Send + Sync + 'static,
        run: impl Fn(&CancelToken) -> Result<(), AppError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            interval: Box::new(interval),
            first_delay: Duration::ZERO,
            ready: None,
            run: Arc::new(run),
        }
    }

    /// The wait before the first run, counted from the start.
    #[must_use]
    pub fn first_delay(mut self, delay: Duration) -> Self {
        self.first_delay = delay;
        self
    }

    /// Whether the conditions to run hold now (user inactive, mains
    /// power…); a due task that is not ready waits for the next check.
    #[must_use]
    pub fn ready(mut self, ready: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        self.ready = Some(Box::new(ready));
        self
    }
}

struct Scheduled {
    task: Task,
    next: Option<SystemTime>,
    running: bool,
}

struct State {
    tasks: Vec<Arc<Mutex<Scheduled>>>,
    started: Option<SystemTime>,
}

/// Runs tasks periodically under conditions. A task never runs twice at
/// the same time.
pub struct Scheduler {
    clock: Arc<dyn Clock>,
    state: Arc<Mutex<State>>,
    cancel: CancelToken,
    stop: Mutex<Option<(Sender<()>, JoinHandle<()>)>>,
    runs: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl std::fmt::Debug for Scheduler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scheduler").finish_non_exhaustive()
    }
}

impl Scheduler {
    /// A stopped scheduler.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            state: Arc::new(Mutex::new(State {
                tasks: Vec::new(),
                started: None,
            })),
            cancel: CancelToken::new(),
            stop: Mutex::new(None),
            runs: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Registers a task; added after the start, it is scheduled from now.
    pub fn add(&self, task: Task) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let next = state.started.map(|_| self.clock.now() + task.first_delay);
        state.tasks.push(Arc::new(Mutex::new(Scheduled {
            task,
            next,
            running: false,
        })));
    }

    /// Checks the tasks every `tick` until [`Scheduler::stop`].
    pub fn start(&self, tick: Duration) {
        let mut stop = self.stop.lock().unwrap_or_else(PoisonError::into_inner);
        if stop.is_some() {
            return;
        }
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = self.clock.now();
            state.started = Some(now);
            for task in &state.tasks {
                let mut t = task.lock().unwrap_or_else(PoisonError::into_inner);
                t.next = Some(now + t.task.first_delay);
            }
        }
        let (tx, rx) = channel();
        let this = self.clone_for_loop();
        let tick = if tick.is_zero() { DEFAULT_TICK } else { tick };
        let handle = std::thread::spawn(move || {
            loop {
                this.check();
                match rx.recv_timeout(tick) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => return,
                }
            }
        });
        *stop = Some((tx, handle));
    }

    fn clone_for_loop(&self) -> Self {
        Self {
            clock: self.clock.clone(),
            state: self.state.clone(),
            cancel: self.cancel.clone(),
            stop: Mutex::new(None),
            runs: self.runs.clone(),
        }
    }

    /// Runs the due and ready tasks, each in its own thread. The loop of
    /// [`Scheduler::start`] calls it; tests call it directly.
    pub fn check(&self) {
        let now = self.clock.now();
        let tasks = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tasks
            .clone();
        for task in tasks {
            let (name, run) = {
                let mut t = task.lock().unwrap_or_else(PoisonError::into_inner);
                let interval = (t.task.interval)();
                let due = t.next.is_some_and(|next| now >= next);
                if interval.is_zero()
                    || t.running
                    || !due
                    || t.task.ready.as_ref().is_some_and(|ready| !ready())
                {
                    continue;
                }
                t.running = true;
                t.next = Some(now + interval);
                (t.task.name.clone(), t.task.run.clone())
            };
            let cancel = self.cancel.clone();
            let handle = std::thread::spawn(move || {
                // Run without the lock: the next checks see `running` and skip.
                match catch_unwind(AssertUnwindSafe(|| run(&cancel))) {
                    Err(_) => tracing::error!(task = %name, "task panicked"),
                    Ok(Err(e)) if !cancel.is_cancelled() => {
                        tracing::info!(task = %name, error = %e, "task failed");
                    }
                    _ => {}
                }
                task.lock().unwrap_or_else(PoisonError::into_inner).running = false;
            });
            let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
            runs.retain(|h| !h.is_finished());
            runs.push(handle);
        }
    }

    /// Ends the loop, cancels the running tasks and waits for them.
    pub fn stop(&self) {
        self.cancel.cancel();
        if let Some((tx, handle)) = self.stop.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(());
            let _ = handle.join();
        }
        let runs: Vec<JoinHandle<()>> =
            std::mem::take(&mut *self.runs.lock().unwrap_or_else(PoisonError::into_inner));
        for run in runs {
            let _ = run.join();
        }
    }
}
