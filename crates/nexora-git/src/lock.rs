//! Serialised writes of each repository.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, CancelToken, ErrorCode, pathguard};

/// How often a waiting write checks its cancellation.
const CANCEL_CHECK: Duration = Duration::from_millis(50);

/// The repositories being written. Reads never take it.
#[derive(Debug, Default)]
pub(crate) struct RepoLocks {
    held: Mutex<HashSet<String>>,
    freed: Condvar,
}

/// Releases the repository when dropped.
#[derive(Debug)]
pub(crate) struct RepoGuard<'a> {
    locks: &'a RepoLocks,
    key: String,
}

impl Drop for RepoGuard<'_> {
    fn drop(&mut self) {
        self.locks
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.key);
        self.locks.freed.notify_all();
    }
}

impl RepoLocks {
    /// Waits for the other writes of `dir` (same folder, case ignored on
    /// Windows), or for `cancel`.
    pub(crate) fn lock(&self, dir: &str, cancel: &CancelToken) -> Result<RepoGuard<'_>, AppError> {
        let key = pathguard::key(Path::new(dir));
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        while held.contains(&key) {
            if cancel.is_cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            held = self
                .freed
                .wait_timeout(held, CANCEL_CHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        held.insert(key.clone());
        Ok(RepoGuard { locks: self, key })
    }
}

/// Whether another program holds the index of the repository at `dir`
/// (`.git/index.lock`). Worktrees and submodules, whose `.git` is a file,
/// are left to git itself.
pub(crate) fn index_locked(dir: &Path) -> bool {
    dir.join(".git").join("index.lock").exists()
}
