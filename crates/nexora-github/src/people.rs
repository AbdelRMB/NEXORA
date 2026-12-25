//! Who has access to a repository: its collaborators, the invitations not
//! answered yet and the teams of its organization.

use nexora_core::AppError;
use serde_json::{Value, json};

use crate::client::{Client, Priority};
use crate::pulls::bad;
use crate::repos::{repo_path, valid_name};
use crate::time_millis;

/// Pages of 100 read at most.
const MAX_PAGES: usize = 3;

/// What someone may do in a repository, from the least to the most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Reads, and takes part in the discussions.
    Read,
    /// Sorts the issues and the pull requests.
    Triage,
    /// Writes the code.
    #[default]
    Write,
    /// Manages the repository, but what is sensitive or destructive.
    Maintain,
    /// Everything.
    Admin,
}

impl Role {
    /// Every role.
    pub const ALL: [Self; 5] = [Self::Read, Self::Triage, Self::Write, Self::Maintain, Self::Admin];

    /// As it is named when read.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Triage => "triage",
            Self::Write => "write",
            Self::Maintain => "maintain",
            Self::Admin => "admin",
        }
    }

    /// As it is named when given.
    const fn permission(self) -> &'static str {
        match self {
            Self::Read => "pull",
            Self::Write => "push",
            _ => self.as_str(),
        }
    }

    /// The role GitHub names `name`; none for one an organization made.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| r.as_str() == name || r.permission() == name)
    }
}

/// A collaborator, or a team.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    /// Login of the person, or short name of the team.
    pub id: String,
    /// Name shown.
    pub name: String,
    /// Role, as GitHub names it: an organization can make its own.
    pub role: String,
}

/// An invitation not answered yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invitation {
    /// Its number.
    pub id: i64,
    /// Who is invited.
    pub login: String,
    /// Role offered.
    pub role: String,
    /// When, Unix milliseconds.
    pub at: i64,
    /// Too old to be accepted.
    pub expired: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn member(v: &Value, id: &str, name: &str, role: &str) -> Member {
    Member {
        id: text(&v[id]),
        name: text(&v[name]),
        role: text(&v[role]),
    }
}

impl Client {
    fn people_of(&self, path: &str) -> Result<Vec<Value>, AppError> {
        self.get_pages(Priority::User, path, std::time::Duration::ZERO, true, MAX_PAGES)
            .map(|(list, _)| list)
    }

    /// The people given access to a repository itself (300 at most), not
    /// through a team or an organization.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn members(&self, owner: &str, name: &str) -> Result<Vec<Member>, AppError> {
        let path = format!("{}/collaborators?affiliation=direct", repo_path(owner, name)?);
        let list = self.people_of(&path)?;
        Ok(list
            .iter()
            .map(|v| member(v, "login", "login", "role_name"))
            .collect())
    }

    /// The invitations to a repository not answered yet.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn invitations(&self, owner: &str, name: &str) -> Result<Vec<Invitation>, AppError> {
        let list = self.people_of(&format!("{}/invitations", repo_path(owner, name)?))?;
        Ok(list
            .iter()
            .map(|v| Invitation {
                id: v["id"].as_i64().unwrap_or_default(),
                login: text(&v["invitee"]["login"]),
                role: text(&v["permissions"]),
                at: v["created_at"].as_str().map_or_default(time_millis),
                expired: v["expired"] == true,
            })
            .collect())
    }

    /// The teams with access to a repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn repository_teams(&self, owner: &str, name: &str) -> Result<Vec<Member>, AppError> {
        let list = self.people_of(&format!("{}/teams", repo_path(owner, name)?))?;
        Ok(list
            .iter()
            .map(|v| member(v, "slug", "name", "permission"))
            .collect())
    }

    /// The teams of an organization the account can see.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn organization_teams(&self, org: &str) -> Result<Vec<Member>, AppError> {
        valid_name(org)?;
        let list = self.people_of(&format!("/orgs/{org}/teams"))?;
        Ok(list
            .iter()
            .map(|v| member(v, "slug", "name", "permission"))
            .collect())
    }

    /// Gives a role to `login`, who is invited when not a collaborator yet.
    /// Without a role, the one GitHub gives (the only one in the repository
    /// of a person).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` (no such account),
    /// `GITHUB_*`.
    pub fn set_member(
        &self,
        owner: &str,
        name: &str,
        login: &str,
        role: Option<Role>,
    ) -> Result<(), AppError> {
        valid_name(login)?;
        let body = role.map_or_else(|| json!({}), |r| json!({ "permission": r.permission() }));
        let path = format!("{}/collaborators/{login}", repo_path(owner, name)?);
        self.write::<Value>("PUT", &path, Some(&body)).map(drop)
    }

    /// Takes the access of `login` back.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remove_member(&self, owner: &str, name: &str, login: &str) -> Result<(), AppError> {
        valid_name(login)?;
        let path = format!("{}/collaborators/{login}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// Changes the role an invitation offers, or cancels it (no role).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_invitation(
        &self,
        owner: &str,
        name: &str,
        id: i64,
        role: Option<Role>,
    ) -> Result<(), AppError> {
        if id <= 0 {
            return Err(bad("invitation"));
        }
        let path = format!("{}/invitations/{id}", repo_path(owner, name)?);
        match role {
            Some(role) => self.write::<Value>("PATCH", &path, Some(&json!({ "permissions": role.as_str() }))),
            None => self.write::<Value>("DELETE", &path, None),
        }
        .map(drop)
    }

    /// Gives a role in a repository to a team of its organization, or takes
    /// its access back (no role).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_team(&self, owner: &str, name: &str, team: &str, role: Option<Role>) -> Result<(), AppError> {
        valid_name(team)?;
        let path = format!("/orgs/{owner}/teams/{team}{}", repo_path(owner, name)?);
        match role {
            Some(role) => {
                self.write::<Value>("PUT", &path, Some(&json!({ "permission": role.permission() })))
            }
            None => self.write::<Value>("DELETE", &path, None),
        }
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_known_by_both_its_names() {
        for role in Role::ALL {
            assert_eq!(Role::parse(role.as_str()), Some(role));
            assert_eq!(Role::parse(role.permission()), Some(role));
        }
        assert_eq!(Role::parse("security"), None);
    }
}
