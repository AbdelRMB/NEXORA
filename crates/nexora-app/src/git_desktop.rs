//! The actions of GitHub Desktop on a project's repository: undo the last
//! commit, cherry-pick, revert, tag, merge, rebase, conflicts, comparison,
//! ignore. Each one announces its end like the other changes.

use nexora_core::AppError;
use nexora_git::{
    BranchComparison, Conflict, Git, MergeMode, MergePreview, OperationStep, RebasePreview, Side,
};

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
    pub fn reset_preview(&self, project_id: &str, hash: &str) -> Result<nexora_git::ResetPreview, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .reset_preview(&dir, hash, &nexora_core::CancelToken::new())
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
    pub fn merge(&self, project_id: &str, branch: &str, mode: MergeMode) -> Result<(), AppError> {
        self.change(project_id, "merge", |g, dir, c| g.merge(dir, branch, mode, c))
    }

    /// What merging `branch` into the current branch would do.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn merge_preview(&self, project_id: &str, branch: &str) -> Result<MergePreview, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .merge_preview(&dir, branch, &nexora_core::CancelToken::new())
    }

    /// Replays the current branch on `onto`; with `autostash`, the
    /// uncommitted changes are put aside meanwhile.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_DIRTY`, `GIT_CONFLICT`, `GIT_*`.
    pub fn rebase(&self, project_id: &str, onto: &str, autostash: bool) -> Result<(), AppError> {
        self.change(project_id, "rebase", |g, dir, c| {
            g.rebase(dir, onto, autostash, c)
        })
    }

    /// What replaying the current branch on `onto` would do.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn rebase_preview(&self, project_id: &str, onto: &str) -> Result<RebasePreview, AppError> {
        let dir = self.dir(project_id)?;
        self.git()
            .rebase_preview(&dir, onto, &nexora_core::CancelToken::new())
    }

    /// Continues or aborts the operation in progress, or skips the commit
    /// a rebase stopped on.
    ///
    /// # Errors
    ///
    /// `GIT_CONFLICT`, `GIT_*`.
    pub fn continue_operation(&self, project_id: &str, step: OperationStep) -> Result<(), AppError> {
        self.change(project_id, "operation", |g, dir, c| {
            g.continue_operation(dir, step, c)
        })
    }

    /// Reads a file in conflict.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `NOT_FOUND` (not in conflict), `GIT_*`.
    pub fn conflict(&self, project_id: &str, path: &str) -> Result<Conflict, AppError> {
        let dir = self.dir(project_id)?;
        self.git().conflict(&dir, path, &nexora_core::CancelToken::new())
    }

    /// Writes the resolution of a file read as `before`, then stages it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (conflict markers left), `CONFLICT` (the file
    /// changed since), `PATH_*`, `GIT_*`.
    pub fn save_resolution(
        &self,
        project_id: &str,
        path: &str,
        before: &str,
        after: &str,
    ) -> Result<(), AppError> {
        self.change(project_id, "stage", |g, dir, c| {
            g.save_resolution(dir, path, before, after, c)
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

    /// What is proposed to make `project_id`, without Git, a repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`.
    pub fn init_proposal(&self, project_id: &str) -> Result<InitProposal, AppError> {
        super::check_project(project_id)?;
        let project = self.inner.projects.get(project_id)?;
        let has_gitignore = std::path::Path::new(&project.path).join(".gitignore").is_file();
        Ok(InitProposal {
            gitignore: crate::gitignore_presets::proposed(&project.technologies),
            technologies: project.technologies,
            has_gitignore,
        })
    }

    /// Makes the folder of `project_id` a repository on `branch`; with a
    /// `gitignore`, writes it unless the project already has one. The
    /// catalogue then reads the project again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `CONFLICT` (already a
    /// repository), `GIT_REF_INVALID`, `PATH_*`, `GIT_*`.
    pub fn init_repository(&self, project_id: &str, branch: &str, gitignore: &str) -> Result<(), AppError> {
        super::check_project(project_id)?;
        let project = self.inner.projects.get(project_id)?;
        let cancel = nexora_core::CancelToken::new();
        let git = &self.inner.git;
        git.init_existing(&project.path, branch, &cancel)?;
        let has = std::path::Path::new(&project.path).join(".gitignore").exists();
        if !gitignore.trim().is_empty() && !has {
            git.write_gitignore(&project.path, gitignore, &cancel)?;
        }
        self.inner.discovery.verify_project(project_id)
    }

    /// Adds a pattern to the `.gitignore` of the repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*`.
    pub fn ignore(&self, project_id: &str, pattern: &str) -> Result<(), AppError> {
        self.change(project_id, "ignore", |g, dir, c| g.ignore(dir, pattern, c))
    }

    /// The remote and the `.gitignore` of a repository, as its settings
    /// show them.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `PATH_ACCESS_DENIED`, `GIT_*`.
    pub fn repository_settings(&self, project_id: &str) -> Result<RepositorySettings, AppError> {
        let dir = self.dir(project_id)?;
        let git = self.git();
        let remotes = git.remotes(&dir, &nexora_core::CancelToken::new())?;
        let remote = remotes
            .iter()
            .find(|r| r.name == "origin")
            .or_else(|| remotes.first())
            .map(|r| (r.name.clone(), shown_url(&r.fetch_url)));
        Ok(RepositorySettings {
            remote,
            gitignore: git.read_gitignore(&dir)?,
        })
    }

    /// Changes the URL of a remote and replaces the `.gitignore`; `None`
    /// leaves each as it is.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_ACCESS_DENIED`, `GIT_*`.
    pub fn save_repository_settings(
        &self,
        project_id: &str,
        change: &SettingsChange,
    ) -> Result<(), AppError> {
        self.change(project_id, "settings", |g, dir, c| {
            if let Some((name, url)) = &change.remote {
                g.set_remote_url(dir, name, url.trim(), c)?;
            }
            match &change.gitignore {
                Some(text) => g.write_gitignore(dir, text, c),
                None => Ok(()),
            }
        })
    }
}

/// The remote and the `.gitignore` of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepositorySettings {
    /// The remote shown (`origin`, or the first): name and URL without
    /// any password or token.
    pub remote: Option<(String, String)>,
    /// The text of the `.gitignore`.
    pub gitignore: String,
}

/// What the settings of a repository change; `None` keeps each as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsChange {
    /// The remote and its new URL.
    pub remote: Option<(String, String)>,
    /// The new text of the `.gitignore`.
    pub gitignore: Option<String>,
}

/// What is proposed to make a project without Git a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitProposal {
    /// The technologies detected, from which the `.gitignore` is made.
    pub technologies: Vec<String>,
    /// The project already has a `.gitignore`: it is kept.
    pub has_gitignore: bool,
    /// The `.gitignore` proposed.
    pub gitignore: String,
}

/// A remote URL without the password or token it may hold.
fn shown_url(raw: &str) -> String {
    nexora_git::remote_url::parse(raw).map_or_else(|_| raw.to_string(), |r| r.sanitized)
}

#[cfg(test)]
mod settings_tests {
    use super::shown_url;

    #[test]
    fn a_token_in_a_remote_url_is_never_shown() {
        assert_eq!(
            shown_url("https://user:hunter2@github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(shown_url("git@github.com:a/b.git"), "git@github.com:a/b.git");
    }
}
