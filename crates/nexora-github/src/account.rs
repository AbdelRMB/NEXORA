//! The account itself: its profile and status, its email addresses and the
//! keys it signs in or signs commits with.

use nexora_core::{AppError, ErrorCode};
use serde_json::{Value, json};

use crate::client::{Client, Priority};
use crate::hooks::{DeployKey, valid_public_key};
use crate::pulls::{bad, valid_title};
use crate::{Email, time_millis};

/// Longest biography, other field of the profile, status and GPG key.
const MAX_BIO: usize = 160;
const MAX_FIELD: usize = 255;
const MAX_STATUS: usize = 80;
const MAX_GPG: usize = 100_000;

/// What people see of an account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Login.
    pub login: String,
    /// What can be changed.
    pub about: ProfileDraft,
    /// People who follow the account.
    pub followers: u64,
    /// People it follows.
    pub following: u64,
    /// Public repositories.
    pub repos: u64,
    /// Member since, Unix milliseconds.
    pub since: i64,
    /// Its page.
    pub url: String,
}

/// The fields of a profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileDraft {
    /// Display name.
    pub name: String,
    /// A few words.
    pub bio: String,
    /// Company.
    pub company: String,
    /// Place.
    pub location: String,
    /// Web site.
    pub site: String,
}

impl ProfileDraft {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        let fields = [
            ("name", &self.name, MAX_FIELD),
            ("bio", &self.bio, MAX_BIO),
            ("company", &self.company, MAX_FIELD),
            ("location", &self.location, MAX_FIELD),
            ("site", &self.site, MAX_FIELD),
        ];
        match fields
            .iter()
            .find(|(_, text, max)| text.chars().count() > *max || text.contains(char::is_control))
        {
            Some((field, ..)) => Err(bad(field)),
            None => Ok(()),
        }
    }
}

/// The status shown beside the name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Its words, may be empty.
    pub message: String,
    /// Its picture, as GitHub names it (`:palm_tree:`), may be empty.
    pub emoji: String,
    /// The answers may take time.
    pub busy: bool,
}

/// What an SSH key is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyUse {
    /// Pull and push.
    SignIn,
    /// Sign commits.
    Signing,
}

impl KeyUse {
    const fn path(self) -> &'static str {
        match self {
            Self::SignIn => "/user/keys",
            Self::Signing => "/user/ssh_signing_keys",
        }
    }
}

/// A GPG key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpgKey {
    /// Its number.
    pub id: i64,
    /// Name given, may be empty.
    pub name: String,
    /// Its short identifier.
    pub key_id: String,
    /// The addresses it signs for.
    pub emails: Vec<String>,
    /// Expires at, Unix milliseconds.
    pub expires: Option<i64>,
}

/// A GPG public key as `gpg --armor --export` writes it: a private one must
/// never be sent.
#[must_use]
pub fn valid_gpg_key(key: &str) -> bool {
    let key = key.trim();
    key.len() <= MAX_GPG
        && key.starts_with("-----BEGIN PGP PUBLIC KEY BLOCK-----")
        && key.ends_with("-----END PGP PUBLIC KEY BLOCK-----")
        && !key.contains("PRIVATE KEY")
}

/// An address that looks like one: GitHub checks the rest.
#[must_use]
pub fn valid_email(email: &str) -> bool {
    let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',');
    email.len() <= 254
        && !email.contains(odd)
        && email.split_once('@').is_some_and(|(who, host)| {
            !who.is_empty() && !host.contains('@') && host.contains('.') && !host.starts_with('.')
        })
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Client {
    fn own_list(&self, path: &str) -> Result<Vec<Value>, AppError> {
        self.get_pages(Priority::User, path, std::time::Duration::ZERO, true, 1)
            .map(|(list, _)| list)
    }

    /// The profile of the account.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn profile(&self) -> Result<Profile, AppError> {
        let (v, _) = self.get::<Value>(Priority::User, "/user", std::time::Duration::ZERO, true)?;
        Ok(Profile {
            login: text(&v["login"]),
            about: ProfileDraft {
                name: text(&v["name"]),
                bio: text(&v["bio"]),
                company: text(&v["company"]),
                location: text(&v["location"]),
                site: text(&v["blog"]),
            },
            followers: v["followers"].as_u64().unwrap_or_default(),
            following: v["following"].as_u64().unwrap_or_default(),
            repos: v["public_repos"].as_u64().unwrap_or_default(),
            since: v["created_at"].as_str().map_or_default(time_millis),
            url: text(&v["html_url"]),
        })
    }

    /// Changes the profile (scope `user`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn save_profile(&self, draft: &ProfileDraft) -> Result<(), AppError> {
        draft.validate()?;
        let body = json!({
            "name": draft.name, "bio": draft.bio, "company": draft.company,
            "location": draft.location, "blog": draft.site,
        });
        self.write::<Value>("PATCH", "/user", Some(&body)).map(drop)
    }

    /// The status of the account; empty when it has none.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn status(&self) -> Result<Status, AppError> {
        let query = "query { viewer { status { message emoji indicatesLimitedAvailability } } }";
        let data = self.graphql(query, &json!({}))?;
        let v = &data["viewer"]["status"];
        Ok(Status {
            message: text(&v["message"]),
            emoji: text(&v["emoji"]),
            busy: v["indicatesLimitedAvailability"] == true,
        })
    }

    /// Changes the status (scope `user`); an empty one takes it back.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn set_status(&self, status: &Status) -> Result<(), AppError> {
        if status.message.chars().count() > MAX_STATUS || status.message.contains(char::is_control) {
            return Err(bad("message"));
        }
        let mut input = json!({ "limitedAvailability": status.busy });
        if !status.message.is_empty() {
            input["message"] = json!(status.message);
        }
        if !status.emoji.is_empty() {
            input["emoji"] = json!(status.emoji);
        }
        let query = "mutation($input: ChangeUserStatusInput!) { changeUserStatus(input: $input) { clientMutationId } }";
        self.graphql(query, &json!({ "input": input })).map(drop)
    }

    /// The email addresses, read now.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn emails_now(&self) -> Result<Vec<Email>, AppError> {
        self.get_pages(Priority::User, "/user/emails", std::time::Duration::ZERO, true, 1)
            .map(|(list, _)| list)
    }

    /// Adds an address, which GitHub then asks to confirm (scope `user`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn add_email(&self, email: &str) -> Result<(), AppError> {
        self.email_write("POST", email)
    }

    /// Takes an address away (scope `user`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn delete_email(&self, email: &str) -> Result<(), AppError> {
        self.email_write("DELETE", email)
    }

    fn email_write(&self, method: &str, email: &str) -> Result<(), AppError> {
        if !valid_email(email) {
            return Err(bad("email"));
        }
        let body = json!({ "emails": [email] });
        self.write::<Value>(method, "/user/emails", Some(&body)).map(drop)
    }

    /// The SSH keys of the account (100 at most).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn ssh_keys(&self, of: KeyUse) -> Result<Vec<DeployKey>, AppError> {
        Ok(self
            .own_list(of.path())?
            .iter()
            .map(|v| DeployKey {
                id: v["id"].as_i64().unwrap_or_default(),
                title: text(&v["title"]),
                read_only: v["read_only"] == true,
                at: v["created_at"].as_str().map_or_default(time_millis),
            })
            .collect())
    }

    /// Adds an SSH key: a public key only.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn add_ssh_key(&self, of: KeyUse, title: &str, key: &str) -> Result<(), AppError> {
        if !valid_title(title) {
            return Err(bad("title"));
        }
        if !valid_public_key(key) {
            return Err(bad("key"));
        }
        let body = json!({ "title": title.trim(), "key": key.trim() });
        self.write::<Value>("POST", of.path(), Some(&body)).map(drop)
    }

    /// Deletes an SSH key.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn delete_ssh_key(&self, of: KeyUse, id: i64) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &format!("{}/{id}", of.path()), None)
            .map(drop)
    }

    /// The GPG keys of the account (100 at most).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn gpg_keys(&self) -> Result<Vec<GpgKey>, AppError> {
        Ok(self
            .own_list("/user/gpg_keys")?
            .iter()
            .map(|v| GpgKey {
                id: v["id"].as_i64().unwrap_or_default(),
                name: text(&v["name"]),
                key_id: text(&v["key_id"]),
                emails: v["emails"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| text(&e["email"]))
                    .collect(),
                expires: v["expires_at"].as_str().map(time_millis),
            })
            .collect())
    }

    /// Adds a GPG key: a public key only.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn add_gpg_key(&self, title: &str, key: &str) -> Result<(), AppError> {
        if !valid_title(title) {
            return Err(bad("title"));
        }
        if !valid_gpg_key(key) {
            return Err(bad("key"));
        }
        let body = json!({ "name": title.trim(), "armored_public_key": key.trim() });
        self.write::<Value>("POST", "/user/gpg_keys", Some(&body))
            .map(drop)
    }

    /// Deletes a GPG key.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn delete_gpg_key(&self, id: i64) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &format!("/user/gpg_keys/{id}"), None)
            .map(drop)
    }
}

/// Whether GitHub refused to show something for lack of a permission: it
/// then says it does not exist.
#[must_use]
pub fn hidden(e: &AppError) -> bool {
    matches!(e.code(), ErrorCode::GitHubNotFound | ErrorCode::GitHubForbidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_gpg_key_is_refused() {
        let armor = |kind: &str| {
            format!("-----BEGIN PGP {kind} BLOCK-----\n\nAAAA\n-----END PGP {kind} BLOCK-----\n")
        };
        assert!(valid_gpg_key(&armor("PUBLIC KEY")));
        assert!(!valid_gpg_key(&armor("PRIVATE KEY")));
        let both = format!("{}{}", armor("PUBLIC KEY"), armor("PRIVATE KEY"));
        assert!(!valid_gpg_key(&format!("{both}{}", armor("PUBLIC KEY"))));
        assert!(!valid_gpg_key("AAAA"));
    }

    #[test]
    fn addresses_are_checked() {
        assert!(valid_email("a.b+c@mail.example.com"));
        for wrong in [
            "",
            "a",
            "@b.c",
            "a@b",
            "a@.b",
            "a b@c.d",
            "a@b.c, d@e.f",
            "a@b@c.d",
        ] {
            assert!(!valid_email(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_profile_is_checked() {
        let mut draft = ProfileDraft::default();
        assert!(draft.validate().is_ok());
        draft.bio = "é".repeat(MAX_BIO);
        assert!(draft.validate().is_ok());
        draft.bio.push('a');
        assert!(draft.validate().is_err());
    }
}
