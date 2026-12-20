//! The actions of GitHub Desktop on a project's repository: undo the last
//! commit, cherry-pick, revert, tag, merge, rebase, conflicts, comparison,
//! ignore. Each one announces its end like the other changes.

use nexora_core::AppError;
use nexora_git::{BranchComparison, Git, Side};

use super::GitService;

impl GitService {
    /// Removes the last commit; its changes stay staged. The view asks for
    /// a confirmation first.
    ///
    /// # Errors
    ///
    /// `GIT_*`.
    pub fn undo_last_commit(&self, project_id: &str) -> Result<(), AppError> {
        self.change(project_id, "commit", Git::undo_last_commit)
    }

    /// Applies a commit on the current branch.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn cherry_pick(&self, project_id: &str, hash: &str) -> Result<(), AppError> {
        self.change(project_id, "cherry-pick", |g, dir, c| g.cherry_pick(dir, hash, c))
    }

    /// Undoes a commit with a new commit.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn revert(&self, project_id: &str, hash: &str) -> Result<(), AppError> {
        self.change(project_id, "revert", |g, dir, c| g.revert(dir, hash, c))
    }

    /// What a reset of the current branch to `hash` would remove.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn reset_plan(&self, project_id: &str, hash: &str) -> Result<nexora_git::ResetPlan, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .reset_plan(&dir, hash, &nexora_core::CancelToken::new())
    }

    /// Checks out a commit, without a branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn checkout_commit(&self, project_id: &str, hash: &str) -> Result<(), AppError> {
        self.change(project_id, "checkout", |g, dir, c| {
            g.checkout_commit(dir, hash, c)
        })
    }

    /// How many commits a change of the history rewrites.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn rewrite_plan(
        &self,
        project_id: &str,
        change: &nexora_git::Rewrite,
    ) -> Result<nexora_git::ResetPlan, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .rewrite_plan(&dir, change, &nexora_core::CancelToken::new())
    }

    /// Reorders, squashes, rewords or drops a commit of the current branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_CONFLICT` (nothing changed),
    /// `GIT_VERSION_UNSUPPORTED`, `GIT_*`.
    pub fn rewrite(&self, project_id: &str, change: &nexora_git::Rewrite) -> Result<(), AppError> {
        self.change(project_id, "rewrite", |g, dir, c| g.rewrite(dir, change, c))
    }

    /// Deletes a local tag.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn delete_tag(&self, project_id: &str, name: &str) -> Result<(), AppError> {
        self.change(project_id, "tag", |g, dir, c| g.delete_tag(dir, name, c))
    }

    /// Tags a commit; annotated when `message` is not empty.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn create_tag(
        &self,
        project_id: &str,
        name: &str,
        hash: &str,
        message: &str,
    ) -> Result<(), AppError> {
        self.change(project_id, "tag", |g, dir, c| {
            g.create_tag(dir, name, hash, message, c)
        })
    }

    /// Merges `branch` into the current branch; with `squash`, its changes
    /// are only staged.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn merge(&self, project_id: &str, branch: &str, squash: bool) -> Result<(), AppError> {
        self.change(project_id, "merge", |g, dir, c| g.merge(dir, branch, squash, c))
    }

    /// Replays the current branch on `onto`.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn rebase(&self, project_id: &str, onto: &str) -> Result<(), AppError> {
        self.change(project_id, "rebase", |g, dir, c| g.rebase(dir, onto, c))
    }

    /// Continues the operation in progress, or aborts it.
    ///
    /// # Errors
    ///
    /// `GIT_CONFLICT`, `GIT_*`.
    pub fn continue_operation(&self, project_id: &str, abort: bool) -> Result<(), AppError> {
        self.change(project_id, "operation", |g, dir, c| {
            g.continue_operation(dir, abort, c)
        })
    }

    /// Resolves a conflict with one side, then stages the file.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn resolve_conflict(&self, project_id: &str, path: &str, side: Side) -> Result<(), AppError> {
        self.change(project_id, "stage", |g, dir, c| {
            g.resolve_conflict(dir, path, side, c)
        })
    }

    /// What `head` has that `base` has not.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn compare_branches(
        &self,
        project_id: &str,
        base: &str,
        head: &str,
    ) -> Result<BranchComparison, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .compare_branches(&dir, base, head, &nexora_core::CancelToken::new())
    }

    /// Adds a pattern to the `.gitignore` of the repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn ignore(&self, project_id: &str, pattern: &str) -> Result<(), AppError> {
        self.change(project_id, "ignore", |g, dir, c| g.ignore(dir, pattern, c))
    }
}
