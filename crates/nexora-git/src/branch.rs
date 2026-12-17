//! Local and remote branches.

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::{Command, Git, OpKind};
use crate::log::is_hash;
use crate::refs::validate_ref;

/// A local or remote branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branch {
    /// `main`, `origin/main`.
    pub name: String,
    /// A remote-tracking branch.
    pub remote: bool,
    /// Checked out.
    pub current: bool,
    /// Commit it points to.
    pub commit: String,
    /// Tracked branch (`origin/main`); empty when none.
    pub upstream: String,
    /// The upstream branch was deleted.
    pub upstream_gone: bool,
    /// Commits ahead of and behind the upstream, when it exists.
    pub ahead_behind: Option<crate::AheadBehind>,
    /// Committer date of the last commit, in seconds since the Unix epoch.
    pub date: i64,
    /// Author of the last commit.
    pub author: String,
    /// Subject of the last commit.
    pub subject: String,
}

const SEP: char = '\u{1f}';
const BRANCH_FORMAT: &str = "--format=%(refname)\u{1f}%(objectname)\u{1f}%(upstream:short)\u{1f}\
%(upstream:track,nobracket)\u{1f}%(committerdate:unix)\u{1f}%(authorname)\u{1f}%(HEAD)\u{1f}%(subject)";

/// Reads the lines of [`BRANCH_FORMAT`]; `refs/remotes/*/HEAD` is skipped.
#[must_use]
pub fn parse_branches(out: &str) -> Vec<Branch> {
    let mut list = Vec::new();
    for line in out.lines() {
        let f: Vec<&str> = line.trim_end_matches('\r').splitn(8, SEP).collect();
        let [refname, commit, upstream, track, date, author, head, subject] = f[..] else {
            continue;
        };
        let (name, remote) = if let Some(n) = refname.strip_prefix("refs/heads/") {
            (n, false)
        } else if let Some(n) = refname.strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue;
            }
            (n, true)
        } else {
            continue;
        };
        let mut b = Branch {
            name: name.to_string(),
            remote,
            current: head == "*",
            commit: commit.to_string(),
            upstream: upstream.to_string(),
            date: date.parse().unwrap_or(0),
            author: author.to_string(),
            subject: subject.to_string(),
            ..Branch::default()
        };
        if track == "gone" {
            b.upstream_gone = true;
        } else if !b.upstream.is_empty() {
            let mut ab = crate::AheadBehind::default();
            for part in track.split(", ") {
                if let Some(n) = part.strip_prefix("ahead ") {
                    ab.ahead = n.parse().unwrap_or(0);
                }
                if let Some(n) = part.strip_prefix("behind ") {
                    ab.behind = n.parse().unwrap_or(0);
                }
            }
            b.ahead_behind = Some(ab);
        }
        list.push(b);
    }
    list
}

/// The local branch of a remote branch (`origin/feature` → `feature`).
fn split_remote(remote_branch: &str) -> Result<(&str, &str), AppError> {
    validate_ref(remote_branch)?;
    match remote_branch.split_once('/') {
        Some((remote, branch)) if !remote.is_empty() && !branch.is_empty() => Ok((remote, branch)),
        _ => Err(AppError::new(ErrorCode::GitRefInvalid).param("ref", remote_branch)),
    }
}

impl Git {
    /// Lists the local and remote branches, most recent first.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn branches(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<Branch>, AppError> {
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &[
                "for-each-ref",
                "--sort=-committerdate",
                BRANCH_FORMAT,
                "refs/heads",
                "refs/remotes",
            ],
        )
        .max_output(16 << 20);
        Ok(parse_branches(&self.run(&c, cancel)?.stdout_text()))
    }

    /// The commit a full reference points to (`refs/remotes/origin/main`);
    /// empty when it does not exist.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn head_of(&self, dir: &str, reference: &str, cancel: &CancelToken) -> Result<String, AppError> {
        let name = reference
            .strip_prefix("refs/")
            .ok_or_else(|| AppError::new(ErrorCode::GitRefInvalid))?;
        validate_ref(name)?;
        let c = Command::new(OpKind::Read, Some(dir), &["rev-parse", "--verify", "-q"])
            .arg(format!("{reference}^{{commit}}"))
            .exit_ok(&[1]);
        Ok(self.run(&c, cancel)?.stdout_text().trim().to_string())
    }

    fn branch_exists(&self, dir: &str, name: &str, cancel: &CancelToken) -> Result<bool, AppError> {
        let c = Command::new(OpKind::Read, Some(dir), &["rev-parse", "--verify", "-q"])
            .arg(format!("refs/heads/{name}"))
            .exit_ok(&[1]);
        Ok(!self.run(&c, cancel)?.stdout_text().trim().is_empty())
    }

    /// Checks a local branch out. Local changes follow when git can carry
    /// them, otherwise `GIT_DIRTY`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn switch(&self, dir: &str, branch: &str, cancel: &CancelToken) -> Result<(), AppError> {
        validate_ref(branch)?;
        let c = Command::new(OpKind::Write, Some(dir), &["switch", "--no-guess"]).arg(branch);
        self.write(&c, cancel).map(drop)
    }

    /// Creates a local branch that tracks a remote branch (`origin/feature`
    /// → `feature`) and checks it out; when the local branch exists, it is
    /// checked out instead. Returns the local branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn switch_remote(
        &self,
        dir: &str,
        remote_branch: &str,
        cancel: &CancelToken,
    ) -> Result<String, AppError> {
        let (_, local) = split_remote(remote_branch)?;
        if self.branch_exists(dir, local, cancel)? {
            self.switch(dir, local, cancel)?;
        } else {
            let c = Command::new(OpKind::Write, Some(dir), &["switch", "--create"])
                .arg(local)
                .arg("--track")
                .arg(format!("refs/remotes/{remote_branch}"));
            self.write(&c, cancel)?;
        }
        Ok(local.to_string())
    }

    /// Creates a branch at `start` (empty: `HEAD`), and checks it out when
    /// `checkout` is true.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_EXISTS` (`branch`), and the `GIT_*`
    /// codes.
    pub fn create_branch(
        &self,
        dir: &str,
        name: &str,
        start: &str,
        checkout: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(name)?;
        if !start.is_empty() && !is_hash(start) {
            validate_ref(start)?;
        }
        if self.branch_exists(dir, name, cancel)? {
            return Err(AppError::new(ErrorCode::GitBranchExists).param("branch", name));
        }
        let mut c = if checkout {
            Command::new(OpKind::Write, Some(dir), &["switch", "--no-track", "--create"])
        } else {
            Command::new(OpKind::Write, Some(dir), &["branch", "--no-track"])
        }
        .arg(name);
        if !start.is_empty() {
            c = c.arg(start);
        }
        self.write(&c, cancel).map(drop)
    }

    /// Counts the commits of a local branch found on no other branch,
    /// remote branch or tag: they would be lost with the branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn unmerged_commits(&self, dir: &str, name: &str, cancel: &CancelToken) -> Result<u32, AppError> {
        validate_ref(name)?;
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--count"])
            .arg(format!("refs/heads/{name}"))
            .arg("--not")
            .arg(format!("--exclude={name}"))
            .arg("--branches")
            .arg("--remotes")
            .arg("--tags");
        let out = self.run(&c, cancel)?.stdout_text();
        out.trim().parse().map_err(AppError::internal)
    }

    /// Deletes a local branch. Without `force`, a branch with commits
    /// found nowhere else is kept: `GIT_BRANCH_NOT_MERGED` tells how many.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_NOT_MERGED` (`branch`, `commits`),
    /// and the `GIT_*` codes.
    pub fn delete_branch(
        &self,
        dir: &str,
        name: &str,
        force: bool,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(name)?;
        if !force {
            let n = self.unmerged_commits(dir, name, cancel)?;
            if n > 0 {
                return Err(AppError::new(ErrorCode::GitBranchNotMerged)
                    .param("branch", name)
                    .param("commits", n.to_string()));
            }
        }
        let c = Command::new(OpKind::Write, Some(dir), &["branch", "-D"]).arg(name);
        self.write(&c, cancel).map(drop)
    }

    /// Deletes a branch on its remote (`origin/feature`).
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, and the `GIT_*` codes.
    pub fn delete_remote_branch(
        &self,
        dir: &str,
        remote_branch: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let (remote, branch) = split_remote(remote_branch)?;
        validate_ref(remote)?;
        let c = Command::new(OpKind::Network, Some(dir), &["push"])
            .arg(remote)
            .arg("--delete")
            .arg(format!("refs/heads/{branch}"));
        self.write(&c, cancel).map(drop)
    }

    /// Renames a local branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_BRANCH_EXISTS` (`branch`), and the `GIT_*`
    /// codes.
    pub fn rename_branch(
        &self,
        dir: &str,
        from: &str,
        to: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(from)?;
        validate_ref(to)?;
        if from == to {
            return Ok(());
        }
        if self.branch_exists(dir, to, cancel)? {
            return Err(AppError::new(ErrorCode::GitBranchExists).param("branch", to));
        }
        let c = Command::new(OpKind::Write, Some(dir), &["branch", "-m"])
            .arg(from)
            .arg(to);
        self.write(&c, cancel).map(drop)
    }
}
