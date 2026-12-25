//! Beyond the repositories of this computer: the search of GitHub, its
//! people, its organizations and any repository the account can see.

use std::collections::HashMap;

use nexora_core::{AppError, ErrorCode};
use nexora_github::{
    Attention, CodeHit, Comment, Hits, Issue, Member, Membership, OrgInvitation, OrgMember, Person, Priority,
    Readme, Repository, SearchKind, hidden,
};

use super::GitHubService;

/// Largest file shown.
const MAX_SHOWN: u64 = 1024 * 1024;

/// What is shown before a search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExploreHome {
    /// The organizations of the account, and those that invite it.
    pub organizations: Vec<Membership>,
    /// The repositories of the account that are not on this computer.
    pub away: Vec<Repository>,
}

/// A repository of GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteRepository {
    /// What GitHub says of it.
    pub repository: Repository,
    /// Its README.
    pub readme: Option<Readme>,
    /// Its star, when GitHub says it.
    pub attention: Option<Attention>,
    /// Its project on this computer.
    pub project: Option<String>,
}

/// The inside of an organization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrgInside {
    /// The account administers it.
    pub admin: bool,
    /// It can invite and take people out (scope `admin:org`).
    pub can_manage: bool,
    /// Its members the account can see.
    pub members: Vec<OrgMember>,
    /// Its teams.
    pub teams: Vec<Member>,
    /// The invitations not answered yet, when they can be read.
    pub invitations: Option<Vec<OrgInvitation>>,
}

/// Someone, or an organization.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersonPage {
    /// Who.
    pub person: Person,
    /// The repositories the account can see.
    pub repositories: Vec<Repository>,
    /// The inside of an organization the account is in.
    pub inside: Option<OrgInside>,
}

/// An issue or a pull request of any repository.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteSubject {
    /// The issue; a pull request has the same fields.
    pub issue: Issue,
    /// What was answered.
    pub comments: Vec<Comment>,
}

/// A change to an organization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrgChange {
    /// Join it.
    Join,
    /// Invite someone, to administer it or not.
    Invite(String, bool),
    /// Take an invitation back.
    CancelInvitation(i64),
    /// Take someone out.
    Remove(String),
}

fn split(full_name: &str) -> Result<(&str, &str), AppError> {
    full_name
        .split_once('/')
        .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "repository"))
}

/// What a permission hides is an empty answer, not an error.
fn seen<T: Default>(answer: Result<T, AppError>) -> Result<T, AppError> {
    match answer {
        Err(e) if hidden(&e) => Ok(T::default()),
        other => other,
    }
}

impl GitHubService {
    /// The organizations of the account and its repositories that are not
    /// on this computer.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`, database errors.
    pub fn explore_home(&self, force: bool) -> Result<ExploreHome, AppError> {
        let client = &self.inner.client;
        let organizations = seen(client.memberships())?;
        let here = self.projects_by_repository()?;
        let mut away = client.user_repositories(force)?;
        away.retain(|r| !here.contains_key(&r.full_name.to_lowercase()));
        away.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at));
        Ok(ExploreHome { organizations, away })
    }

    /// Searches GitHub; with the projects of this computer, by repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`, database errors.
    pub fn explore(
        &self,
        kind: SearchKind,
        words: &str,
    ) -> Result<(Hits, HashMap<String, String>), AppError> {
        let hits = self.inner.client.search(kind, words)?;
        Ok((hits, self.projects_by_repository()?))
    }

    /// A repository of GitHub, wherever it is.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`, database errors.
    pub fn remote_repository(&self, full_name: &str) -> Result<RemoteRepository, AppError> {
        let (owner, name) = split(full_name)?;
        let client = &self.inner.client;
        Ok(RemoteRepository {
            repository: client.any_repository(owner, name)?,
            readme: client.readme(owner, name, "")?,
            // Its absence only hides the star.
            attention: client.attention(owner, name).ok(),
            project: self.projects_by_repository()?.remove(&full_name.to_lowercase()),
        })
    }

    /// The text of a file found; none when it is not text, and whether some
    /// is missing.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remote_file(&self, file: &CodeHit) -> Result<(Option<String>, bool), AppError> {
        let (owner, name) = split(&file.repository)?;
        let (bytes, partial) = self
            .inner
            .client
            .file_content(owner, name, &file.sha, MAX_SHOWN)?;
        if partial {
            // The last character may be cut.
            let text = String::from_utf8_lossy(&bytes).into_owned();
            return Ok(((!text.contains('\0')).then_some(text), true));
        }
        let text = String::from_utf8(bytes).ok().filter(|t| !t.contains('\0'));
        Ok((text, false))
    }

    /// An issue or a pull request of any repository, with its comments.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remote_subject(&self, full_name: &str, number: u64) -> Result<RemoteSubject, AppError> {
        let (owner, name) = split(full_name)?;
        let client = &self.inner.client;
        Ok(RemoteSubject {
            issue: client.issue(Priority::User, owner, name, number, false)?,
            comments: client.issue_comments(Priority::User, owner, name, number, false)?,
        })
    }

    /// Someone with their repositories, or an organization with its people.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn person_page(&self, login: &str) -> Result<PersonPage, AppError> {
        let client = &self.inner.client;
        let person = client.person(login)?;
        let repositories = client.repositories_of(login, person.organization)?;
        let mine = if person.organization {
            let about = nexora_github::About::Owner(login.to_string());
            let mine = seen(client.at(about).memberships())?;
            mine.into_iter()
                .find(|m| m.login.eq_ignore_ascii_case(login) && !m.pending)
        } else {
            None
        };
        let inside = match mine {
            None => None,
            Some(m) => {
                let account = self
                    .inner
                    .auth
                    .account_for(&nexora_github::About::Owner(login.to_string()))?;
                let scopes = account.map_or_default(|a| a.scopes);
                let manage = scopes.is_empty() || scopes.iter().any(|s| s == "admin:org");
                Some(OrgInside {
                    admin: m.admin,
                    can_manage: m.admin && manage,
                    members: seen(client.org_members(login))?,
                    teams: seen(client.organization_teams(login))?,
                    invitations: if m.admin && manage {
                        Some(seen(client.org_invitations(login))?)
                    } else {
                        None
                    },
                })
            }
        };
        Ok(PersonPage {
            person,
            repositories,
            inside,
        })
    }

    /// Changes an organization.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn change_org(&self, org: &str, change: &OrgChange) -> Result<(), AppError> {
        let client = &self.inner.client;
        match change {
            OrgChange::Join => client.join_organization(org),
            OrgChange::Invite(login, admin) => client.invite_to_org(org, login, *admin),
            OrgChange::CancelInvitation(id) => client.cancel_org_invitation(org, *id),
            OrgChange::Remove(login) => client.remove_org_member(org, login),
        }
    }

    /// Forks any repository into the account; returns `owner/name`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn fork_remote(&self, full_name: &str) -> Result<String, AppError> {
        let (owner, name) = split(full_name)?;
        self.inner.client.fork(owner, name, "").map(|r| r.full_name)
    }
}
