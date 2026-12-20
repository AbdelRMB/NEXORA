//! Saved summary of the status of every repository of the catalogue.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, CancelToken, Clock, ErrorCode, EventName};
use nexora_db::queries::git as q;
use nexora_db::{Db, DbResultExt};

use crate::exec::Git;
use crate::log::Commit;
use crate::status::Status;

/// The saved status of repositories changed. Payload: [`StatusChanged`].
pub const STATUS_CHANGED: EventName = EventName::new("git.statusChanged");

/// Payload of [`STATUS_CHANGED`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusChanged {
    /// The projects whose status was read.
    pub project_ids: Vec<String>,
}

/// Files in conflict appeared in a repository. Payload: [`ConflictDetected`].
pub const CONFLICT_DETECTED: EventName = EventName::new("git.conflictDetected");

/// Payload of [`CONFLICT_DETECTED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictDetected {
    /// The project of the repository.
    pub project_id: String,
    /// Number of files in conflict.
    pub files: usize,
}

/// Number of repositories read at once.
pub const DEFAULT_REFRESH_CONCURRENCY: usize = 4;

/// Number of refreshed repositories announced per event.
const EVENT_BATCH: usize = 25;

/// Whether a repository has a working tree present on the disk.
pub(crate) fn readable(row: &q::GetStatusRepositoryRow) -> bool {
    row.kind != "bare" && row.status != "missing" && row.status != "volume_unavailable"
}

/// Reads the status of the repositories of the catalogue and saves a
/// summary of it (branch, upstream, counts) in `git_repositories`.
#[derive(Debug)]
pub struct Statuses {
    git: Arc<Git>,
    db: Arc<Db>,
    bus: Bus,
    clock: Arc<dyn Clock>,
    /// Files in conflict at the last read, by project.
    conflicts: Mutex<HashMap<String, usize>>,
}

impl Statuses {
    /// A `Statuses` that saves in `db` and announces on `bus`.
    #[must_use]
    pub fn new(git: Arc<Git>, db: Arc<Db>, bus: Bus, clock: Arc<dyn Clock>) -> Self {
        Self {
            git,
            db,
            bus,
            clock,
            conflicts: Mutex::default(),
        }
    }

    /// The git runner.
    #[must_use]
    pub fn git(&self) -> &Arc<Git> {
        &self.git
    }

    pub(crate) fn db(&self) -> &Db {
        &self.db
    }

    /// The folder of a project's repository, which must have a working
    /// tree and be present on the disk.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GIT_NOT_A_REPO`, and the database errors.
    pub fn dir(&self, project_id: &str) -> Result<String, AppError> {
        let row = self.db.read(|c| q::get_status_repository(c, project_id).db())?;
        if !readable(&row) {
            return Err(AppError::new(ErrorCode::GitNotARepo));
        }
        Ok(row.path)
    }

    /// Reads the full status of a project's repository, saves its summary,
    /// announces it and returns it.
    ///
    /// # Errors
    ///
    /// The errors of [`Statuses::dir`] and [`Git::status`].
    pub fn read(&self, project_id: &str, cancel: &CancelToken) -> Result<Status, AppError> {
        let dir = self.dir(project_id)?;
        let status = self.refresh_one(project_id, &dir, cancel)?;
        self.bus.publish(
            STATUS_CHANGED,
            StatusChanged {
                project_ids: vec![project_id.to_string()],
            },
        );
        Ok(status)
    }

    /// Reads and saves the status of every repository, `concurrency` at a
    /// time (favourites and recently opened first). One repository that
    /// fails does not stop the others: its error code is saved instead.
    /// `progress` receives the number of repositories done and the total.
    ///
    /// # Errors
    ///
    /// The errors of [`Git::detect`], `CANCELLED`, and the database errors.
    pub fn refresh_all(
        &self,
        concurrency: usize,
        cancel: &CancelToken,
        progress: &(dyn Fn(u64, u64) + Sync),
    ) -> Result<(), AppError> {
        self.git.detect(cancel)?;
        let repos = self.db.read(|c| q::list_status_repositories(c).db())?;
        let workers = if concurrency == 0 {
            DEFAULT_REFRESH_CONCURRENCY
        } else {
            concurrency
        }
        .min(repos.len().max(1));
        let total = repos.len() as u64;
        let next = AtomicUsize::new(0);
        // Repositories done, and those not announced yet.
        let done: Mutex<(u64, Vec<String>)> = Mutex::new((0, Vec::new()));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while !cancel.is_cancelled() {
                        let Some(repo) = repos.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        if let Err(e) = self.refresh_one(&repo.id, &repo.path, cancel)
                            && e.code() == ErrorCode::Cancelled
                        {
                            break;
                        }
                        let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
                        done.0 += 1;
                        done.1.push(repo.id.clone());
                        if done.1.len() >= EVENT_BATCH {
                            self.announce(std::mem::take(&mut done.1));
                        }
                        progress(done.0, total);
                    }
                });
            }
        });
        let (_, pending) = done.into_inner().unwrap_or_else(PoisonError::into_inner);
        self.announce(pending);
        if cancel.is_cancelled() {
            return Err(AppError::new(ErrorCode::Cancelled));
        }
        Ok(())
    }

    pub(crate) fn announce(&self, project_ids: Vec<String>) {
        if !project_ids.is_empty() {
            self.bus.publish(STATUS_CHANGED, StatusChanged { project_ids });
        }
    }

    /// Announces conflicts once, when they appear.
    fn announce_conflicts(&self, project_id: &str, files: usize) {
        let before = self
            .conflicts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(project_id.to_string(), files)
            .unwrap_or(0);
        if before == 0 && files > 0 {
            self.bus.publish(
                CONFLICT_DETECTED,
                ConflictDetected {
                    project_id: project_id.to_string(),
                    files,
                },
            );
        }
    }

    /// Reads the status of the repository at `path` and saves its summary,
    /// or its error code.
    pub(crate) fn refresh_one(
        &self,
        project_id: &str,
        path: &str,
        cancel: &CancelToken,
    ) -> Result<Status, AppError> {
        let now = unix_millis(self.clock.now());
        let status = match self.git.status(path, cancel) {
            Ok(status) => status,
            Err(e) => {
                if e.code() != ErrorCode::Cancelled {
                    tracing::debug!(project = project_id, error = %e, "cannot read the status");
                    let params = q::SetGitStatusErrorParams {
                        status_error: Some(e.code().as_str().to_string()),
                        status_checked_at: Some(now),
                        project_id: project_id.to_string(),
                    };
                    if let Err(werr) = self.db.write(|tx| q::set_git_status_error(tx, &params).db()) {
                        tracing::warn!(error = %werr, "cannot save a status error");
                    }
                }
                return Err(e);
            }
        };
        // The last commit is read again only when HEAD moved.
        let stale = self
            .db
            .read(|c| q::get_last_commit(c, project_id).db())
            .map_or(true, |row| {
                row.last_commit_at.is_none()
                    || row.head_commit.as_deref().unwrap_or_default() != status.head.commit
            });
        let last: Option<Commit> = if stale && !status.head.unborn {
            self.git.last_commit(path, cancel).unwrap_or_else(|e| {
                tracing::debug!(project = project_id, error = %e, "cannot read the last commit");
                None
            })
        } else {
            None
        };
        let summary = summary_params(project_id, &status, now);
        self.db.write(|tx| {
            q::update_git_status(tx, &summary).db()?;
            let last = match (&last, status.head.unborn) {
                (Some(c), _) => Some(q::SetLastCommitParams {
                    last_commit_at: Some(c.author_time.saturating_mul(1000)),
                    last_commit_subject: Some(c.subject.clone()),
                    last_commit_author: Some(c.author_name.clone()),
                    project_id: project_id.to_string(),
                }),
                (None, true) => Some(q::SetLastCommitParams {
                    project_id: project_id.to_string(),
                    ..Default::default()
                }),
                (None, false) => None,
            };
            if let Some(params) = last {
                q::set_last_commit(tx, &params).db()?;
            }
            Ok(())
        })?;
        self.announce_conflicts(project_id, status.counts().conflicts);
        Ok(status)
    }
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn summary_params(project_id: &str, s: &Status, now: i64) -> q::UpdateGitStatusParams {
    let c = s.counts();
    let some = |v: &str| (!v.is_empty()).then(|| v.to_string());
    q::UpdateGitStatusParams {
        head_branch: some(&s.head.branch),
        head_commit: some(&s.head.commit),
        is_detached: i64::from(s.head.detached),
        is_unborn: i64::from(s.head.unborn),
        upstream: some(&s.upstream),
        ahead: s.ahead_behind.map(|ab| i64::from(ab.ahead)),
        behind: s.ahead_behind.map(|ab| i64::from(ab.behind)),
        staged_count: count(c.staged),
        unstaged_count: count(c.unstaged),
        untracked_count: count(c.untracked),
        conflict_count: count(c.conflicts),
        checked_at: Some(now),
        project_id: project_id.to_string(),
    }
}
