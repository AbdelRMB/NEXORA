//! Reorders, squashes, rewords or drops a commit of the current branch,
//! like GitHub Desktop, without an editor nor an interactive rebase: each
//! commit after the change is replayed with `git merge-tree`, written as
//! is (same author and date) with `git hash-object`, then the branch moves
//! with `git reset --keep`. A conflict, or a local change in the way,
//! leaves the repository as it was.

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::desktop::ResetPlan;
use crate::exec::{Command, Git, OpKind};
use crate::log::is_hash;
use crate::ops::MAX_MESSAGE;
use crate::version::Version;

/// `merge-tree --write-tree --merge-base` exists from this version.
pub(crate) const REWRITE_VERSION: Version = Version {
    major: 2,
    minor: 40,
    patch: 0,
};

/// A change of the history of the current branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rewrite {
    /// Swaps a commit with the next (newer) one.
    MoveUp(String),
    /// Swaps a commit with the previous (older) one.
    MoveDown(String),
    /// Joins a commit with the previous one: one commit, both messages.
    Squash(String),
    /// Gives a commit another subject; its description is kept.
    Reword(String, String),
    /// Removes a commit and its changes.
    Drop(String),
}

impl Rewrite {
    fn hash(&self) -> &str {
        match self {
            Self::MoveUp(h) | Self::MoveDown(h) | Self::Squash(h) | Self::Reword(h, _) | Self::Drop(h) => h,
        }
    }
}

/// A commit object, as `git cat-file commit` gives it.
struct Raw {
    tree: String,
    parent: String,
    author: String,
    message: String,
}

/// One commit to write: the commit, and the message it gets.
struct Step {
    hash: String,
    squash: bool,
    message: Option<String>,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

fn parse_raw(text: &str) -> Result<Raw, AppError> {
    let (head, message) = text.split_once("\n\n").unwrap_or((text, ""));
    let mut raw = Raw {
        tree: String::new(),
        parent: String::new(),
        author: String::new(),
        message: message.to_string(),
    };
    for line in head.lines() {
        if let Some(v) = line.strip_prefix("tree ") {
            raw.tree = v.to_string();
        } else if let Some(v) = line.strip_prefix("parent ") {
            if !raw.parent.is_empty() {
                return Err(invalid("merges"));
            }
            raw.parent = v.to_string();
        } else if let Some(v) = line.strip_prefix("author ") {
            raw.author = v.to_string();
        }
    }
    if raw.tree.is_empty() || raw.author.is_empty() {
        return Err(AppError::new(ErrorCode::Internal).with_cause("unexpected commit object"));
    }
    Ok(raw)
}

/// `message` with another first line.
fn with_subject(message: &str, subject: &str) -> String {
    match message.split_once('\n') {
        Some((_, rest)) => format!("{}\n{rest}", subject.trim()),
        None => subject.trim().to_string(),
    }
}

/// `first` then `second`, separated by an empty line.
fn joined(first: &str, second: &str) -> String {
    format!("{}\n\n{}", first.trim_end(), second.trim_end())
}

impl Git {
    /// How many commits a change rewrites, and how many of them are on a
    /// remote (the next push must then force).
    ///
    /// # Errors
    ///
    /// Those of [`Git::rewrite`], without the conflicts.
    pub fn rewrite_plan(
        &self,
        dir: &str,
        change: &Rewrite,
        cancel: &CancelToken,
    ) -> Result<ResetPlan, AppError> {
        let (base, list) = self.rewrite_range(dir, change, cancel)?;
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--count"])
            .arg(format!("{base}..HEAD"))
            .arg("--not")
            .arg("--remotes");
        let local: u64 = self.run(&c, cancel)?.stdout_text().trim().parse().unwrap_or(0);
        let commits = list.len() as u64;
        Ok(ResetPlan {
            commits,
            pushed: commits.saturating_sub(local),
        })
    }

    /// Changes the history of the current branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`commit`: not a commit of the branch, the first
    /// one, or nothing to swap with; `merges`: a merge in the way;
    /// `message`; `branch`: no branch checked out), `GIT_CONFLICT` when a
    /// commit cannot be replayed, `GIT_VERSION_UNSUPPORTED` before git
    /// 2.40, `GIT_*` (a local change in the way).
    pub fn rewrite(&self, dir: &str, change: &Rewrite, cancel: &CancelToken) -> Result<(), AppError> {
        let version = self.detect(cancel)?.version;
        if !version.at_least(REWRITE_VERSION) {
            return Err(AppError::new(ErrorCode::GitVersionUnsupported)
                .param("version", version.to_string())
                .param("minimum", REWRITE_VERSION.to_string()));
        }
        let (base, list) = self.rewrite_range(dir, change, cancel)?;
        let steps = steps(list, change)?;
        let committer = self
            .run(
                &Command::new(OpKind::Read, Some(dir), &["var", "GIT_COMMITTER_IDENT"]),
                cancel,
            )?
            .stdout_text()
            .trim()
            .to_string();
        // The head of the new history, and what it was made of.
        let mut head = base;
        let mut previous: Option<Raw> = None;
        for step in steps {
            let raw = self.raw(dir, &step.hash, cancel)?;
            let tree = if raw.parent == head && !step.squash {
                raw.tree.clone()
            } else {
                self.replay(dir, &raw.parent, &head, &step.hash, cancel)?
            };
            let unchanged = raw.parent == head && step.message.is_none() && !step.squash;
            let (parent, author, message) = match (&previous, step.squash) {
                (Some(prev), true) => (
                    prev.parent.clone(),
                    prev.author.clone(),
                    joined(&prev.message, &raw.message),
                ),
                _ => (
                    head.clone(),
                    raw.author.clone(),
                    step.message
                        .as_ref()
                        .map_or_else(|| raw.message.clone(), |s| with_subject(&raw.message, s)),
                ),
            };
            head = if unchanged {
                step.hash.clone()
            } else {
                self.write_commit(dir, &tree, &parent, &author, &committer, &message, cancel)?
            };
            previous = Some(Raw {
                tree,
                parent,
                author,
                message,
            });
        }
        let c = Command::new(OpKind::Write, Some(dir), &["reset", "-q", "--keep"])
            .arg(head)
            .arg("--");
        self.write(&c, cancel).map(drop)
    }

    /// The parent of the oldest commit the change touches, and the commits
    /// from it to `HEAD`, oldest first.
    fn rewrite_range(
        &self,
        dir: &str,
        change: &Rewrite,
        cancel: &CancelToken,
    ) -> Result<(String, Vec<String>), AppError> {
        let hash = change.hash();
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        if let Rewrite::Reword(_, message) = change
            && (message.trim().is_empty()
                || message.contains(['\0', '\n', '\r'])
                || message.len() > MAX_MESSAGE)
        {
            return Err(invalid("message"));
        }
        let c = Command::new(OpKind::Read, Some(dir), &["symbolic-ref", "-q", "HEAD"]).exit_ok(&[1]);
        if self.run(&c, cancel)?.stdout_text().trim().is_empty() {
            return Err(invalid("branch"));
        }
        let c = Command::new(OpKind::Read, Some(dir), &["merge-base", "--is-ancestor"])
            .arg(hash)
            .arg("HEAD")
            .exit_ok(&[1]);
        if self.run(&c, cancel)?.exit_code != 0 {
            return Err(invalid("commit"));
        }
        // Squash and move down also change the previous commit.
        let oldest = match change {
            Rewrite::Squash(_) | Rewrite::MoveDown(_) => format!("{hash}~1"),
            _ => hash.to_string(),
        };
        let c = Command::new(OpKind::Read, Some(dir), &["rev-parse", "--verify", "-q"])
            .arg(format!("{oldest}~1^{{commit}}"))
            .exit_ok(&[1]);
        let base = self.run(&c, cancel)?.stdout_text().trim().to_string();
        if base.is_empty() {
            // The first commit of the repository has no parent to replay on.
            return Err(invalid("commit"));
        }
        let range = format!("{base}..HEAD");
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--merges"]).arg(range.clone());
        if !self.run(&c, cancel)?.stdout_text().trim().is_empty() {
            return Err(invalid("merges"));
        }
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--reverse"]).arg(range);
        let list = self
            .run(&c, cancel)?
            .stdout_text()
            .lines()
            .map(str::to_string)
            .collect();
        Ok((base, list))
    }

    fn raw(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<Raw, AppError> {
        let c = Command::new(OpKind::Read, Some(dir), &["cat-file", "commit"]).arg(hash);
        parse_raw(&self.run(&c, cancel)?.stdout_text())
    }

    /// The tree of `commit` applied on `onto` (its changes since `parent`).
    fn replay(
        &self,
        dir: &str,
        parent: &str,
        onto: &str,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<String, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["merge-tree", "--write-tree", "--no-messages"],
        )
        .arg(format!("--merge-base={parent}"))
        .arg(onto)
        .arg(commit)
        .exit_ok(&[1]);
        let out = self.run(&c, cancel)?;
        if out.exit_code != 0 {
            return Err(AppError::new(ErrorCode::GitConflict)
                .param("commit", commit.chars().take(7).collect::<String>()));
        }
        let tree = out
            .stdout_text()
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        if is_hash(&tree) {
            Ok(tree)
        } else {
            Err(AppError::new(ErrorCode::Internal).with_cause("unexpected merge-tree output"))
        }
    }

    #[allow(clippy::too_many_arguments, reason = "the fields of a commit object")]
    fn write_commit(
        &self,
        dir: &str,
        tree: &str,
        parent: &str,
        author: &str,
        committer: &str,
        message: &str,
        cancel: &CancelToken,
    ) -> Result<String, AppError> {
        let mut message = message.trim_end().to_string();
        message.push('\n');
        let object =
            format!("tree {tree}\nparent {parent}\nauthor {author}\ncommitter {committer}\n\n{message}");
        let c = Command::new(
            OpKind::Write,
            Some(dir),
            &["hash-object", "-t", "commit", "-w", "--stdin"],
        )
        .stdin(object.into_bytes());
        let hash = self.write(&c, cancel)?.stdout_text().trim().to_string();
        if is_hash(&hash) {
            Ok(hash)
        } else {
            Err(AppError::new(ErrorCode::Internal).with_cause("unexpected hash-object output"))
        }
    }
}

/// The commits to write, in order, once the change is made.
fn steps(list: Vec<String>, change: &Rewrite) -> Result<Vec<Step>, AppError> {
    let mut steps: Vec<Step> = list
        .into_iter()
        .map(|hash| Step {
            hash,
            squash: false,
            message: None,
        })
        .collect();
    let at = steps
        .iter()
        .position(|s| s.hash == change.hash())
        .ok_or_else(|| invalid("commit"))?;
    match change {
        Rewrite::MoveUp(_) if at + 1 < steps.len() => steps.swap(at, at + 1),
        Rewrite::MoveDown(_) if at > 0 => steps.swap(at - 1, at),
        Rewrite::Squash(_) if at > 0 => steps[at].squash = true,
        Rewrite::Reword(_, message) => steps[at].message = Some(message.clone()),
        Rewrite::Drop(_) => {
            steps.remove(at);
        }
        _ => return Err(invalid("commit")),
    }
    Ok(steps)
}
