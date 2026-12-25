//! Daily operations: stage, unstage, discard, commit, fetch, pull, push.

use std::path::Path;

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind, Progress};
use crate::paths::{MAX_PATHS, check_paths, check_relative, repo_file};
use crate::refs::validate_ref;

/// Most bytes of a commit or stash message.
pub const MAX_MESSAGE: usize = 64 << 10;

/// How `pull` joins the remote commits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PullStrategy {
    /// Only when the local branch has nothing new (`--ff-only`).
    #[default]
    FastForward,
    /// Replays the local commits on the remote ones.
    Rebase,
    /// A merge commit when needed.
    Merge,
}

impl PullStrategy {
    /// The value of the `git.pullStrategy` setting.
    #[must_use]
    pub fn from_setting(value: &str) -> Self {
        match value {
            "rebase" => Self::Rebase,
            "merge" => Self::Merge,
            _ => Self::FastForward,
        }
    }
}

/// How to push the current branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushOptions {
    /// Publishes the branch to `remote` under the same name and makes it
    /// the upstream.
    pub set_upstream: bool,
    /// The remote of `set_upstream` (empty: `origin`).
    pub remote: String,
    /// Replaces the remote branch only if it is still where it was last
    /// fetched.
    pub force_with_lease: bool,
    /// Also pushes the annotated tags of the pushed commits.
    pub tags: bool,
}

pub(crate) fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

impl Git {
    /// Adds the changes of `paths` to the index (new and deleted files
    /// included). Paths are literal.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_INVALID`, and the `GIT_*` codes.
    pub fn stage(&self, dir: &str, paths: &[String], cancel: &CancelToken) -> Result<(), AppError> {
        check_paths(paths)?;
        let c = Command::new(OpKind::Write, Some(dir), &["add", "-A"]).pathspec_stdin(paths);
        self.write(&c, cancel).map(drop)
    }

    /// Adds every change, untracked files included.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn stage_all(&self, dir: &str, cancel: &CancelToken) -> Result<(), AppError> {
        self.write(&Command::new(OpKind::Write, Some(dir), &["add", "-A"]), cancel)
            .map(drop)
    }

    /// Whether the repository has a commit.
    pub(crate) fn has_head(&self, dir: &str, cancel: &CancelToken) -> Result<bool, AppError> {
        let c = Command::new(OpKind::Read, Some(dir), &["rev-parse", "--verify", "-q", "HEAD"]).exit_ok(&[1]);
        Ok(!self.run(&c, cancel)?.stdout_text().trim().is_empty())
    }

    /// Removes the changes of `paths` from the index; the working tree
    /// keeps them.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_INVALID`, and the `GIT_*` codes.
    pub fn unstage(&self, dir: &str, paths: &[String], cancel: &CancelToken) -> Result<(), AppError> {
        check_paths(paths)?;
        let c = if self.has_head(dir, cancel)? {
            Command::new(OpKind::Write, Some(dir), &["restore", "--staged"]).pathspec_stdin(paths)
        } else {
            // No commit to restore from: the files leave the index.
            Command::new(OpKind::Write, Some(dir), &["rm", "--cached", "-r", "-q"]).paths(paths)
        };
        self.write(&c, cancel).map(drop)
    }

    /// Records the staged changes and returns the new commit. The message
    /// goes through the standard input, never the command line; hooks run
    /// and signing follows the user's configuration.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`message`), and the `GIT_*` codes
    /// (`GIT_NOTHING_TO_COMMIT`, `GIT_IDENTITY_MISSING`…).
    pub fn commit(
        &self,
        dir: &str,
        message: &str,
        amend: bool,
        cancel: &CancelToken,
    ) -> Result<String, AppError> {
        if message.trim().is_empty() || message.len() > MAX_MESSAGE || message.contains('\0') {
            return Err(invalid("message"));
        }
        let mut c = Command::new(OpKind::Write, Some(dir), &["commit", "-F", "-"]).stdin(message);
        if amend {
            c = c.arg("--amend");
        }
        self.write(&c, cancel)?;
        let head = self.run(
            &Command::new(OpKind::Read, Some(dir), &["rev-parse", "HEAD"]),
            cancel,
        )?;
        Ok(head.stdout_text().trim().to_string())
    }

    /// Throws away the unstaged changes of `tracked` paths and moves the
    /// `untracked` ones to the recycle bin. Without a recycle bin,
    /// untracked files are deleted only when `permanent` is true (the user
    /// was told). The repository itself is never removed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_INVALID`, `TRASH_FAILED` (`path`),
    /// `CANCELLED` (the user refused a permanent deletion), and the
    /// `GIT_*` codes.
    pub fn discard(
        &self,
        dir: &str,
        tracked: &[String],
        untracked: &[String],
        permanent: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        if !tracked.is_empty() {
            check_paths(tracked)?;
            let c =
                Command::new(OpKind::Write, Some(dir), &["restore", "--worktree"]).pathspec_stdin(tracked);
            self.write(&c, cancel)?;
        }
        if untracked.len() > MAX_PATHS {
            return Err(invalid("paths"));
        }
        let root = repo_root(dir)?;
        for rel in untracked {
            check_relative(rel)?;
            if rel.trim_matches(['/', '\\', '.']).is_empty() {
                return Err(AppError::new(ErrorCode::PathInvalid));
            }
            let full = repo_file(dir, rel)?;
            if full == root {
                return Err(AppError::new(ErrorCode::PathInvalid));
            }
            match (self.trash)(&full) {
                Ok(()) => {}
                Err(e) if e.code() == ErrorCode::UnsupportedPlatform && permanent => {
                    remove(&full).map_err(|e| {
                        AppError::new(ErrorCode::TrashFailed)
                            .param("path", rel.as_str())
                            .with_cause(e)
                    })?;
                }
                Err(e) if e.code() == ErrorCode::Cancelled => return Err(e),
                Err(e) => {
                    return Err(AppError::new(ErrorCode::TrashFailed)
                        .param("path", rel.as_str())
                        .with_cause(e));
                }
            }
        }
        Ok(())
    }

    /// Downloads the commits of a remote (empty: every remote) and removes
    /// the remote branches deleted there.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn fetch(
        &self,
        dir: &str,
        remote: &str,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let mut c =
            Command::new(OpKind::Network, Some(dir), &["fetch", "--prune", "--progress"]).progress(progress);
        if remote.is_empty() {
            c = c.arg("--all");
        } else {
            validate_ref(remote)?;
            c = c.arg(remote);
        }
        self.write(&c, cancel).map(drop)
    }

    /// Downloads the commits of every remote without being asked: no hook
    /// and no program named by the repository runs, submodules are left
    /// alone.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn fetch_in_background(&self, dir: &str, cancel: &CancelToken) -> Result<(), AppError> {
        let c = Command::new(
            OpKind::Network,
            Some(dir),
            &["fetch", "--prune", "--no-recurse-submodules", "--all"],
        )
        .background();
        self.write(&c, cancel).map(drop)
    }

    /// Fetches the upstream branch and joins it. With `autostash`, local
    /// changes are put aside and restored afterwards.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes (`GIT_DIRTY`, `GIT_DIVERGED`, `GIT_CONFLICT`…).
    pub fn pull(
        &self,
        dir: &str,
        strategy: PullStrategy,
        autostash: bool,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let mut c = Command::new(OpKind::Network, Some(dir), &["pull", "--progress"]).progress(progress);
        c = match strategy {
            PullStrategy::Rebase => c.arg("--rebase"),
            PullStrategy::Merge => c.arg("--no-rebase").arg("--no-edit"),
            PullStrategy::FastForward => c.arg("--ff-only"),
        };
        if autostash {
            c = c.arg("--autostash");
        }
        self.write(&c, cancel).map(drop)
    }

    /// Sends the current branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID` (remote), and the `GIT_*` codes
    /// (`GIT_NON_FAST_FORWARD`, `GIT_NO_UPSTREAM`…).
    pub fn push(
        &self,
        dir: &str,
        o: &PushOptions,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let mut c = Command::new(OpKind::Network, Some(dir), &["push", "--progress"]).progress(progress);
        if o.force_with_lease {
            c = c.arg("--force-with-lease");
        }
        if o.tags {
            c = c.arg("--follow-tags");
        }
        if o.set_upstream {
            let remote = if o.remote.is_empty() { "origin" } else { &o.remote };
            validate_ref(remote)?;
            c = c.arg("--set-upstream").arg(remote).arg("HEAD");
        }
        self.write(&c, cancel).map(drop)
    }
}

/// The repository folder, resolved like the files it holds.
fn repo_root(dir: &str) -> Result<std::path::PathBuf, AppError> {
    let guard = nexora_core::pathguard::Guard::new(&[dir])?;
    Ok(guard.roots().first().cloned().unwrap_or_default())
}

fn remove(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}
