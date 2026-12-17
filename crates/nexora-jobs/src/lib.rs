//! Background jobs: priorities, deduplication, pause, resume, cancellation,
//! isolated panics and progress events. [`Scheduler`] runs periodic work.
//!
//! Every background thread of the application belongs to a [`Manager`] or a
//! [`Scheduler`]: nothing runs without an owner that can stop it.

mod scheduler;

pub use scheduler::{Scheduler, Task};

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use nexora_core::events::{JOB_FINISHED, JOB_PROGRESS};
use nexora_core::{AppError, Bus, CancelToken, Clock, ErrorCode, Id};

/// Low priority (verifications, indexes).
pub const PRIORITY_LOW: i32 = 0;
/// Normal priority.
pub const PRIORITY_NORMAL: i32 = 10;
/// High priority (asked by the user).
pub const PRIORITY_HIGH: i32 = 20;

/// Shortest interval between two progress events of a job.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// State of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Waiting for a free slot.
    Queued,
    /// Running.
    Running,
    /// Waiting at its next checkpoint.
    Paused,
    /// Ended without error.
    Succeeded,
    /// Ended with an error.
    Failed,
    /// Stopped by the user or the shutdown.
    Cancelled,
}

impl State {
    /// Stable text of the state (`queued`, `running`…).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            State::Queued => "queued",
            State::Running => "running",
            State::Paused => "paused",
            State::Succeeded => "succeeded",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

type Work = Box<dyn FnOnce(&Job) -> Result<(), AppError> + Send>;

/// A job to run.
pub struct Spec {
    /// Kind, such as `discovery.scan`.
    pub kind: String,
    /// What the job works on: two active jobs never share kind and target.
    pub target: String,
    /// Higher runs first.
    pub priority: i32,
    work: Work,
}

impl std::fmt::Debug for Spec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spec")
            .field("kind", &self.kind)
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

impl Spec {
    /// A job of `kind` on `target` that runs `work`.
    pub fn new(
        kind: impl Into<String>,
        target: impl Into<String>,
        priority: i32,
        work: impl FnOnce(&Job) -> Result<(), AppError> + Send + 'static,
    ) -> Self {
        Self {
            kind: kind.into(),
            target: target.into(),
            priority,
            work: Box::new(work),
        }
    }
}

/// The public state of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    /// Identifier.
    pub id: Id,
    /// Kind of the job.
    pub kind: String,
    /// What it works on.
    pub target: String,
    /// Current state.
    pub state: State,
    /// Units done.
    pub done: i64,
    /// Units in total (0: unknown).
    pub total: i64,
    /// Current phase (translation key).
    pub phase: String,
    /// Detail (translation key or safe value, never a secret).
    pub message: String,
    /// Submission time.
    pub created_at: SystemTime,
}

/// Payload of the `jobs.progress` event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobProgress(pub Info);

/// Payload of the `jobs.finished` event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobFinished {
    /// Identifier of the job.
    pub id: Id,
    /// Kind of the job.
    pub kind: String,
    /// `succeeded`, `failed` or `cancelled`.
    pub state: State,
    /// Error code when the job did not succeed.
    pub code: Option<ErrorCode>,
}

struct Entry {
    info: Info,
    seq: u64,
    priority: i32,
    cancel: CancelToken,
    work: Option<Work>,
    last_emit: Option<Instant>,
}

#[derive(Default)]
struct Table {
    entries: HashMap<Id, Entry>,
    seq: u64,
    running: usize,
    closed: bool,
}

struct Inner {
    bus: Bus,
    clock: Arc<dyn Clock>,
    slots: usize,
    table: Mutex<Table>,
    // Woken on pause, resume, cancel and end of a job.
    changed: Condvar,
}

/// The handle a running job uses to report progress and honour pause and
/// cancellation.
#[derive(Clone)]
pub struct Job {
    id: Id,
    cancel: CancelToken,
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Job {
    /// Identifier of the job.
    #[must_use]
    pub fn id(&self) -> &Id {
        &self.id
    }

    /// The cancellation token of the job, to pass to the commands it runs.
    #[must_use]
    pub fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }

    /// Whether the job was asked to stop.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Reports progress. Events are limited to one per 100 ms; the last state
    /// is always visible through [`Manager::list`].
    pub fn progress(&self, done: i64, total: i64, phase: &str, message: &str) {
        let mut table = self.inner.lock();
        if let Some(entry) = table.entries.get_mut(&self.id) {
            entry.info.done = done;
            entry.info.total = total;
            entry.info.phase = phase.to_string();
            entry.info.message = message.to_string();
            self.inner.publish_progress(entry, false);
        }
    }

    /// Blocks while the job is paused. Long jobs call it between units of
    /// work.
    ///
    /// # Errors
    ///
    /// `CANCELLED` once the job is cancelled.
    pub fn checkpoint(&self) -> Result<(), AppError> {
        let mut table = self.inner.lock();
        loop {
            if self.cancel.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            let paused = table
                .entries
                .get(&self.id)
                .is_some_and(|e| e.info.state == State::Paused);
            if !paused {
                return Ok(());
            }
            table = self
                .inner
                .changed
                .wait_timeout(table, Duration::from_millis(100))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish_progress(&self, entry: &mut Entry, force: bool) {
        let now = Instant::now();
        if !force && entry.last_emit.is_some_and(|t| now - t < PROGRESS_INTERVAL) {
            return;
        }
        entry.last_emit = Some(now);
        self.bus.publish(JOB_PROGRESS, JobProgress(entry.info.clone()));
    }
}

/// Runs the background jobs, at most a given number at once.
#[derive(Clone)]
pub struct Manager {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Manager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Manager")
            .field("slots", &self.inner.slots)
            .finish_non_exhaustive()
    }
}

fn not_found(id: &Id) -> AppError {
    AppError::new(ErrorCode::NotFound).param("id", id.as_str())
}

impl Manager {
    /// A manager running at most `concurrency` jobs at once.
    #[must_use]
    pub fn new(bus: Bus, clock: Arc<dyn Clock>, concurrency: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                bus,
                clock,
                slots: concurrency.max(1),
                table: Mutex::new(Table::default()),
                changed: Condvar::new(),
            }),
        }
    }

    /// Queues a job and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (no kind), `JOB_ALREADY_RUNNING` (same kind and
    /// target active), `CANCELLED` after the shutdown.
    pub fn submit(&self, spec: Spec) -> Result<Id, AppError> {
        if spec.kind.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "spec"));
        }
        let mut table = self.inner.lock();
        if table.closed {
            return Err(AppError::new(ErrorCode::Cancelled));
        }
        if table
            .entries
            .values()
            .any(|e| e.info.kind == spec.kind && e.info.target == spec.target)
        {
            return Err(AppError::new(ErrorCode::JobAlreadyRunning).param("kind", spec.kind));
        }
        table.seq += 1;
        let id = Id::new();
        let mut entry = Entry {
            info: Info {
                id: id.clone(),
                kind: spec.kind,
                target: spec.target,
                state: State::Queued,
                done: 0,
                total: 0,
                phase: String::new(),
                message: String::new(),
                created_at: self.inner.clock.now(),
            },
            seq: table.seq,
            priority: spec.priority,
            cancel: CancelToken::new(),
            work: Some(spec.work),
            last_emit: None,
        };
        self.inner.publish_progress(&mut entry, true);
        table.entries.insert(id.clone(), entry);
        self.schedule(&mut table);
        Ok(id)
    }

    /// Starts queued jobs while slots are free: highest priority first, then
    /// in submission order.
    fn schedule(&self, table: &mut Table) {
        while table.running < self.inner.slots {
            let next = table
                .entries
                .values()
                .filter(|e| e.info.state == State::Queued)
                .max_by(|a, b| a.priority.cmp(&b.priority).then(b.seq.cmp(&a.seq)))
                .map(|e| e.info.id.clone());
            let Some(id) = next else { return };
            let Some(entry) = table.entries.get_mut(&id) else {
                return;
            };
            let Some(work) = entry.work.take() else { return };
            entry.info.state = State::Running;
            self.inner.publish_progress(entry, true);
            let job = Job {
                id,
                cancel: entry.cancel.clone(),
                inner: self.inner.clone(),
            };
            table.running += 1;
            let manager = self.clone();
            std::thread::spawn(move || manager.run(&job, work));
        }
    }

    fn run(&self, job: &Job, work: Work) {
        let result = catch_unwind(AssertUnwindSafe(|| work(job))).unwrap_or_else(|panic| {
            let text = panic
                .downcast_ref::<&str>()
                .map(ToString::to_string)
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            tracing::error!(job = %job.id, panic = %text, "job panicked");
            Err(AppError::internal(format!("panic: {text}")))
        });
        let mut table = self.inner.lock();
        table.running = table.running.saturating_sub(1);
        if let Some(mut entry) = table.entries.remove(&job.id) {
            let (state, code) = match result {
                Ok(()) => (State::Succeeded, None),
                Err(_) if job.is_cancelled() => (State::Cancelled, Some(ErrorCode::Cancelled)),
                Err(e) => {
                    tracing::warn!(kind = %entry.info.kind, error = %e, "job failed");
                    (State::Failed, Some(e.code()))
                }
            };
            entry.info.state = state;
            self.inner.bus.publish(
                JOB_FINISHED,
                JobFinished {
                    id: job.id.clone(),
                    kind: entry.info.kind,
                    state,
                    code,
                },
            );
        }
        self.inner.changed.notify_all();
        self.schedule(&mut table);
    }

    /// Stops a queued, running or paused job.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` if the job is not active.
    pub fn cancel(&self, id: &Id) -> Result<(), AppError> {
        let mut table = self.inner.lock();
        let entry = table.entries.get(id).ok_or_else(|| not_found(id))?;
        entry.cancel.cancel();
        if entry.info.state == State::Queued
            && let Some(entry) = table.entries.remove(id)
        {
            let finished = JobFinished {
                id: id.clone(),
                kind: entry.info.kind,
                state: State::Cancelled,
                code: Some(ErrorCode::Cancelled),
            };
            self.inner.bus.publish(JOB_FINISHED, finished);
        }
        self.inner.changed.notify_all();
        Ok(())
    }

    /// Suspends a running job at its next checkpoint.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, or `CONFLICT` if the job is not running.
    pub fn pause(&self, id: &Id) -> Result<(), AppError> {
        self.switch(id, State::Running, State::Paused)
    }

    /// Restarts a paused job.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, or `CONFLICT` if the job is not paused.
    pub fn resume(&self, id: &Id) -> Result<(), AppError> {
        self.switch(id, State::Paused, State::Running)
    }

    fn switch(&self, id: &Id, from: State, to: State) -> Result<(), AppError> {
        let mut table = self.inner.lock();
        let entry = table.entries.get_mut(id).ok_or_else(|| not_found(id))?;
        if entry.info.state != from {
            return Err(AppError::new(ErrorCode::Conflict).param("state", entry.info.state.as_str()));
        }
        entry.info.state = to;
        self.inner.publish_progress(entry, true);
        self.inner.changed.notify_all();
        Ok(())
    }

    /// The active jobs, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<Info> {
        let table = self.inner.lock();
        let mut out: Vec<(u64, Info)> = table.entries.values().map(|e| (e.seq, e.info.clone())).collect();
        out.sort_by_key(|(seq, _)| *seq);
        out.into_iter().map(|(_, info)| info).collect()
    }

    /// Cancels every job and waits for the running ones at most `timeout`.
    ///
    /// # Errors
    ///
    /// `TIMEOUT` if jobs are still running after `timeout`.
    pub fn shutdown(&self, timeout: Duration) -> Result<(), AppError> {
        let deadline = Instant::now() + timeout;
        let mut table = self.inner.lock();
        table.closed = true;
        table.entries.retain(|_, e| e.info.state != State::Queued);
        for entry in table.entries.values() {
            entry.cancel.cancel();
        }
        self.inner.changed.notify_all();
        while table.running > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(AppError::new(ErrorCode::Timeout));
            }
            table = self
                .inner
                .changed
                .wait_timeout(table, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
