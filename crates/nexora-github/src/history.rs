//! The commits of a repository as GitHub has them: the history of a branch
//! by pages, a commit with its files, and what separates two branches, tags
//! or commits.

use nexora_core::AppError;
use serde::Deserialize;

use crate::client::{Client, Priority, TTL_BRANCH, TTL_REPOSITORY};
use crate::code::valid_sha;
use crate::pulls::{PullCommit, PullFile, bad, valid_branch};
use crate::repos::repo_path;
use crate::wire;

/// Commits of a page.
pub const COMMIT_PAGE: usize = 100;
/// Files GitHub sends with a commit or a comparison: above, some are
/// missing.
const MAX_FILES: usize = 300;

/// A page of the history of a branch, most recent first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommitPage {
    /// The commits.
    pub commits: Vec<PullCommit>,
    /// There are older ones.
    pub more: bool,
}

/// Lines changed by a commit.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CommitStats {
    /// Added.
    #[serde(default)]
    pub additions: u32,
    /// Removed.
    #[serde(default)]
    pub deletions: u32,
}

/// A commit with its files.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct CommitFiles {
    /// The commit.
    #[serde(flatten)]
    pub commit: PullCommit,
    /// The lines it changes.
    #[serde(default)]
    pub stats: CommitStats,
    /// The files it changes, with their diff when GitHub gives it.
    #[serde(default)]
    pub files: Vec<PullFile>,
}

/// What separates two branches, tags or commits.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Range {
    /// Commits of the second missing from the first.
    #[serde(default)]
    pub ahead_by: u32,
    /// Commits of the first missing from the second.
    #[serde(default)]
    pub behind_by: u32,
    /// The commits of the second missing from the first, oldest first (250
    /// at most).
    #[serde(default)]
    pub commits: Vec<PullCommit>,
    /// The files that change, with their diff when GitHub gives it.
    #[serde(default)]
    pub files: Vec<PullFile>,
}

/// Whether GitHub left files out of a list.
#[must_use]
pub fn files_cut(files: &[PullFile]) -> bool {
    files.len() >= MAX_FILES
}

impl Client {
    /// A page (from 1) of the history of `branch`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn branch_commits(
        &self,
        owner: &str,
        name: &str,
        branch: &str,
        page: usize,
        force: bool,
    ) -> Result<CommitPage, AppError> {
        let path = repo_path(owner, name)?;
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let path = format!(
            "{path}/commits?per_page={COMMIT_PAGE}&page={}&sha={}",
            page.max(1),
            wire::form_value(branch)
        );
        let (commits, _): (Vec<PullCommit>, _) = self.get(Priority::View, &path, TTL_BRANCH, force)?;
        Ok(CommitPage {
            more: commits.len() >= COMMIT_PAGE,
            commits,
        })
    }

    /// The commit `sha` with its files.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn commit_with_files(&self, owner: &str, name: &str, sha: &str) -> Result<CommitFiles, AppError> {
        let path = format!("{}/commits/{}", repo_path(owner, name)?, valid_sha(sha)?);
        self.get(Priority::User, &path, TTL_REPOSITORY, false)
            .map(|(c, _)| c)
    }

    /// What `head` has that `base` has not: branches, tags or commits.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn compare_refs(&self, owner: &str, name: &str, base: &str, head: &str) -> Result<Range, AppError> {
        let path = repo_path(owner, name)?;
        if !valid_branch(base) || !valid_branch(head) {
            return Err(bad("branch"));
        }
        let path = format!(
            "{path}/compare/{}...{}",
            wire::path_segment(base),
            wire::path_segment(head)
        );
        self.get(Priority::User, &path, TTL_BRANCH, false).map(|(c, _)| c)
    }
}
