//! The actions of a GitHub Desktop-like client: clone, init, remotes, undo
//! the last commit, cherry-pick, revert, tags, merge, rebase, conflicts,
//! branch comparison, `.gitignore`.

use nexora_core::{AppError, CancelToken, ErrorCode, pathguard};
use std::path::PathBuf;

use crate::exec::{Command, Git, OpKind, Progress};
use crate::log::{Commit, LOG_FORMAT, is_hash};
use crate::ops::MAX_MESSAGE;
use crate::patch::{FileDiff, parse_patch};
use crate::paths::check_relative;
use crate::refs::validate_ref;
use crate::repo::Operation;

/// Most bytes of a comparison diff.
const MAX_COMPARE_DIFF: usize = 64 << 20;
/// Most commits listed by a comparison.
const MAX_COMPARE_COMMITS: usize = 100;

/// The SSH `user@host:path` form.
fn is_scp_url(s: &str) -> bool {
    let Some((user, rest)) = s.split_once('@') else {
        return false;
    };
    let Some((host, path)) = rest.split_once(':') else {
        return false;
    };
    let all = |part: &str, extra: &[u8]| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
    };
    all(user, b"._-") && all(host, b".-") && all(path, b"._~/-")
}

/// What [`Git::reset_to`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetMode {
    /// The changes of the commits removed stay in the working tree.
    Mixed,
    /// Every change is given up.
    Hard,
}

/// What a reset removes from the current branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResetPlan {
    /// Commits removed.
    pub commits: u64,
    /// Those of them already on a remote: the next push must force.
    pub pushed: u64,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// Accepts the network URLs a clone may use: `https://` and `ssh://`
/// URLs, and the SSH `user@host:path` form. Local paths, `file:`, `ext::`
/// transports and anything starting with `-` are refused.
///
/// # Errors
///
/// `INVALID_ARGUMENT`.
pub fn validate_clone_url(raw: &str) -> Result<(), AppError> {
    if raw.len() > 2048 || raw.starts_with('-') || raw.contains([' ', '\t', '\r', '\n', '\0']) {
        return Err(invalid("url"));
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("ssh://") || is_scp_url(raw) {
        return Ok(());
    }
    Err(invalid("url"))
}

/// Largest `.gitignore` read or written.
pub const MAX_GITIGNORE: u64 = 1024 * 1024;

/// Checks the name of a folder to create.
fn valid_folder_name(name: &str) -> Result<(), AppError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 255
        || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || name.starts_with('-')
        || name.trim() != name
    {
        return Err(invalid("name"));
    }
    Ok(())
}

/// `parent/name`, which must not exist yet; `parent` must.
fn new_folder(parent: &str, name: &str) -> Result<PathBuf, AppError> {
    valid_folder_name(name)?;
    let clean = pathguard::clean(parent)?;
    if !clean.is_dir() {
        return Err(AppError::new(ErrorCode::PathNotFound).param("path", parent));
    }
    let dir = clean.join(name);
    if dir.symlink_metadata().is_ok() {
        return Err(AppError::new(ErrorCode::Conflict).param("path", dir.to_string_lossy()));
    }
    Ok(dir)
}

/// What a branch has that another one has not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchComparison {
    /// Commits of `head` missing from `base`.
    pub ahead: u32,
    /// Commits of `base` missing from `head`.
    pub behind: u32,
    /// Commits of `head` not in `base`, 100 at most.
    pub commits: Vec<Commit>,
    /// Commits of `base` not in `head`, 100 at most.
    pub base_commits: Vec<Commit>,
    /// Files changed between the merge base and `head`.
    pub changed_files: u32,
    /// Lines added (binary files count none).
    pub additions: u32,
    /// Lines removed.
    pub deletions: u32,
    /// Files changed between the merge base and `head` (no lines when the
    /// diff is very large).
    pub files: Vec<FileDiff>,
}

/// The side kept when a conflict is resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The current branch.
    Ours,
    /// The branch being merged or applied.
    Theirs,
}

/// Files, lines added and lines removed in the output of `diff --numstat`
/// (a binary file counts as a file, without lines).
fn numstat(out: &str) -> (u32, u32, u32) {
    out.lines()
        .filter(|l| !l.trim().is_empty())
        .fold((0, 0, 0), |(f, a, d), line| {
            let mut parts = line.split('\t');
            let added = parts.next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
            let removed = parts.next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
            (f + 1, a.saturating_add(added), d.saturating_add(removed))
        })
}

impl Git {
    /// Clones `url` into `parent/name` and returns the folder.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_NOT_FOUND`, `CONFLICT` (the folder exists),
    /// and the `GIT_*` codes.
    pub fn clone_repository(
        &self,
        url: &str,
        parent: &str,
        name: &str,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<PathBuf, AppError> {
        validate_clone_url(url)?;
        self.clone_checked(url, parent, name, progress, cancel)
    }

    /// Clones a URL already checked (tests clone local paths).
    pub(crate) fn clone_checked(
        &self,
        url: &str,
        parent: &str,
        name: &str,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<PathBuf, AppError> {
        let dir = new_folder(parent, name)?;
        let parent_dir = dir
            .parent()
            .map_or_else(String::new, |p| p.to_string_lossy().into_owned());
        let c = Command::new(OpKind::Network, Some(&parent_dir), &["clone", "--progress", "--"])
            .arg(url)
            .arg(name)
            .progress(progress);
        if let Err(e) = self.run(&c, cancel) {
            // A failed clone may leave an empty folder behind.
            if std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_none()) {
                let _ = std::fs::remove_dir(&dir);
            }
            return Err(e);
        }
        Ok(dir)
    }

    /// Creates `parent/name` and an empty repository in it, on `branch`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`, `GIT_*`.
    pub fn init(
        &self,
        parent: &str,
        name: &str,
        branch: &str,
        cancel: &CancelToken,
    ) -> Result<PathBuf, AppError> {
        validate_ref(branch)?;
        let dir = new_folder(parent, name)?;
        std::fs::create_dir(&dir).map_err(|e| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", dir.to_string_lossy())
                .with_cause(e)
        })?;
        let path = dir.to_string_lossy().into_owned();
        let c = Command::new(OpKind::Write, Some(&path), &["init"]).arg(format!("--initial-branch={branch}"));
        self.write(&c, cancel)?;
        Ok(dir)
    }

    /// Makes an existing folder without Git a repository, on `branch`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `PATH_*`, `CONFLICT` (it already has a
    /// repository), `GIT_*`.
    pub fn init_existing(&self, dir: &str, branch: &str, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(branch)?;
        let clean = pathguard::clean(dir)?;
        if !clean.is_dir() {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", clean.to_string_lossy()));
        }
        if clean.join(".git").exists() {
            return Err(AppError::new(ErrorCode::Conflict).param("path", clean.to_string_lossy()));
        }
        let path = clean.to_string_lossy().into_owned();
        let c = Command::new(OpKind::Write, Some(&path), &["init"]).arg(format!("--initial-branch={branch}"));
        self.write(&c, cancel).map(drop)
    }

    /// Adds a remote.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub fn add_remote(&self, dir: &str, name: &str, url: &str, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(name)?;
        validate_clone_url(url)?;
        let c = Command::new(OpKind::Write, Some(dir), &["remote", "add"])
            .arg(name)
            .arg(url);
        self.write(&c, cancel).map(drop)
    }

    /// Changes the URL of a remote.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub fn set_remote_url(
        &self,
        dir: &str,
        name: &str,
        url: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(name)?;
        validate_clone_url(url)?;
        let c = Command::new(OpKind::Write, Some(dir), &["remote", "set-url"])
            .arg(name)
            .arg(url);
        self.write(&c, cancel).map(drop)
    }

    /// Renames a remote.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn rename_remote(
        &self,
        dir: &str,
        from: &str,
        to: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(from)?;
        validate_ref(to)?;
        let c = Command::new(OpKind::Write, Some(dir), &["remote", "rename"])
            .arg(from)
            .arg(to);
        self.write(&c, cancel).map(drop)
    }

    /// Removes the last commit and keeps its changes staged. A commit
    /// already on a remote branch is kept (`GIT_COMMIT_PUSHED`).
    ///
    /// # Errors
    ///
    /// `GIT_COMMIT_PUSHED`, `GIT_*`.
    pub fn undo_last_commit(&self, dir: &str, cancel: &CancelToken) -> Result<(), AppError> {
        let c = Command::new(OpKind::Read, Some(dir), &["branch", "-r", "--contains", "HEAD"]);
        if !self.run(&c, cancel)?.stdout_text().trim().is_empty() {
            return Err(AppError::new(ErrorCode::GitCommitPushed));
        }
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["rev-parse", "--verify", "-q", "HEAD~1"],
        )
        .exit_ok(&[1, 128]);
        let c = if self.run(&c, cancel)?.stdout_text().trim().is_empty() {
            // The first commit: the branch becomes unborn again.
            Command::new(OpKind::Write, Some(dir), &["update-ref", "-d", "HEAD"])
        } else {
            Command::new(OpKind::Write, Some(dir), &["reset", "--soft", "HEAD~1"])
        };
        self.write(&c, cancel).map(drop)
    }

    /// Applies a commit on the current branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_CONFLICT`, `GIT_*`.
    pub fn cherry_pick(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<(), AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let c = Command::new(OpKind::Write, Some(dir), &["cherry-pick"])
            .arg(hash)
            .editor();
        self.write(&c, cancel).map(drop)
    }

    /// Creates a commit that undoes another one.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_CONFLICT`, `GIT_*`.
    pub fn revert(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<(), AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let c = Command::new(OpKind::Write, Some(dir), &["revert", "--no-edit"]).arg(hash);
        self.write(&c, cancel).map(drop)
    }

    /// What a reset of the current branch to `hash` removes from it: the
    /// commits after `hash`, and how many of them are on a remote.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`commit`) when `hash` is not a commit of the
    /// current branch, `GIT_*`.
    pub fn reset_plan(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<ResetPlan, AppError> {
        self.check_ancestor(dir, hash, cancel)?;
        let count = |extra: &[&str]| -> Result<u64, AppError> {
            let mut c =
                Command::new(OpKind::Read, Some(dir), &["rev-list", "--count"]).arg(format!("{hash}..HEAD"));
            for a in extra {
                c = c.arg(*a);
            }
            Ok(self.run(&c, cancel)?.stdout_text().trim().parse().unwrap_or(0))
        };
        let commits = count(&[])?;
        let local = count(&["--not", "--remotes"])?;
        Ok(ResetPlan {
            commits,
            pushed: commits.saturating_sub(local),
        })
    }

    /// Moves the current branch back to `hash`, a commit of it. `Mixed`
    /// keeps the changes of the commits removed in the working tree;
    /// `Hard` gives them up, with every uncommitted change.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn reset_to(
        &self,
        dir: &str,
        hash: &str,
        mode: ResetMode,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        self.check_ancestor(dir, hash, cancel)?;
        let flag = match mode {
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
        };
        let c = Command::new(OpKind::Write, Some(dir), &["reset", "-q", flag])
            .arg(hash)
            .arg("--");
        self.write(&c, cancel).map(drop)
    }

    /// Checks out a commit without a branch (detached HEAD).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*` (a change that the checkout would
    /// overwrite stops it).
    pub fn checkout_commit(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<(), AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let c = Command::new(OpKind::Write, Some(dir), &["switch", "--detach"]).arg(hash);
        self.write(&c, cancel).map(drop)
    }

    fn check_ancestor(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<(), AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let c = Command::new(OpKind::Read, Some(dir), &["merge-base", "--is-ancestor"])
            .arg(hash)
            .arg("HEAD")
            .exit_ok(&[1]);
        if self.run(&c, cancel)?.exit_code == 0 {
            Ok(())
        } else {
            Err(invalid("commit"))
        }
    }

    /// Deletes a local tag.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn delete_tag(&self, dir: &str, name: &str, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(name)?;
        let c = Command::new(OpKind::Write, Some(dir), &["tag", "-d"]).arg(name);
        self.write(&c, cancel).map(drop)
    }

    /// Sends a tag to `remote`, or deletes it there.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn push_tag(
        &self,
        dir: &str,
        remote: &str,
        name: &str,
        delete: bool,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(remote)?;
        validate_ref(name)?;
        let mut c = Command::new(OpKind::Network, Some(dir), &["push", "--progress"])
            .progress(progress)
            .arg(remote);
        if delete {
            c = c.arg("--delete");
        }
        self.write(&c.arg(format!("refs/tags/{name}")), cancel).map(drop)
    }

    /// Tags a commit; with a message, the tag is annotated.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `GIT_*`.
    pub fn create_tag(
        &self,
        dir: &str,
        name: &str,
        hash: &str,
        message: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(name)?;
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        if message.contains('\0') || message.len() > MAX_MESSAGE {
            return Err(invalid("message"));
        }
        let c = if message.is_empty() {
            Command::new(OpKind::Write, Some(dir), &["tag"])
        } else {
            Command::new(OpKind::Write, Some(dir), &["tag", "-a", "-m"]).arg(message)
        };
        self.write(&c.arg(name).arg(hash), cancel).map(drop)
    }

    /// Merges a branch into the current one. With `squash`, the changes are
    /// staged and the commit is left to the user.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn merge(&self, dir: &str, branch: &str, squash: bool, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(branch)?;
        let c = if squash {
            Command::new(OpKind::Write, Some(dir), &["merge", "--squash"])
        } else {
            Command::new(OpKind::Write, Some(dir), &["merge", "--no-edit"])
        };
        self.write(&c.arg(branch).editor(), cancel).map(drop)
    }

    /// Replays the current branch on another one.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn rebase(&self, dir: &str, onto: &str, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(onto)?;
        let c = Command::new(OpKind::Write, Some(dir), &["rebase"])
            .arg(onto)
            .editor();
        self.write(&c, cancel).map(drop)
    }

    /// Continues, or aborts, the operation in progress.
    ///
    /// # Errors
    ///
    /// `CONFLICT` when nothing is in progress, `GIT_CONFLICT`, `GIT_*`.
    pub fn continue_operation(&self, dir: &str, abort: bool, cancel: &CancelToken) -> Result<(), AppError> {
        let command = match self.read_state(dir, cancel)?.operation {
            Operation::Merge => "merge",
            Operation::Rebase => "rebase",
            Operation::CherryPick => "cherry-pick",
            Operation::Revert => "revert",
            Operation::None | Operation::Bisect => return Err(AppError::new(ErrorCode::Conflict)),
        };
        let flag = if abort { "--abort" } else { "--continue" };
        let c = Command::new(OpKind::Write, Some(dir), &[command, flag]).editor();
        self.write(&c, cancel).map(drop)
    }

    /// Keeps one side of a file in conflict and marks it resolved.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn resolve_conflict(
        &self,
        dir: &str,
        path: &str,
        side: Side,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        check_relative(path)?;
        let flag = match side {
            Side::Ours => "--ours",
            Side::Theirs => "--theirs",
        };
        self.write(
            &Command::new(OpKind::Write, Some(dir), &["checkout", flag]).paths(&[path]),
            cancel,
        )?;
        self.write(
            &Command::new(OpKind::Write, Some(dir), &["add"]).paths(&[path]),
            cancel,
        )
        .map(drop)
    }

    /// Compares `head` with `base`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn compare_branches(
        &self,
        dir: &str,
        base: &str,
        head: &str,
        cancel: &CancelToken,
    ) -> Result<BranchComparison, AppError> {
        validate_ref(base)?;
        validate_ref(head)?;
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--left-right", "--count"])
            .arg(format!("{base}...{head}"));
        let counts = self.run(&c, cancel)?.stdout_text();
        let mut out = BranchComparison::default();
        if let [behind, ahead] = counts.split_whitespace().collect::<Vec<_>>()[..] {
            out.behind = behind.parse().unwrap_or(0);
            out.ahead = ahead.parse().unwrap_or(0);
        }
        let c = Command::new(OpKind::Read, Some(dir), &["log", "-z", LOG_FORMAT])
            .arg(format!("--max-count={MAX_COMPARE_COMMITS}"))
            .arg(format!("{base}..{head}"));
        out.commits =
            crate::log::parse_log(&self.run(&c, cancel)?.stdout_text()).map_err(AppError::internal)?;
        let c = Command::new(OpKind::Read, Some(dir), &["log", "-z", LOG_FORMAT])
            .arg(format!("--max-count={MAX_COMPARE_COMMITS}"))
            .arg(format!("{head}..{base}"));
        out.base_commits =
            crate::log::parse_log(&self.run(&c, cancel)?.stdout_text()).map_err(AppError::internal)?;
        let c = Command::new(OpKind::Read, Some(dir), &["diff", "--numstat", "--no-renames"])
            .arg(format!("{base}...{head}"))
            .max_output(MAX_COMPARE_DIFF);
        (out.changed_files, out.additions, out.deletions) = numstat(&self.run(&c, cancel)?.stdout_text());
        let mut c =
            Command::new(OpKind::Read, Some(dir), crate::diff::DIFF_ARGS).max_output(MAX_COMPARE_DIFF);
        c = c.arg(format!("{base}...{head}"));
        let diff = self.run(&c, cancel)?.stdout_text();
        out.files = parse_patch(&diff);
        if diff.len() > 4 * crate::LARGE_DIFF {
            for f in &mut out.files {
                f.hunks.clear();
            }
        }
        Ok(out)
    }

    /// The `.gitignore` at the root of the repository; empty when there is
    /// none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`size`) past [`MAX_GITIGNORE`], `PATH_ACCESS_DENIED`.
    pub fn read_gitignore(&self, dir: &str) -> Result<String, AppError> {
        let path = pathguard::clean(dir)?.join(".gitignore");
        let denied = |e: std::io::Error| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", path.to_string_lossy())
                .with_cause(e)
        };
        match std::fs::metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) => return Err(denied(e)),
            Ok(m) if m.len() > MAX_GITIGNORE => {
                return Err(invalid("size"));
            }
            Ok(_) => {}
        }
        let bytes = std::fs::read(&path).map_err(denied)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Replaces the `.gitignore` at the root of the repository; an empty
    /// text removes it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`content`), `PATH_ACCESS_DENIED`, `CANCELLED`.
    pub fn write_gitignore(&self, dir: &str, content: &str, cancel: &CancelToken) -> Result<(), AppError> {
        if content.len() as u64 > MAX_GITIGNORE || content.contains('\0') {
            return Err(invalid("content"));
        }
        let _guard = self.lock_repository(dir, cancel)?;
        let path = pathguard::clean(dir)?.join(".gitignore");
        let denied = |e: std::io::Error| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", path.to_string_lossy())
                .with_cause(e)
        };
        if content.trim().is_empty() {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(denied(e)),
                _ => Ok(()),
            };
        }
        let mut data = content.to_string();
        if !data.ends_with('\n') {
            data.push('\n');
        }
        std::fs::write(&path, data).map_err(denied)
    }

    /// Adds a pattern to the `.gitignore` of the repository, once.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_ACCESS_DENIED`, `CANCELLED`.
    pub fn ignore(&self, dir: &str, pattern: &str, cancel: &CancelToken) -> Result<(), AppError> {
        let pattern = pattern.trim();
        if pattern.is_empty() || pattern.len() > 512 || pattern.contains(['\r', '\n', '\0']) {
            return Err(invalid("pattern"));
        }
        let _guard = self.lock_repository(dir, cancel)?;
        let path = pathguard::clean(dir)?.join(".gitignore");
        let denied = |e: std::io::Error| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", path.to_string_lossy())
                .with_cause(e)
        };
        let mut data = match std::fs::read_to_string(&path) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(denied(e)),
        };
        if data.lines().any(|l| l.trim() == pattern) {
            return Ok(());
        }
        if !data.is_empty() && !data.ends_with('\n') {
            data.push('\n');
        }
        data.push_str(pattern);
        data.push('\n');
        std::fs::write(&path, data).map_err(denied)
    }
}

#[cfg(test)]
mod numstat_tests {
    use super::numstat;

    #[test]
    fn the_statistics_of_a_diff_are_summed() {
        assert_eq!(numstat("3\t1\ta.rs\n-\t-\timage.png\n10\t0\tb.rs\n"), (3, 13, 1));
        assert_eq!(numstat(""), (0, 0, 0));
    }
}
