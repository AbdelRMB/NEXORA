//! The notifications of the account: the inbox, marking threads read or
//! done, and unsubscribing.

use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

use nexora_core::AppError;
use nexora_core::clock::civil_from_days;

use crate::client::{Client, Priority};
use crate::pulls::{bad, time_millis};
use crate::repos::repo_path;

/// GitHub asks not to read the inbox more often.
const TTL_INBOX: Duration = Duration::from_secs(60);
/// Pages read: GitHub gives 50 threads a page.
const INBOX_PAGES: usize = 6;

/// What a thread is about.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Subject {
    /// Its title.
    #[serde(default)]
    pub title: String,
    /// Its address in the API; none for a workflow run or a discussion.
    #[serde(default)]
    pub url: Option<String>,
    /// `PullRequest`, `Issue`, `Release`, `CheckSuite`, `Discussion`…
    #[serde(default, rename = "type")]
    pub kind: String,
}

/// The repository of a thread.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ThreadRepository {
    /// `owner/name`.
    #[serde(default)]
    pub full_name: String,
}

/// A thread of the inbox.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Notification {
    /// Its identifier.
    pub id: String,
    /// Not read since its last change.
    #[serde(default)]
    pub unread: bool,
    /// Why it was received (`mention`, `review_requested`…).
    #[serde(default)]
    pub reason: String,
    /// Last change (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// What it is about.
    #[serde(default)]
    pub subject: Subject,
    /// Where.
    #[serde(default)]
    pub repository: ThreadRepository,
}

/// What a thread leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subjects {
    /// A pull request.
    Pull(u64),
    /// An issue.
    Issue(u64),
    /// A release, by identifier.
    Release(u64),
    /// A commit.
    Commit(String),
    /// The workflow runs: GitHub does not say which one.
    Runs,
    /// The discussions: GitHub does not say which one.
    Discussions,
    /// Anything else of the repository.
    Repository,
}

impl Notification {
    /// When it changed last, Unix milliseconds.
    #[must_use]
    pub fn at(&self) -> i64 {
        time_millis(&self.updated_at)
    }

    /// What it leads to.
    #[must_use]
    pub fn target(&self) -> Subjects {
        let last = self
            .subject
            .url
            .as_deref()
            .and_then(|u| u.rsplit('/').next())
            .unwrap_or_default();
        let number = last.parse::<u64>().ok().filter(|n| *n > 0);
        match (self.subject.kind.as_str(), number) {
            ("PullRequest", Some(n)) => Subjects::Pull(n),
            ("Issue", Some(n)) => Subjects::Issue(n),
            ("Release", Some(n)) => Subjects::Release(n),
            ("Commit", _) if crate::repos::is_sha(last) => Subjects::Commit(last.to_string()),
            ("CheckSuite" | "WorkflowRun", _) => Subjects::Runs,
            ("Discussion", _) => Subjects::Discussions,
            _ => Subjects::Repository,
        }
    }

    /// Its page on GitHub; none when the repository has no valid name.
    #[must_use]
    pub fn web_url(&self) -> Option<String> {
        let (owner, name) = self.repository.full_name.split_once('/')?;
        repo_path(owner, name).ok()?;
        let page = nexora_core::github_host::current().page(&format!("{owner}/{name}"));
        Some(match self.target() {
            Subjects::Pull(n) => format!("{page}/pull/{n}"),
            Subjects::Issue(n) => format!("{page}/issues/{n}"),
            Subjects::Release(_) => format!("{page}/releases"),
            Subjects::Commit(sha) => format!("{page}/commit/{sha}"),
            Subjects::Runs => format!("{page}/actions"),
            Subjects::Discussions => format!("{page}/discussions"),
            Subjects::Repository => page,
        })
    }
}

/// `millis` as GitHub writes a time.
#[must_use]
pub fn rfc3339(millis: i64) -> String {
    let secs = millis.div_euclid(1000);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

fn thread_path(id: &str) -> Result<String, AppError> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad("id"));
    }
    Ok(format!("/notifications/threads/{id}"))
}

impl Client {
    /// The inbox, most recent first; `all`: the threads already read too.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`; `GITHUB_FORBIDDEN` for a token that cannot read it.
    pub fn notifications(&self, all: bool, force: bool) -> Result<Vec<Notification>, AppError> {
        self.get_pages(
            Priority::View,
            &format!("/notifications?all={all}"),
            TTL_INBOX,
            force,
            INBOX_PAGES,
        )
        .map(|(list, _)| list)
    }

    /// Marks a thread read.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn read_thread(&self, id: &str) -> Result<(), AppError> {
        self.write::<Value>("PATCH", &thread_path(id)?, None).map(drop)
    }

    /// Marks a thread done: it leaves the inbox.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn finish_thread(&self, id: &str) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &thread_path(id)?, None).map(drop)
    }

    /// Unsubscribes from a thread, until the account takes part in it or is
    /// mentioned again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn unsubscribe_thread(&self, id: &str) -> Result<(), AppError> {
        self.write::<Value>("DELETE", &format!("{}/subscription", thread_path(id)?), None)
            .map(drop)
    }

    /// Marks read every thread changed up to `until` (Unix milliseconds),
    /// of the repository `owner/name` or of all of them. What came later
    /// stays unread.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn read_all_threads(&self, repository: Option<&str>, until: i64) -> Result<(), AppError> {
        let path = match repository {
            None => "/notifications".to_string(),
            Some(full) => {
                let (owner, name) = full.split_once('/').ok_or_else(|| bad("repository"))?;
                format!("{}/notifications", repo_path(owner, name)?)
            }
        };
        self.write::<Value>("PUT", &path, Some(&json!({ "last_read_at": rfc3339(until) })))
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread(kind: &str, url: Option<&str>) -> Notification {
        Notification {
            subject: Subject {
                kind: kind.into(),
                url: url.map(String::from),
                ..Subject::default()
            },
            repository: ThreadRepository {
                full_name: "octo/app".into(),
            },
            ..Notification::default()
        }
    }

    #[test]
    fn a_thread_leads_to_its_subject() {
        let api = "https://api.github.com/repos/octo/app";
        let pull = thread("PullRequest", Some(&format!("{api}/pulls/12")));
        assert_eq!(pull.target(), Subjects::Pull(12));
        assert_eq!(
            pull.web_url().as_deref(),
            Some("https://github.com/octo/app/pull/12")
        );
        assert_eq!(
            thread("Issue", Some(&format!("{api}/issues/7"))).target(),
            Subjects::Issue(7)
        );
        assert_eq!(thread("CheckSuite", None).target(), Subjects::Runs);
        assert_eq!(thread("Discussion", None).target(), Subjects::Discussions);
        // An address that does not decode still leads to the repository.
        assert_eq!(
            thread("Issue", Some("javascript:x")).target(),
            Subjects::Repository
        );
        let mut hostile = thread("Issue", None);
        hostile.repository.full_name = "octo/../evil".into();
        assert_eq!(hostile.web_url(), None);
    }

    #[test]
    fn times_are_written_as_they_are_read() {
        for at in [
            "1970-01-01T00:00:00Z",
            "2024-02-29T23:59:59Z",
            "2026-12-23T08:05:09Z",
        ] {
            assert_eq!(rfc3339(time_millis(at)), at);
        }
        assert!(thread_path("123").is_ok());
        for id in ["", "../1", "1a"] {
            assert!(thread_path(id).is_err(), "{id}");
        }
    }
}
