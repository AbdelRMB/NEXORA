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

impl Client {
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
