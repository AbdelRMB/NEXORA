//! The pull requests of the account, wherever they are: `GET /search/issues`,
//! which has a quota of its own (30 requests a minute).

use nexora_core::AppError;
use serde::Deserialize;

use crate::client::{Client, Priority, TTL_LIST};
use crate::pulls::{Actor, Label, PullStatus};
use crate::repos::rfc3339_millis;
use crate::wire::form_value;

/// Why a pull request concerns the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Concern {
    /// Its review is asked.
    Review,
    /// The account opened it.
    Author,
    /// It is assigned to the account.
    Assigned,
}

impl Concern {
    /// Every concern, the most pressing first.
    pub const ALL: [Self; 3] = [Self::Review, Self::Author, Self::Assigned];

    const fn query(self) -> &'static str {
        match self {
            Self::Review => "is:pr is:open archived:false review-requested:@me",
            Self::Author => "is:pr is:open archived:false author:@me",
            Self::Assigned => "is:pr is:open archived:false assignee:@me",
        }
    }
}

/// A pull request found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct FoundPull {
    /// Number in its repository.
    pub number: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: String,
    /// Not ready for a review.
    #[serde(default)]
    pub draft: bool,
    /// Author.
    #[serde(default)]
    pub user: Actor,
    /// Labels.
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Comments of the conversation.
    #[serde(default)]
    pub comments: u32,
    /// Last change (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// Page on GitHub.
    #[serde(default)]
    pub html_url: String,
    /// Its repository, as an address of the API.
    #[serde(default)]
    repository_url: String,
}

impl FoundPull {
    /// `owner/name` of its repository.
    #[must_use]
    pub fn repository(&self) -> &str {
        self.repository_url
            .split_once("/repos/")
            .map_or("", |(_, name)| name)
    }

    /// Where it stands.
    #[must_use]
    pub fn status(&self) -> PullStatus {
        if self.state == "closed" {
            PullStatus::Closed
        } else if self.draft {
            PullStatus::Draft
        } else {
            PullStatus::Open
        }
    }

    /// Last change, Unix milliseconds (0 if unknown).
    #[must_use]
    pub fn updated_millis(&self) -> i64 {
        rfc3339_millis(&self.updated_at).unwrap_or(0)
    }
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    items: Vec<FoundPull>,
}

/// Lists read from the cache, at most.
const MAX_CACHED_LISTS: i64 = 60;

/// An issue or a pull request read before, from the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedSubject {
    /// `owner/name` of its repository.
    pub repository: String,
    /// Number.
    pub number: u64,
    /// A pull request, not an issue.
    pub pull: bool,
    /// Title.
    pub title: String,
    /// Last change, Unix milliseconds.
    pub updated: i64,
    /// Page on GitHub.
    pub url: String,
}

#[derive(Deserialize)]
struct RawSubject {
    #[serde(default)]
    title: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    updated_at: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawList {
    Plain(Vec<RawSubject>),
    Found { items: Vec<RawSubject> },
}

/// Reads `https://github.com/owner/name/pull/12`.
fn subject_of(raw: RawSubject) -> Option<CachedSubject> {
    let mut parts = raw.html_url.rsplit('/');
    let number = parts.next()?.parse().ok()?;
    let pull = match parts.next()? {
        "pull" => true,
        "issues" => false,
        _ => return None,
    };
    let (name, owner) = (parts.next()?, parts.next()?);
    Some(CachedSubject {
        repository: format!("{owner}/{name}"),
        number,
        pull,
        updated: rfc3339_millis(&raw.updated_at).unwrap_or(0),
        title: raw.title,
        url: raw.html_url,
    })
}

impl Client {
    /// The issues and pull requests of the lists already read, the last
    /// changed first. Nothing is asked to GitHub.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, database errors.
    pub fn cached_subjects(&self) -> Result<Vec<CachedSubject>, AppError> {
        let bodies = self.cached_lists(MAX_CACHED_LISTS)?;
        let mut known = std::collections::HashSet::new();
        // The last read list knows best.
        let mut found: Vec<CachedSubject> = bodies
            .iter()
            .filter_map(|b| serde_json::from_slice::<RawList>(b).ok())
            .flat_map(|list| match list {
                RawList::Plain(items) | RawList::Found { items } => items,
            })
            .filter_map(subject_of)
            .filter(|s| known.insert((s.repository.to_lowercase(), s.number)))
            .collect();
        found.sort_by_key(|s| std::cmp::Reverse(s.updated));
        Ok(found)
    }

    /// The open pull requests that concern the account, most recently
    /// updated first (100 at most).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn my_pulls(&self, p: Priority, concern: Concern, force: bool) -> Result<Vec<FoundPull>, AppError> {
        let path = format!(
            "/search/issues?q={}&sort=updated&order=desc&per_page=100",
            form_value(concern.query())
        );
        self.get::<Found>(p, &path, TTL_LIST, force)
            .map(|(found, _)| found.items)
    }
}
