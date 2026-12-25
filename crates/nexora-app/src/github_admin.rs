//! The administration of a repository on GitHub, and the stars and
//! notifications of the account.

use nexora_core::{AppError, ErrorCode};
use nexora_github::{Attention, Priority, RepoSettings, Stars, Watch, key};

use super::GitHubService;
use super::desktop::same_form;
use crate::git::joined;

/// What the administration of a repository starts from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts")]
pub struct RepoAdmin {
    /// Owner on GitHub.
    pub owner: String,
    /// The settings read.
    pub settings: RepoSettings,
    /// Its branches.
    pub branches: Vec<String>,
    /// The account administers it.
    pub admin: bool,
    /// Archived.
    pub archived: bool,
    /// A fork: GitHub decides of its visibility.
    pub fork: bool,
    /// It belongs to an organization, not to a person.
    pub organization: bool,
    /// Its folders on this computer.
    pub clones: Vec<String>,
    /// The connection may delete a repository (scope `delete_repo`), or
    /// does not say.
    pub can_delete: bool,
}

impl RepoAdmin {
    /// `owner/name`.
    #[must_use]
    pub fn full_name(&self) -> String {
        format!("{}/{}", self.owner, self.settings.name)
    }
}

impl GitHubService {
    /// The settings of the repository of a project, read now.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*`.
    pub fn repo_admin(&self, project_id: &str) -> Result<RepoAdmin, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let (repo, branches) = std::thread::scope(|s| {
            let branches = s.spawn(|| c.branch_refs(owner, name, true).unwrap_or_default());
            (c.repository(Priority::User, owner, name, true), joined(branches))
        });
        let repo = repo?;
        let scopes = self.inner.auth.account()?.map_or_default(|a| a.scopes);
        let same = key(owner, name);
        let clones = self
            .items()?
            .into_iter()
            .filter(|i| key(&i.owner, &i.name) == same);
        Ok(RepoAdmin {
            owner: if repo.owner.login.is_empty() {
                owner.clone()
            } else {
                repo.owner.login.clone()
            },
            settings: RepoSettings::of(&repo),
            branches: branches.into_iter().map(|b| b.name).collect(),
            admin: repo.permissions.admin,
            archived: repo.archived,
            fork: repo.fork,
            organization: repo.owner.kind == "Organization",
            clones: clones.map(|i| i.path).collect(),
            // A fine-grained token has no scope to show.
            can_delete: scopes.is_empty() || scopes.iter().any(|s| s == "delete_repo"),
        })
    }

    /// Changes the settings of a repository. When its name changes, the
    /// remotes of its folders on this computer follow.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`,
    /// `GIT_*` (a remote left as it was; the settings are changed).
    pub fn edit_repo(
        &self,
        project_id: &str,
        was: &RepoSettings,
        now: &RepoSettings,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .edit_repository(&item.owner, &item.name, was, now)?;
        let mut result = Ok(());
        if !now.name.eq_ignore_ascii_case(&item.name) {
            let same = key(&item.owner, &item.name);
            let full_name = format!("{}/{}", item.owner, now.name);
            for clone in self.items()? {
                if key(&clone.owner, &clone.name) == same {
                    let url = same_form(&clone.remote_url, &full_name);
                    let set = self
                        .inner
                        .git
                        .set_remote_url(&clone.project_id, &clone.remote, &url);
                    result = result.and(set);
                }
            }
        }
        self.read_again(project_id);
        result
    }

    /// Reads the repository again, and tells the views.
    fn read_again(&self, project_id: &str) {
        if let Err(e) = self.refresh(project_id) {
            tracing::debug!(error = %e, "repository not read after a change");
        }
    }

    /// Archives the repository of a project, or brings it back.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn archive_repo(&self, project_id: &str, archived: bool) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .archive_repository(&item.owner, &item.name, archived)?;
        self.read_again(project_id);
        Ok(())
    }

    /// Asks to give the repository of a project to `to`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn transfer_repo(&self, project_id: &str, to: &str) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .transfer_repository(&item.owner, &item.name, to)?;
        self.read_again(project_id);
        Ok(())
    }

    /// Deletes the repository of a project on GitHub, for good; its folders
    /// on this computer stay. `full_name` is what the user confirmed: it
    /// must still be this repository.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `CONFLICT` (another repository), `GITHUB_*`.
    pub fn delete_repo(&self, project_id: &str, full_name: &str) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        if !full_name.eq_ignore_ascii_case(&format!("{}/{}", item.owner, item.name)) {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        self.inner.client.delete_repository(&item.owner, &item.name)?;
        self.read_again(project_id);
        Ok(())
    }

    /// The star and the notifications of the account on the repository of
    /// a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn attention(&self, project_id: &str) -> Result<Attention, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.attention(&item.owner, &item.name)
    }

    /// Stars a repository (GraphQL identifier), or takes the star back.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn star(&self, id: &str, on: bool) -> Result<(), AppError> {
        self.inner.client.star(id, on)
    }

    /// Chooses what the account is told of a repository.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn watch(&self, id: &str, watch: Watch) -> Result<(), AppError> {
        self.inner.client.watch(id, watch)
    }

    /// The repositories the account starred, and its lists.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn stars(&self) -> Result<Stars, AppError> {
        self.inner.client.stars()
    }

    /// Puts a repository in these lists of stars only.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn set_star_lists(&self, id: &str, lists: &[String]) -> Result<(), AppError> {
        self.inner.client.set_star_lists(id, lists)
    }
}
