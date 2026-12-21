//! Replaying the current branch on another one, and what it would do
//! before it is done: the commits replayed, those already on a remote and,
//! with Git 2.40 or later, the first commit that would stop on a conflict.
//! The replay is tried with `git merge-tree` and objects no branch refers
//! to: neither the index, the work tree nor a reference changes.

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind};
use crate::log::{Commit, LOG_FORMAT, is_hash, parse_log};
use crate::merge::{MAX_PREVIEW_COMMITS, names};
use crate::refs::validate_ref;
use crate::repo::Operation;
use crate::rewrite::REWRITE_VERSION;
use crate::status::EntryKind;

/// Most commits tried before the rebase: each one runs git twice.
pub const MAX_TRIED_COMMITS: usize = 50;

/// Who signs the commits written to try a replay; no branch has them.
const TRIAL_IDENT: &str = "preview <preview@localhost> 0 +0000";

/// How the replay is expected to go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RebaseForecast {
    /// Git is too old, or there are too many commits to try them.
    #[default]
    Unknown,
    /// Every commit applies.
    Clean,
    /// The replay stops on a commit; what follows cannot be foreseen.
    Stops {
        /// The commit that does not apply.
        hash: String,
        /// Its files in conflict.
        files: Vec<String>,
    },
}

/// What replaying the current branch on another one would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RebasePreview {
    /// Commits replayed: those of the current branch only, without the
    /// merges nor the changes the other branch already has.
    pub replayed: u32,
    /// The newest of them, 100 at most.
    pub commits: Vec<Commit>,
    /// Merge commits of the current branch: they are not kept.
    pub merges: u32,
    /// Commits rewritten that are on a remote: the next push must force.
    pub pushed: u32,
    /// Commits of the other branch missing from the current one.
    pub incoming: u32,
    /// The newest of them, 100 at most.
    pub incoming_commits: Vec<Commit>,
    /// Tracked files have uncommitted changes.
    pub local_changes: bool,
    /// How the replay is expected to go.
    pub forecast: RebaseForecast,
}

/// What to do with the operation in progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationStep {
    /// Go on, the conflicts resolved.
    Continue,
    /// Leave the commit being replayed out (rebase only).
    Skip,
    /// Go back to the state before the operation.
    Abort,
}

impl Git {
    /// What replaying the current branch on `onto` would do. No reference
    /// nor file is changed.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn rebase_preview(
        &self,
        dir: &str,
        onto: &str,
        cancel: &CancelToken,
    ) -> Result<RebasePreview, AppError> {
        validate_ref(onto)?;
        let own = format!("{onto}..HEAD");
        let missing = format!("HEAD..{onto}");
        let count = |args: &[&str]| -> Result<u32, AppError> {
            let c = args.iter().fold(
                Command::new(OpKind::Read, Some(dir), &["rev-list", "--count"]),
                |c, a| c.arg(*a),
            );
            Ok(self.run(&c, cancel)?.stdout_text().trim().parse().unwrap_or(0))
        };
        // The commits git rebase picks, oldest first, each with its parent.
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &[
                "rev-list",
                "--reverse",
                "--topo-order",
                "--parents",
                "--no-merges",
                "--cherry-pick",
                "--right-only",
            ],
        )
        .arg(format!("{onto}...HEAD"));
        let picked = parse_picked(&self.run(&c, cancel)?.stdout_text());
        let log = |command: Command| -> Result<Vec<Commit>, AppError> {
            parse_log(&self.run(&command, cancel)?.stdout_text()).map_err(AppError::internal)
        };
        let limited = || {
            Command::new(OpKind::Read, Some(dir), &["log", "-z", LOG_FORMAT])
                .arg(format!("--max-count={MAX_PREVIEW_COMMITS}"))
        };
        let commits = log(limited()
            .arg("--topo-order")
            .arg("--no-merges")
            .arg("--cherry-pick")
            .arg("--right-only")
            .arg(format!("{onto}...HEAD")))?;
        let incoming = count(&[&missing])?;
        let rewritten = count(&[&own])?;
        let forecast = if incoming == 0 {
            RebaseForecast::Clean
        } else if picked.len() > MAX_TRIED_COMMITS || !self.detect(cancel)?.version.at_least(REWRITE_VERSION)
        {
            RebaseForecast::Unknown
        } else {
            self.try_replay(dir, onto, &picked, cancel)?
        };
        Ok(RebasePreview {
            replayed: u32::try_from(picked.len()).unwrap_or(u32::MAX),
            commits,
            merges: count(&["--merges", &own])?,
            pushed: rewritten.saturating_sub(count(&[&own, "--not", "--remotes"])?),
            incoming,
            incoming_commits: log(limited().arg(&missing))?,
            local_changes: self
                .status(dir, cancel)?
                .entries
                .iter()
                .any(|e| !matches!(e.kind, EntryKind::Untracked | EntryKind::Ignored)),
            forecast,
        })
    }

    /// Applies the commits one after the other on `onto`, in the object
    /// database only, until one of them is in conflict.
    fn try_replay(
        &self,
        dir: &str,
        onto: &str,
        picked: &[(String, Option<String>)],
        cancel: &CancelToken,
    ) -> Result<RebaseForecast, AppError> {
        let unexpected = || AppError::new(ErrorCode::Internal).with_cause("unexpected git output");
        let mut head = onto.to_string();
        for (hash, parent) in picked {
            let Some(parent) = parent else {
                // The first commit of a repository has no base to merge from.
                return Ok(RebaseForecast::Unknown);
            };
            let c = Command::new(
                OpKind::Read,
                Some(dir),
                &["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z"],
            )
            .arg(format!("--merge-base={parent}"))
            .arg(&head)
            .arg(hash)
            .exit_ok(&[1]);
            let out = self.run(&c, cancel)?;
            let mut listed = names(&out.stdout_text()).into_iter();
            let tree = listed.next().filter(|t| is_hash(t)).ok_or_else(unexpected)?;
            if out.exit_code != 0 {
                return Ok(RebaseForecast::Stops {
                    hash: hash.clone(),
                    files: listed.collect(),
                });
            }
            // The next merge needs a commit, not a tree.
            let object = format!("tree {tree}\nauthor {TRIAL_IDENT}\ncommitter {TRIAL_IDENT}\n\npreview\n");
            let c = Command::new(
                OpKind::Read,
                Some(dir),
                &["hash-object", "-t", "commit", "-w", "--stdin"],
            )
            .stdin(object.into_bytes());
            head = self.run(&c, cancel)?.stdout_text().trim().to_string();
            if !is_hash(&head) {
                return Err(unexpected());
            }
        }
        Ok(RebaseForecast::Clean)
    }

    /// Replays the current branch on another one, without its merge
    /// commits. With `autostash`, git puts the uncommitted changes aside,
    /// then back once the rebase is finished or aborted.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_DIRTY`, `GIT_CONFLICT`, `GIT_*`.
    pub fn rebase(
        &self,
        dir: &str,
        onto: &str,
        autostash: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(onto)?;
        let mut c = Command::new(OpKind::Write, Some(dir), &["rebase", "--no-rebase-merges"]).editor();
        if autostash {
            c = c.arg("--autostash");
        }
        self.write(&c.arg(onto), cancel).map(drop)
    }

    /// Continues or aborts the operation in progress, or skips the commit
    /// a rebase stopped on.
    ///
    /// # Errors
    ///
    /// `CONFLICT` when nothing is in progress, or nothing that can be
    /// skipped; `GIT_CONFLICT`, `GIT_*`.
    pub fn continue_operation(
        &self,
        dir: &str,
        step: OperationStep,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let operation = self.read_state(dir, cancel)?.operation;
        let command = match operation {
            Operation::Merge => "merge",
            Operation::Rebase => "rebase",
            Operation::CherryPick => "cherry-pick",
            Operation::Revert => "revert",
            Operation::None | Operation::Bisect => return Err(AppError::new(ErrorCode::Conflict)),
        };
        let flag = match step {
            OperationStep::Continue => "--continue",
            OperationStep::Abort => "--abort",
            OperationStep::Skip if operation == Operation::Rebase => "--skip",
            OperationStep::Skip => return Err(AppError::new(ErrorCode::Conflict)),
        };
        let c = Command::new(OpKind::Write, Some(dir), &[command, flag]).editor();
        self.write(&c, cancel).map(drop)
    }
}

/// The lines of `rev-list --parents`: a commit, and its first parent.
fn parse_picked(out: &str) -> Vec<(String, Option<String>)> {
    out.lines()
        .filter_map(|line| {
            let mut hashes = line.split_whitespace().map(str::to_string);
            Some((hashes.next()?, hashes.next()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::parse_picked;

    #[test]
    fn a_commit_comes_with_its_parent() {
        assert_eq!(
            parse_picked("a\nb a\n\n"),
            vec![("a".into(), None), ("b".into(), Some("a".into()))]
        );
    }
}
