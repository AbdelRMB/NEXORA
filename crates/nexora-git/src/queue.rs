//! Background status reads, most urgent first.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nexora_core::{AppError, CancelToken, ErrorCode};
use nexora_db::DbResultExt;
use nexora_db::queries::git as q;

use crate::refresh::{DEFAULT_REFRESH_CONCURRENCY, Statuses, readable};

/// Order of the status reads waiting in the queue, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// The project shown.
    Active,
    /// Projects visible on the screen.
    Visible,
    /// Favourites, watched repositories.
    Favorite,
    /// Everything else (startup refresh).
    Rest,
}

/// A worker waits this long after each read of [`Priority::Rest`]: those
/// reads never load the computer.
const REST_PACE: Duration = Duration::from_millis(150);
/// Groups the announced changes.
const FLUSH_DELAY: Duration = Duration::from_millis(300);
/// How often waiting threads check their cancellation.
const CANCEL_CHECK: Duration = Duration::from_millis(50);

#[derive(Debug, Default)]
struct State {
    /// Waiting reads: priority and order of arrival.
    pending: HashMap<String, (Priority, u64)>,
    running: HashSet<String>,
    /// Asked again while being read.
    again: HashMap<String, Priority>,
    seq: u64,
    /// Read since the last announcement.
    changed: Vec<String>,
    flush_at: Option<Instant>,
}

impl State {
    fn push(&mut self, id: &str, p: Priority) {
        if self.pending.get(id).is_some_and(|(old, _)| *old <= p) {
            return;
        }
        self.seq += 1;
        self.pending.insert(id.to_string(), (p, self.seq));
    }
}

/// Reads the status of repositories in the background, most urgent first,
/// a few at a time. A repository requested several times is read once;
/// one requested while being read is read again afterwards.
#[derive(Debug)]
pub struct Queue {
    statuses: Arc<Statuses>,
    workers: usize,
    state: Mutex<State>,
    wake: Condvar,
}

impl Queue {
    /// A queue that reads with `workers` threads (0: the default).
    #[must_use]
    pub fn new(statuses: Arc<Statuses>, workers: usize) -> Self {
        Self {
            statuses,
            workers: if workers == 0 {
                DEFAULT_REFRESH_CONCURRENCY
            } else {
                workers
            },
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues the given projects. A pending request keeps the most urgent
    /// of its priorities.
    pub fn request<S: AsRef<str>>(&self, p: Priority, project_ids: &[S]) {
        let mut state = self.state();
        for id in project_ids {
            let id = id.as_ref();
            if state.running.contains(id) {
                let again = state.again.entry(id.to_string()).or_insert(p);
                *again = (*again).min(p);
            } else {
                state.push(id, p);
            }
        }
        drop(state);
        self.wake.notify_all();
    }

    /// Queues every repository of the catalogue: favourites first, the
    /// others at [`Priority::Rest`].
    ///
    /// # Errors
    ///
    /// The database errors.
    pub fn request_all(&self) -> Result<(), AppError> {
        let repos = self.statuses.db().read(|c| q::list_status_repositories(c).db())?;
        let mut state = self.state();
        for r in repos {
            let p = if r.is_favorite == 1 {
                Priority::Favorite
            } else {
                Priority::Rest
            };
            if !state.running.contains(&r.id) {
                state.push(&r.id, p);
            }
        }
        drop(state);
        self.wake.notify_all();
        Ok(())
    }

    /// The number of repositories waiting.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.state().pending.len()
    }

    /// Takes the most urgent request, oldest first.
    pub(crate) fn next(&self) -> Option<(String, Priority)> {
        let mut state = self.state();
        let (id, (p, _)) = state
            .pending
            .iter()
            .min_by_key(|(_, (p, seq))| (*p, *seq))
            .map(|(id, r)| (id.clone(), *r))?;
        state.pending.remove(&id);
        state.running.insert(id.clone());
        Some((id, p))
    }

    /// Reads the queued repositories until `cancel`; then announces what
    /// was read and returns.
    pub fn run(&self, cancel: &CancelToken) {
        std::thread::scope(|scope| {
            for _ in 0..self.workers {
                scope.spawn(|| self.work(cancel));
            }
            scope.spawn(|| self.announce(cancel));
        });
        self.flush();
    }

    fn work(&self, cancel: &CancelToken) {
        while !cancel.is_cancelled() {
            let Some((id, p)) = self.next() else {
                let state = self.state();
                if state.pending.is_empty() {
                    drop(
                        self.wake
                            .wait_timeout(state, CANCEL_CHECK)
                            .unwrap_or_else(PoisonError::into_inner),
                    );
                }
                continue;
            };
            self.read(&id, p, cancel);
            if p == Priority::Rest {
                let until = Instant::now() + REST_PACE;
                while !cancel.is_cancelled() && Instant::now() < until {
                    std::thread::sleep(CANCEL_CHECK.min(until.saturating_duration_since(Instant::now())));
                }
            }
        }
    }

    fn read(&self, id: &str, asked: Priority, cancel: &CancelToken) {
        let row = self.statuses.db().read(|c| q::get_status_repository(c, id).db());
        if let Ok(row) = row
            && readable(&row)
            && let Err(e) = self.statuses.refresh_one(id, &row.path, cancel)
            && e.code() != ErrorCode::Cancelled
        {
            tracing::debug!(project = id, error = %e, "queued status not read");
        }
        let mut state = self.state();
        state.running.remove(id);
        if let Some(p) = state.again.remove(id) {
            state.push(id, p);
        }
        state.changed.push(id.to_string());
        if asked == Priority::Active {
            // The user looks at it: told at once.
            state.flush_at = Some(Instant::now());
        } else {
            state.flush_at.get_or_insert_with(|| Instant::now() + FLUSH_DELAY);
        }
        drop(state);
        self.wake.notify_all();
    }

    /// Announces the repositories read, grouped, until `cancel`.
    fn announce(&self, cancel: &CancelToken) {
        while !cancel.is_cancelled() {
            let state = self.state();
            let wait = match state.flush_at {
                Some(at) if at <= Instant::now() => {
                    drop(state);
                    self.flush();
                    continue;
                }
                Some(at) => at.saturating_duration_since(Instant::now()).min(CANCEL_CHECK),
                None => CANCEL_CHECK,
            };
            drop(
                self.wake
                    .wait_timeout(state, wait)
                    .unwrap_or_else(PoisonError::into_inner),
            );
        }
    }

    /// Announces the repositories read since the last announcement.
    fn flush(&self) {
        let ids = {
            let mut state = self.state();
            state.flush_at = None;
            std::mem::take(&mut state.changed)
        };
        self.statuses.announce(ids);
    }
}
