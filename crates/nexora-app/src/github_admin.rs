//! The administration of a repository on GitHub, and the stars and
//! notifications of the account.

use nexora_core::{AppError, ErrorCode};
use nexora_github::{Attention, Invitation, Member, Priority, RepoSettings, Role, Stars, Watch, key};
use nexora_github::{DeployKey, Pages, PagesDraft, Webhook, WebhookDraft};
use nexora_github::{ProtectedBranch, Ruleset, RulesetDraft};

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

/// Who has access to a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoPeople {
    /// Owner on GitHub.
    pub owner: String,
    /// The connected account.
    pub me: String,
    /// The account administers the repository.
    pub admin: bool,
    /// It belongs to an organization: roles and teams.
    pub organization: bool,
    /// The people.
    pub members: Vec<Member>,
    /// Those invited.
    pub invitations: Vec<Invitation>,
    /// The teams.
    pub teams: Vec<Member>,
    /// Every team of the organization.
    pub organization_teams: Vec<Member>,
}

impl RepoPeople {
    /// The teams without access yet.
    pub fn addable_teams(&self) -> impl Iterator<Item = &Member> {
        self.organization_teams
            .iter()
            .filter(|t| !self.teams.iter().any(|m| m.id == t.id))
    }
}

/// A change of who has access; no role takes the access back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeopleChange {
    /// Someone new; without a role, the one of the repository of a person.
    Invite(String, Option<Role>),
    /// The role of a collaborator.
    Member(String, Option<Role>),
    /// An invitation.
    Invitation(i64, Option<Role>),
    /// A team.
    Team(String, Option<Role>),
}

/// How the branches of a repository are protected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoProtection {
    /// The account administers the repository.
    pub admin: bool,
    /// The rulesets.
    pub rulesets: Vec<Ruleset>,
    /// The branches with the older protection.
    pub branches: Vec<ProtectedBranch>,
}

/// A change of the protection of the branches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtectionChange {
    /// A ruleset changed, or a new one.
    Save(Option<Box<Ruleset>>, RulesetDraft),
    /// A ruleset deleted.
    Delete(i64),
    /// The older protection of a branch removed.
    Unprotect(String),
}

/// What a repository is connected to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoIntegrations {
    /// The account administers the repository; nothing is read otherwise.
    pub admin: bool,
    /// The webhooks.
    pub hooks: Vec<Webhook>,
    /// The deploy keys.
    pub keys: Vec<DeployKey>,
    /// The site, if any.
    pub pages: Option<Pages>,
    /// The branches, for the source of the site.
    pub branches: Vec<String>,
    /// The default one.
    pub default_branch: String,
}

/// A change of what a repository is connected to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntegrationChange {
    /// A webhook changed (its number), or a new one.
    SaveHook(Option<i64>, WebhookDraft),
    /// A test event asked.
    PingHook(i64),
    /// A webhook deleted.
    DeleteHook(i64),
    /// A new deploy key.
    AddKey {
        /// Its name.
        title: String,
        /// The public key.
        key: String,
        /// It cannot push.
        read_only: bool,
    },
    /// A deploy key deleted.
    DeleteKey(i64),
    /// The site published or changed.
    SavePages(PagesDraft),
    /// The site taken down.
    DeletePages,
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

    /// Who has access to the repository of a project. Only an administrator
    /// may read the invitations and the teams.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_people(&self, project_id: &str) -> Result<RepoPeople, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let repo = c.repository(Priority::User, owner, name, false)?;
        let admin = repo.permissions.admin;
        let organization = repo.owner.kind == "Organization";
        let me = self.inner.auth.account()?.map_or_default(|a| a.login);
        std::thread::scope(|s| {
            let members = s.spawn(|| c.members(owner, name));
            let invitations = s.spawn(|| {
                if admin {
                    c.invitations(owner, name)
                } else {
                    Ok(Vec::new())
                }
            });
            let teams = s.spawn(|| {
                if admin && organization {
                    c.repository_teams(owner, name)
                } else {
                    Ok(Vec::new())
                }
            });
            // Without them, no team is offered.
            let all = if admin && organization {
                c.organization_teams(owner).unwrap_or_default()
            } else {
                Vec::new()
            };
            Ok(RepoPeople {
                owner: owner.clone(),
                me,
                admin,
                organization,
                members: joined(members)?,
                invitations: joined(invitations)?,
                teams: joined(teams)?,
                organization_teams: all,
            })
        })
    }

    /// Changes who has access to the repository of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn change_people(&self, project_id: &str, change: &PeopleChange) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        match change {
            PeopleChange::Invite(login, role) => c.set_member(owner, name, login, *role),
            PeopleChange::Member(login, Some(role)) => c.set_member(owner, name, login, Some(*role)),
            PeopleChange::Member(login, None) => c.remove_member(owner, name, login),
            PeopleChange::Invitation(id, role) => c.set_invitation(owner, name, *id, *role),
            PeopleChange::Team(team, role) => c.set_team(owner, name, team, *role),
        }
    }

    /// How the branches of the repository of a project are protected. Only
    /// an administrator may read the older protection.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_protection(&self, project_id: &str) -> Result<RepoProtection, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let admin = c
            .repository(Priority::User, owner, name, false)?
            .permissions
            .admin;
        std::thread::scope(|s| {
            let rulesets = s.spawn(|| c.rulesets(owner, name));
            let branches = if admin {
                c.protected_branches(owner, name)?
            } else {
                Vec::new()
            };
            Ok(RepoProtection {
                admin,
                rulesets: joined(rulesets)?,
                branches,
            })
        })
    }

    /// Changes how the branches of the repository of a project are
    /// protected.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_protection(&self, project_id: &str, change: &ProtectionChange) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        match change {
            ProtectionChange::Save(ruleset, draft) => c.save_ruleset(owner, name, ruleset.as_deref(), draft),
            ProtectionChange::Delete(id) => c.delete_ruleset(owner, name, *id),
            ProtectionChange::Unprotect(branch) => c.unprotect_branch(owner, name, branch),
        }
    }

    /// What the repository of a project is connected to; only an
    /// administrator may read it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_integrations(&self, project_id: &str) -> Result<RepoIntegrations, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let repo = c.repository(Priority::User, owner, name, false)?;
        if !repo.permissions.admin {
            return Ok(RepoIntegrations::default());
        }
        std::thread::scope(|s| {
            let hooks = s.spawn(|| c.webhooks(owner, name));
            let keys = s.spawn(|| c.deploy_keys(owner, name));
            let pages = s.spawn(|| c.pages(owner, name));
            let branches = c.branch_refs(owner, name, false).unwrap_or_default();
            Ok(RepoIntegrations {
                admin: true,
                hooks: joined(hooks)?,
                keys: joined(keys)?,
                pages: joined(pages)?,
                branches: branches.into_iter().map(|b| b.name).collect(),
                default_branch: repo.default_branch.unwrap_or_default(),
            })
        })
    }

    /// Changes what the repository of a project is connected to. The
    /// secret of a webhook goes to GitHub and is not kept.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_integrations(&self, project_id: &str, change: &IntegrationChange) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        match change {
            IntegrationChange::SaveHook(id, draft) => c.save_webhook(owner, name, *id, draft),
            IntegrationChange::PingHook(id) => c.ping_webhook(owner, name, *id),
            IntegrationChange::DeleteHook(id) => c.delete_webhook(owner, name, *id),
            IntegrationChange::AddKey {
                title,
                key,
                read_only,
            } => c.add_deploy_key(owner, name, title, key, *read_only),
            IntegrationChange::DeleteKey(id) => c.delete_deploy_key(owner, name, *id),
            IntegrationChange::SavePages(draft) => {
                let was = c.pages(owner, name)?;
                c.save_pages(owner, name, was.as_ref(), draft)
            }
            IntegrationChange::DeletePages => c.delete_pages(owner, name),
        }
    }
}
