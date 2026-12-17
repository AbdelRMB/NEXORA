//! The stash.

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind};
use crate::log::is_unborn;
use crate::ops::{MAX_MESSAGE, invalid};
use crate::patch::{FileDiff, parse_patch};

/// An entry of the stash list. Index 0 is the most recent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stash {
    /// Position in the list.
    pub index: u32,
    /// Commit of the entry.
    pub commit: String,
    /// Date, in seconds since the Unix epoch.
    pub date: i64,
    /// `On main: message` or `WIP on main: …`.
    pub message: String,
}

/// Most entries listed.
pub const MAX_STASHES: u32 = 500;

/// What a stash keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StashOptions {
    /// One line; empty for the message of git.
    pub message: String,
    /// Also stashes the untracked files.
    pub untracked: bool,
    /// Stashes only the staged changes (git 2.35 or later).
    pub staged_only: bool,
}

/// Bounds a patch read on demand.
pub(crate) const MAX_DIFF: usize = 64 << 20;

fn stash_ref(index: u32) -> Result<String, AppError> {
    if index >= MAX_STASHES {
        return Err(invalid("stash"));
    }
    Ok(format!("stash@{{{index}}}"))
}

/// Reads the records of `git stash list -z`.
#[must_use]
pub fn parse_stashes(out: &str) -> Vec<Stash> {
    out.split('\0')
        .filter_map(|rec| {
            let f: Vec<&str> = rec.trim_start_matches('\n').splitn(4, '\u{1f}').collect();
            let [name, commit, date, message] = f[..] else {
                return None;
            };
            let index = name.strip_prefix("stash@{")?.strip_suffix('}')?.parse().ok()?;
            Some(Stash {
                index,
                commit: commit.to_string(),
                date: date.parse().unwrap_or(0),
                message: message.to_string(),
            })
        })
        .collect()
}

impl Git {
    /// Puts the local changes aside.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`message`), `GIT_NOTHING_TO_COMMIT` when there
    /// is nothing to keep, and the `GIT_*` codes.
    pub fn stash_push(&self, dir: &str, o: &StashOptions, cancel: &CancelToken) -> Result<(), AppError> {
        if o.message.len() > MAX_MESSAGE || o.message.contains(['\0', '\r', '\n']) {
            return Err(invalid("message"));
        }
        let mut c = Command::new(OpKind::Write, Some(dir), &["stash", "push"]);
        if o.untracked {
            c = c.arg("--include-untracked");
        }
        if o.staged_only {
            c = c.arg("--staged");
        }
        if !o.message.is_empty() {
            c = c.arg("--message").arg(o.message.as_str());
        }
        let out = self.write(&c, cancel)?;
        if out.stdout_text().contains("No local changes to save") {
            return Err(AppError::new(ErrorCode::GitNothingToCommit));
        }
        Ok(())
    }

    /// Lists the stash entries.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn stashes(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<Stash>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["stash", "list", "-z", "--format=%gd\u{1f}%H\u{1f}%ct\u{1f}%gs"],
        )
        .arg(format!("--max-count={MAX_STASHES}"));
        match self.run(&c, cancel) {
            Ok(out) => Ok(parse_stashes(&out.stdout_text())),
            Err(e) if is_unborn(&e) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Reads the changes kept in an entry (tracked files).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`stash`), and the `GIT_*` codes.
    pub fn stash_diff(&self, dir: &str, index: u32, cancel: &CancelToken) -> Result<Vec<FileDiff>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &[
                "stash",
                "show",
                "--patch",
                "--no-color",
                "--no-ext-diff",
                "-M",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ],
        )
        .arg(stash_ref(index)?)
        .max_output(MAX_DIFF);
        Ok(parse_patch(&self.run(&c, cancel)?.stdout_text()))
    }

    /// Restores an entry; `pop` also removes it when there was no conflict.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`stash`), and the `GIT_*` codes.
    pub fn stash_apply(
        &self,
        dir: &str,
        index: u32,
        pop: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let sub = if pop { "pop" } else { "apply" };
        let c = Command::new(OpKind::Write, Some(dir), &["stash", sub]).arg(stash_ref(index)?);
        self.write(&c, cancel).map(drop)
    }

    /// Deletes an entry.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`stash`), and the `GIT_*` codes.
    pub fn stash_drop(&self, dir: &str, index: u32, cancel: &CancelToken) -> Result<(), AppError> {
        let c = Command::new(OpKind::Write, Some(dir), &["stash", "drop"]).arg(stash_ref(index)?);
        self.write(&c, cancel).map(drop)
    }
}
