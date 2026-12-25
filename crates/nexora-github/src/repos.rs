//! Repositories: metadata, access, branches, comparisons, lists, writes.

use std::sync::OnceLock;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use nexora_db::DbResultExt;
use nexora_db::queries::github as q;
use regex::Regex;
use serde::Deserialize;
use serde_json::json;

use crate::client::{Client, Priority, TTL_BRANCH, TTL_LIST, TTL_REPOSITORY, TTL_USER};
use crate::wire;

/// Whether the connected account reaches a repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    /// Readable.
    Accessible,
    /// Deleted, or private without access.
    NotFound,
    /// Access refused.
    Forbidden,
    /// The organisation restricts OAuth applications.
    OrgRestricted,
    /// GitHub could not be reached.
    Network,
    /// Not checked yet.
    Unknown,
}

impl Access {
    /// Its stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Access::Accessible => "accessible",
            Access::NotFound => "not_found",
            Access::Forbidden => "forbidden",
            Access::OrgRestricted => "org_restricted",
            Access::Network => "network",
            Access::Unknown => "unknown",
        }
    }

    /// What an error says of the repository; `Unknown` when it says
    /// nothing (not connected, quota).
    #[must_use]
    pub fn of(e: &AppError) -> Self {
        match e.code() {
            ErrorCode::GitHubNotFound => Access::NotFound,
            ErrorCode::GitHubForbidden => Access::Forbidden,
            ErrorCode::GitHubOrgRestricted => Access::OrgRestricted,
            ErrorCode::GitHubOffline | ErrorCode::GitHubUnavailable => Access::Network,
            _ => Access::Unknown,
        }
    }
}

/// The owner of a repository.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Owner {
    /// Login.
    #[serde(default)]
    pub login: String,
    /// `User` or `Organization`.
    #[serde(default, rename = "type")]
    pub kind: String,
}

/// The repository a fork comes from.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Parent {
    /// `owner/name`.
    #[serde(default)]
    pub full_name: String,
    /// HTTPS clone URL.
    #[serde(default)]
    pub clone_url: String,
}

/// What the account may do.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Permissions {
    /// Administration.
    #[serde(default)]
    pub admin: bool,
    /// Push.
    #[serde(default)]
    pub push: bool,
}

/// A repository as the API describes it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "as GitHub describes it")]
pub struct Repository {
    /// ID.
    #[serde(default)]
    pub id: i64,
    /// Name.
    #[serde(default)]
    pub name: String,
    /// `owner/name`.
    #[serde(default)]
    pub full_name: String,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Private.
    #[serde(default)]
    pub private: bool,
    /// `public`, `private` or `internal`.
    #[serde(default)]
    pub visibility: Option<String>,
    /// Default branch.
    #[serde(default)]
    pub default_branch: Option<String>,
    /// A fork.
    #[serde(default)]
    pub fork: bool,
    /// Archived.
    #[serde(default)]
    pub archived: bool,
    /// Disabled.
    #[serde(default)]
    pub disabled: bool,
    /// Stars.
    #[serde(default, rename = "stargazers_count")]
    pub stars: i64,
    /// Open issues and pull requests.
    #[serde(default, rename = "open_issues_count")]
    pub open_issues: i64,
    /// Last push (RFC 3339).
    #[serde(default)]
    pub pushed_at: Option<String>,
    /// Page on GitHub.
    #[serde(default)]
    pub html_url: String,
    /// HTTPS clone URL.
    #[serde(default)]
    pub clone_url: String,
    /// SSH clone URL.
    #[serde(default)]
    pub ssh_url: String,
    /// Owner.
    #[serde(default)]
    pub owner: Owner,
    /// Parent of a fork.
    #[serde(default)]
    pub parent: Option<Parent>,
    /// What the account may do.
    #[serde(default)]
    pub permissions: Permissions,
    /// Merge commits accepted (sent to those who may push).
    #[serde(default)]
    pub allow_merge_commit: Option<bool>,
    /// Squash merges accepted.
    #[serde(default)]
    pub allow_squash_merge: Option<bool>,
    /// Rebase merges accepted.
    #[serde(default)]
    pub allow_rebase_merge: Option<bool>,
    /// Auto-merge can be asked.
    #[serde(default)]
    pub allow_auto_merge: Option<bool>,
    /// GitHub deletes the branch of a merged pull request itself.
    #[serde(default)]
    pub delete_branch_on_merge: Option<bool>,
    /// Forks.
    #[serde(default, rename = "forks_count")]
    pub forks: i64,
    /// Accounts that watch it (sent for one repository, not in a list).
    #[serde(default, rename = "subscribers_count")]
    pub watchers: i64,
    /// Topics.
    #[serde(default)]
    pub topics: Vec<String>,
    /// Its site.
    #[serde(default)]
    pub homepage: Option<String>,
    /// Its licence.
    #[serde(default)]
    pub license: Option<License>,
    /// Other repositories can be made from it.
    #[serde(default)]
    pub is_template: bool,
    /// Issues are on.
    #[serde(default)]
    pub has_issues: bool,
    /// The wiki is on.
    #[serde(default)]
    pub has_wiki: bool,
    /// Discussions are on.
    #[serde(default)]
    pub has_discussions: bool,
    /// Projects are on.
    #[serde(default)]
    pub has_projects: bool,
}

/// The licence of a repository.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct License {
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Its SPDX identifier, `NOASSERTION` when GitHub does not know it.
    #[serde(default)]
    pub spdx_id: Option<String>,
}

impl Repository {
    /// `public`, `private` or `internal`.
    #[must_use]
    pub fn visibility(&self) -> &str {
        match self.visibility.as_deref() {
            Some(v) if !v.is_empty() => v,
            _ if self.private => "private",
            _ => "public",
        }
    }
}

/// The result of a comparison.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Comparison {
    /// `identical`, `ahead`, `behind`, `diverged`.
    #[serde(default)]
    pub status: String,
    /// Commits of `head` missing from `base`.
    #[serde(default)]
    pub ahead_by: i64,
    /// Commits of `base` missing from `head`.
    #[serde(default)]
    pub behind_by: i64,
}

/// An organisation of the account.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Organization {
    /// Login.
    #[serde(default)]
    pub login: String,
    /// Avatar.
    #[serde(default)]
    pub avatar_url: String,
}

/// A repository to create.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewRepository {
    /// Organisation; empty for the account.
    pub org: String,
    /// Name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Private.
    pub private: bool,
    /// Starts with a README (implied by the two below).
    pub readme: bool,
    /// A `.gitignore` template of GitHub (empty: none).
    pub gitignore: String,
    /// A licence of GitHub, by key (empty: none).
    pub license: String,
}

/// A person who can be credited as co-author.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Collaborator {
    /// ID.
    #[serde(default)]
    pub id: i64,
    /// Login.
    #[serde(default)]
    pub login: String,
}

/// An address of the account.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Email {
    /// Address.
    #[serde(default)]
    pub email: String,
    /// Primary.
    #[serde(default)]
    pub primary: bool,
    /// Verified.
    #[serde(default)]
    pub verified: bool,
}

fn name_part() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::expect_used, reason = "constant pattern")]
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$").expect("valid pattern"))
}

/// Checks an owner or repository name before it is put in a URL.
///
/// # Errors
///
/// `INVALID_ARGUMENT`.
pub fn valid_name(s: &str) -> Result<(), AppError> {
    if !name_part().is_match(s) || s == "." || s == ".." {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "name"));
    }
    Ok(())
}

/// The cache key of a repository: `github.com/owner/name` on github.com, lower case.
#[must_use]
pub fn key(owner: &str, name: &str) -> String {
    format!("{}/{owner}/{name}", nexora_core::github_host::current().name()).to_lowercase()
}

/// The private address GitHub accepts for a user.
#[must_use]
pub fn no_reply_email(id: i64, login: &str) -> String {
    format!("{id}+{login}@{}", nexora_core::github_host::current().no_reply())
}

pub(crate) fn repo_path(owner: &str, name: &str) -> Result<String, AppError> {
    valid_name(owner)?;
    valid_name(name)?;
    Ok(format!("/repos/{owner}/{name}"))
}

pub(crate) fn is_sha(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Parses an RFC 3339 time (`2024-05-01T10:00:00Z`) into Unix milliseconds.
#[allow(clippy::many_single_char_names, reason = "date arithmetic")]
pub(crate) fn rfc3339_millis(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || !s.ends_with('Z') {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    // Days from civil (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + mi * 60 + se) * 1000)
}

impl Client {
    /// Reads a repository and records what is known of it: its metadata,
    /// or why it cannot be reached. A renamed or transferred repository
    /// keeps its key and records its new name.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`, database errors.
    pub fn repository(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        force: bool,
    ) -> Result<Repository, AppError> {
        let path = repo_path(owner, name)?;
        let repo_key = key(owner, name);
        let now = self.now();
        let repo: Repository = match self.get(p, &path, TTL_REPOSITORY, force) {
            Ok((repo, _)) => repo,
            Err(e) => {
                let access = Access::of(&e);
                if access != Access::Unknown {
                    let params = q::SetGitHubRepositoryAccessParams {
                        repo_key,
                        access: access.as_str().to_string(),
                        checked_at: now,
                    };
                    self.db()
                        .write(|tx| q::set_github_repository_access(tx, &params).db())?;
                }
                return Err(e);
            }
        };
        self.keep_repository(owner, name, &repo)?;
        Ok(repo)
    }

    /// Keeps what GitHub says of the repository known as `owner/name`.
    pub(crate) fn keep_repository(&self, owner: &str, name: &str, repo: &Repository) -> Result<(), AppError> {
        let renamed = if repo.full_name.eq_ignore_ascii_case(&format!("{owner}/{name}")) {
            String::new()
        } else {
            repo.full_name.clone()
        };
        let params = q::UpsertGitHubRepositoryParams {
            repo_key: key(owner, name),
            full_name: repo.full_name.clone(),
            description: repo.description.clone().unwrap_or_default(),
            visibility: repo.visibility().to_string(),
            default_branch: repo.default_branch.clone().unwrap_or_default(),
            is_fork: i64::from(repo.fork),
            parent_full_name: repo
                .parent
                .as_ref()
                .map_or_else(String::new, |p| p.full_name.clone()),
            is_archived: i64::from(repo.archived || repo.disabled),
            stars: repo.stars,
            open_issues: repo.open_issues,
            pushed_at: repo.pushed_at.as_deref().and_then(rfc3339_millis).unwrap_or(0),
            html_url: repo.html_url.clone(),
            can_push: i64::from(repo.permissions.push),
            access: Access::Accessible.as_str().to_string(),
            renamed_to: renamed,
            checked_at: self.now(),
        };
        self.db()
            .write(|tx| q::upsert_github_repository(tx, &params).db())
    }

    /// The commit of a branch on GitHub.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn branch_head(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        branch: &str,
        force: bool,
    ) -> Result<String, AppError> {
        #[derive(Deserialize, Default)]
        struct Commit {
            #[serde(default)]
            sha: String,
        }
        #[derive(Deserialize, Default)]
        struct Branch {
            #[serde(default)]
            commit: Commit,
        }
        if branch.is_empty() || branch.len() > 255 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "branch"));
        }
        let path = format!(
            "{}/branches/{}",
            repo_path(owner, name)?,
            wire::path_segment(branch)
        );
        let (b, _): (Branch, _) = self.get(p, &path, TTL_BRANCH, force)?;
        Ok(b.commit.sha)
    }

    /// Compares two commits known to GitHub.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn compare(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        base: &str,
        head: &str,
    ) -> Result<Comparison, AppError> {
        let path = repo_path(owner, name)?;
        if !is_sha(base) || !is_sha(head) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "sha"));
        }
        let path = format!("{path}/compare/{base}...{head}?per_page=1");
        self.get(p, &path, TTL_REPOSITORY, false).map(|(c, _)| c)
    }

    /// The repositories of the account and of its organisations (1 000 at
    /// most).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn user_repositories(&self, force: bool) -> Result<Vec<Repository>, AppError> {
        self.get_pages(
            Priority::View,
            "/user/repos?sort=pushed&affiliation=owner,collaborator,organization_member",
            TTL_LIST,
            force,
            crate::MAX_PAGES,
        )
        .map(|(list, _)| list)
    }

    /// The organisations of the account.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn organizations(&self) -> Result<Vec<Organization>, AppError> {
        self.get_pages(Priority::View, "/user/orgs", TTL_LIST, false, 2)
            .map(|(list, _)| list)
    }

    /// Creates a repository, empty unless it starts with files.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn create_repository(&self, r: &NewRepository) -> Result<Repository, AppError> {
        valid_name(&r.name)?;
        let path = if r.org.is_empty() {
            "/user/repos".to_string()
        } else {
            valid_name(&r.org)?;
            format!("/orgs/{}/repos", r.org)
        };
        if r.description.chars().count() > 350 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "description"));
        }
        let mut body = json!({"name": r.name, "description": r.description, "private": r.private});
        if r.readme || !r.gitignore.is_empty() || !r.license.is_empty() {
            body["auto_init"] = json!(true);
        }
        for (field, value) in [
            ("gitignore_template", &r.gitignore),
            ("license_template", &r.license),
        ] {
            if !value.is_empty() {
                valid_name(value)?;
                body[field] = json!(value);
            }
        }
        self.write("POST", &path, Some(&body))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Creates a repository from the template `owner/name`, with its files
    /// but not its history; `all_branches`: not only the default one. The
    /// first files of `r` are those of the template.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn create_from_template(
        &self,
        owner: &str,
        name: &str,
        r: &NewRepository,
        all_branches: bool,
    ) -> Result<Repository, AppError> {
        valid_name(&r.name)?;
        if r.description.chars().count() > 350 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "description"));
        }
        let mut body = json!({
            "name": r.name,
            "description": r.description,
            "private": r.private,
            "include_all_branches": all_branches,
        });
        if !r.org.is_empty() {
            valid_name(&r.org)?;
            body["owner"] = json!(r.org);
        }
        self.write(
            "POST",
            &format!("{}/generate", repo_path(owner, name)?),
            Some(&body),
        )?
        .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Forks a repository into the account (or an organisation) and waits
    /// until GitHub created it, a minute at most.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn fork(&self, owner: &str, name: &str, org: &str) -> Result<Repository, AppError> {
        let path = repo_path(owner, name)?;
        let mut body = json!({"default_branch_only": false});
        if !org.is_empty() {
            valid_name(org)?;
            body["organization"] = json!(org);
        }
        let fork: Repository = self
            .write("POST", &format!("{path}/forks"), Some(&body))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))?;
        // The fork is created asynchronously.
        let deadline = self.now().saturating_add(60_000);
        while self.now() < deadline {
            let found: Result<(serde_json::Value, _), _> = self.get(
                Priority::User,
                &format!("/repos/{}", fork.full_name),
                Duration::ZERO,
                true,
            );
            if found.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Ok(fork)
    }

    /// Brings the commits of the parent into a branch of a fork.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn merge_upstream(&self, owner: &str, name: &str, branch: &str) -> Result<(), AppError> {
        let path = repo_path(owner, name)?;
        self.write::<serde_json::Value>(
            "POST",
            &format!("{path}/merge-upstream"),
            Some(&json!({"branch": branch})),
        )
        .map(|_| ())
    }

    /// The collaborators of a repository (300 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn collaborators(&self, owner: &str, name: &str) -> Result<Vec<Collaborator>, AppError> {
        let path = format!("{}/collaborators", repo_path(owner, name)?);
        self.get_pages(Priority::View, &path, TTL_LIST, false, 3)
            .map(|(list, _)| list)
    }

    /// The addresses of the account (scope `user:email`).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn emails(&self) -> Result<Vec<Email>, AppError> {
        self.get(Priority::View, "/user/emails", TTL_USER, false)
            .map(|(list, _)| list)
    }

    /// A `.gitignore` template (`Rust`, `Node`…).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn gitignore_template(&self, name: &str) -> Result<String, AppError> {
        #[derive(Deserialize, Default)]
        struct Template {
            #[serde(default)]
            source: String,
        }
        valid_name(name)?;
        let (t, _): (Template, _) = self.get(
            Priority::User,
            &format!("/gitignore/templates/{name}"),
            Duration::from_hours(24),
            false,
        )?;
        Ok(t.source)
    }

    /// A licence text (`mit`, `apache-2.0`…), placeholders left in place.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn license_template(&self, key: &str) -> Result<String, AppError> {
        #[derive(Deserialize, Default)]
        struct Template {
            #[serde(default)]
            body: String,
        }
        valid_name(key)?;
        let (t, _): (Template, _) = self.get(
            Priority::User,
            &format!("/licenses/{key}"),
            Duration::from_hours(24),
            false,
        )?;
        Ok(t.body)
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn names_keys_and_times() {
        assert!(valid_name("NEXORA").is_ok());
        assert!(valid_name("a.b-c_d").is_ok());
        for bad in ["", ".", "..", "-x", "a/b", "a b", "é"] {
            assert!(valid_name(bad).is_err(), "{bad}");
        }
        assert_eq!(key("Owner", "Repo"), "github.com/owner/repo");
        assert_eq!(no_reply_email(42, "me"), "42+me@users.noreply.github.com");
        assert!(is_sha(&"a".repeat(40)));
        assert!(!is_sha(&"A".repeat(40)));
        assert_eq!(rfc3339_millis("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_millis("2024-03-01T12:30:15Z"), Some(1_709_296_215_000));
        assert_eq!(rfc3339_millis("nope"), None);
    }
}
