//! What GitHub shows beyond the repositories of this computer: its search,
//! the people and the organizations, and any repository the account can
//! see. The search has a quota of its own (30 requests a minute, 10 for
//! the code).

use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::{Client, Priority, TTL_LIST};
use crate::pulls::bad;
use crate::repos::{Repository, repo_path, valid_name};
use crate::search::FoundPull;
use crate::wire::form_value;

/// Results read, at most.
pub const MAX_HITS: usize = 50;
/// Longest search GitHub accepts.
const MAX_QUERY: usize = 256;
/// How long a result is kept: the searches are few a minute.
const TTL_SEARCH: Duration = TTL_LIST;

/// What is searched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchKind {
    /// Repositories.
    #[default]
    Repositories,
    /// Code.
    Code,
    /// Issues.
    Issues,
    /// Pull requests.
    Pulls,
    /// People and organizations.
    People,
}

impl SearchKind {
    /// Every kind.
    pub const ALL: [Self; 5] = [
        Self::Repositories,
        Self::Code,
        Self::Issues,
        Self::Pulls,
        Self::People,
    ];

    /// Its stable name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repositories => "repositories",
            Self::Code => "code",
            Self::Issues => "issues",
            Self::Pulls => "pulls",
            Self::People => "people",
        }
    }

    /// The kind named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == name)
    }

    /// The path of its search, and what is added to the words.
    const fn request(self) -> (&'static str, &'static str) {
        match self {
            Self::Repositories => ("repositories", ""),
            Self::Code => ("code", ""),
            Self::Issues => ("issues", " is:issue"),
            Self::Pulls => ("issues", " is:pr"),
            Self::People => ("users", ""),
        }
    }
}

/// A file found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeHit {
    /// `owner/name` of its repository.
    pub repository: String,
    /// Its path.
    pub path: String,
    /// Hash of its content.
    pub sha: String,
    /// Page on GitHub.
    pub url: String,
}

/// Someone found, or an organization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersonHit {
    /// Login.
    pub login: String,
    /// An organization.
    pub organization: bool,
}

/// A result.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// A repository.
    Repository(Box<Repository>),
    /// A file.
    Code(CodeHit),
    /// An issue or a pull request.
    Subject(Box<FoundPull>),
    /// Someone.
    Person(PersonHit),
}

/// The results of a search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits {
    /// The best ones, [`MAX_HITS`] at most.
    pub items: Vec<Hit>,
    /// How many there are.
    pub total: u64,
}

/// Someone, or an organization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// REST identifier.
    pub id: i64,
    /// Login.
    pub login: String,
    /// Display name, may be empty.
    pub name: String,
    /// A few words.
    pub bio: String,
    /// Company.
    pub company: String,
    /// Place.
    pub location: String,
    /// Web site.
    pub site: String,
    /// People who follow.
    pub followers: u64,
    /// Public repositories.
    pub repos: u64,
    /// An organization.
    pub organization: bool,
    /// Its page.
    pub url: String,
}

/// An organization the account is in, or is invited to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Membership {
    /// Login of the organization.
    pub login: String,
    /// What it is about.
    pub description: String,
    /// The account administers it.
    pub admin: bool,
    /// Invited, not answered yet.
    pub pending: bool,
}

/// A member of an organization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrgMember {
    /// Login.
    pub login: String,
    /// Administers the organization.
    pub admin: bool,
}

/// An invitation to an organization not answered yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OrgInvitation {
    /// Its number.
    pub id: i64,
    /// Login, or address when invited by email.
    pub who: String,
    /// Invited to administer it.
    pub admin: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn org_path(org: &str, rest: &str) -> Result<String, AppError> {
    valid_name(org)?;
    Ok(format!("/orgs/{org}{rest}"))
}

/// Reads one result; none when GitHub sends something unexpected.
fn hit(kind: SearchKind, v: Value) -> Option<Hit> {
    match kind {
        SearchKind::Repositories => serde_json::from_value(v).ok().map(Hit::Repository),
        SearchKind::Issues | SearchKind::Pulls => serde_json::from_value(v).ok().map(Hit::Subject),
        SearchKind::Code => Some(Hit::Code(CodeHit {
            repository: text(&v["repository"]["full_name"]),
            path: text(&v["path"]),
            sha: text(&v["sha"]),
            url: text(&v["html_url"]),
        })),
        SearchKind::People => Some(Hit::Person(PersonHit {
            login: text(&v["login"]),
            organization: v["type"] == "Organization",
        })),
    }
}

impl Client {
    fn list_of(&self, path: &str, pages: usize) -> Result<Vec<Value>, AppError> {
        self.get_pages(Priority::User, path, Duration::ZERO, true, pages)
            .map(|(list, _)| list)
    }

    /// Searches GitHub: the words and the filters of its own search
    /// (`language:rust`, `org:octo`…).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_RATE_LIMITED`, `GITHUB_*`.
    pub fn search(&self, kind: SearchKind, words: &str) -> Result<Hits, AppError> {
        #[derive(Deserialize)]
        struct Answer {
            #[serde(default)]
            total_count: u64,
            #[serde(default)]
            items: Vec<Value>,
        }
        let words = words.trim();
        if words.is_empty() || words.chars().count() > MAX_QUERY || words.contains(char::is_control) {
            return Err(bad("query"));
        }
        let (of, more) = kind.request();
        let path = format!(
            "/search/{of}?q={}&per_page={MAX_HITS}",
            form_value(&format!("{words}{more}"))
        );
        let (answer, _): (Answer, _) = self.get(Priority::User, &path, TTL_SEARCH, false)?;
        Ok(Hits {
            items: answer.items.into_iter().filter_map(|v| hit(kind, v)).collect(),
            total: answer.total_count,
        })
    }

    /// A repository, without keeping anything of it but the cache.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn any_repository(&self, owner: &str, name: &str) -> Result<Repository, AppError> {
        self.get(Priority::User, &repo_path(owner, name)?, TTL_LIST, false)
            .map(|(repo, _)| repo)
    }

    /// Someone, or an organization.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn person(&self, login: &str) -> Result<Person, AppError> {
        valid_name(login)?;
        let (v, _): (Value, _) = self.get(Priority::User, &format!("/users/{login}"), TTL_LIST, false)?;
        Ok(Person {
            id: v["id"].as_i64().unwrap_or_default(),
            login: text(&v["login"]),
            name: text(&v["name"]),
            bio: text(&v["bio"]),
            company: text(&v["company"]),
            location: text(&v["location"]),
            site: text(&v["blog"]),
            followers: v["followers"].as_u64().unwrap_or_default(),
            repos: v["public_repos"].as_u64().unwrap_or_default(),
            organization: v["type"] == "Organization",
            url: text(&v["html_url"]),
        })
    }

    /// The repositories of someone the account can see (100 at most), the
    /// last pushed first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn repositories_of(&self, login: &str, organization: bool) -> Result<Vec<Repository>, AppError> {
        valid_name(login)?;
        let of = if organization { "orgs" } else { "users" };
        let path = format!("/{of}/{login}/repos?sort=pushed&direction=desc");
        self.get_pages(Priority::User, &path, TTL_LIST, false, 1)
            .map(|(list, _)| list)
    }

    /// The organizations of the account, and those that invite it.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn memberships(&self) -> Result<Vec<Membership>, AppError> {
        Ok(self
            .list_of("/user/memberships/orgs", 1)?
            .iter()
            .map(|v| Membership {
                login: text(&v["organization"]["login"]),
                description: text(&v["organization"]["description"]),
                admin: v["role"] == "admin",
                pending: v["state"] == "pending",
            })
            .filter(|m| !m.login.is_empty())
            .collect())
    }

    /// Joins an organization that invited the account.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn join_organization(&self, org: &str) -> Result<(), AppError> {
        valid_name(org)?;
        let path = format!("/user/memberships/orgs/{org}");
        self.write::<Value>("PATCH", &path, Some(&json!({ "state": "active" })))
            .map(drop)
    }

    /// The members of an organization the account can see (100 at most),
    /// those who administer it first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn org_members(&self, org: &str) -> Result<Vec<OrgMember>, AppError> {
        let read = |role: &str, admin: bool| {
            let list = self.list_of(&org_path(org, &format!("/members?role={role}"))?, 1)?;
            Ok::<_, AppError>(
                list.iter()
                    .map(|v| OrgMember {
                        login: text(&v["login"]),
                        admin,
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let mut members = read("admin", true)?;
        members.extend(read("member", false)?);
        Ok(members)
    }

    /// The invitations to an organization not answered yet; none to read
    /// when the account does not administer it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn org_invitations(&self, org: &str) -> Result<Vec<OrgInvitation>, AppError> {
        Ok(self
            .list_of(&org_path(org, "/invitations")?, 1)?
            .iter()
            .map(|v| OrgInvitation {
                id: v["id"].as_i64().unwrap_or_default(),
                who: match text(&v["login"]) {
                    login if login.is_empty() => text(&v["email"]),
                    login => login,
                },
                admin: v["role"] == "admin",
            })
            .collect())
    }

    /// Invites someone to an organization (scope `admin:org`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` (nobody has this login),
    /// `GITHUB_*`.
    pub fn invite_to_org(&self, org: &str, login: &str, admin: bool) -> Result<(), AppError> {
        let path = org_path(org, "/invitations")?;
        let person = self.person(login)?;
        if person.organization || person.id == 0 {
            return Err(AppError::new(ErrorCode::GitHubNotFound));
        }
        let role = if admin { "admin" } else { "direct_member" };
        let body = json!({ "invitee_id": person.id, "role": role });
        self.write::<Value>("POST", &path, Some(&body)).map(drop)
    }

    /// Takes an invitation back (scope `admin:org`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn cancel_org_invitation(&self, org: &str, id: i64) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &org_path(org, &format!("/invitations/{id}"))?, None)
            .map(drop)
    }

    /// Takes someone out of an organization (scope `admin:org`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remove_org_member(&self, org: &str, login: &str) -> Result<(), AppError> {
        valid_name(login)?;
        self.write::<Value>("DELETE", &org_path(org, &format!("/members/{login}"))?, None)
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_of_each_kind_are_read() {
        let code = json!({"path": "src/a.rs", "sha": "ab", "repository": {"full_name": "o/r"}});
        assert!(matches!(hit(SearchKind::Code, code), Some(Hit::Code(c)) if c.repository == "o/r"));
        let org = json!({"login": "octo", "type": "Organization"});
        assert!(matches!(hit(SearchKind::People, org), Some(Hit::Person(p)) if p.organization));
        let pull = json!({"number": 3, "title": "Add"});
        assert!(matches!(hit(SearchKind::Pulls, pull), Some(Hit::Subject(p)) if p.number == 3));
        assert!(hit(SearchKind::Issues, json!({"title": "no number"})).is_none());
    }

    #[test]
    fn the_kinds_keep_their_names() {
        for kind in SearchKind::ALL {
            assert_eq!(SearchKind::parse(kind.as_str()), Some(kind));
        }
    }
}
