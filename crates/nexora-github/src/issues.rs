//! Issues: lists, details, events, creation and changes. Comments, labels
//! and milestones are shared with the pull requests ([`crate::pulls`]):
//! for GitHub, a pull request is an issue too.

use nexora_core::{AppError, ErrorCode};
use serde::{Deserialize, Deserializer};

use crate::client::{Client, Priority, TTL_BRANCH, TTL_LIST};
use crate::pulls::{Actor, Label, MAX_BODY, Milestone, PullMeta, PullState, bad, valid_title};
use crate::repos::{repo_path, rfc3339_millis};

/// Pages read at most for a list: GitHub mixes the pull requests in, so
/// more are read than for the pull requests alone.
const MAX_ISSUE_PAGES: usize = 5;
/// Pages read at most for the events of an issue.
const MAX_EVENT_PAGES: usize = 3;

/// Where an issue stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueStatus {
    /// Open.
    Open,
    /// Closed as completed.
    Completed,
    /// Closed as not planned, or as a duplicate.
    NotPlanned,
}

/// Why an issue is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    /// Done.
    Completed,
    /// Will not be done.
    NotPlanned,
}

impl CloseReason {
    /// The value GitHub expects.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::NotPlanned => "not_planned",
        }
    }
}

/// Whether a field is there, whatever it holds.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Option::<serde::de::IgnoredAny>::deserialize(d).map(|v| v.is_some())
}

/// An issue.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Issue {
    /// Number.
    pub number: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: String,
    /// `completed`, `not_planned`, `duplicate`, `reopened`.
    #[serde(default)]
    pub state_reason: Option<String>,
    /// Author.
    #[serde(default)]
    pub user: Actor,
    /// Description, Markdown.
    #[serde(default)]
    pub body: Option<String>,
    /// Labels.
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Assignees.
    #[serde(default)]
    pub assignees: Vec<Actor>,
    /// Milestone, if any.
    #[serde(default)]
    pub milestone: Option<Milestone>,
    /// Number of comments.
    #[serde(default)]
    pub comments: u32,
    /// Only people with push access may comment.
    #[serde(default)]
    pub locked: bool,
    /// Creation (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Last change (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// Page on GitHub.
    #[serde(default)]
    pub html_url: String,
    /// REST identifier (sub-issues).
    #[serde(default)]
    pub id: u64,
    /// GraphQL identifier (pin, transfer, deletion).
    #[serde(default)]
    pub node_id: String,
    /// Its type, in an organization that has some.
    #[serde(default, rename = "type")]
    pub issue_type: Option<crate::issue_admin::IssueType>,
    /// Its sub-issues, counted.
    #[serde(default)]
    pub sub_issues_summary: Option<crate::issue_admin::SubIssues>,
    /// In fact a pull request, which GitHub lists with the issues.
    #[serde(default, rename = "pull_request", deserialize_with = "present")]
    pub is_pull: bool,
}

impl Issue {
    /// Where it stands.
    #[must_use]
    pub fn status(&self) -> IssueStatus {
        if self.state != "closed" {
            return IssueStatus::Open;
        }
        match self.state_reason.as_deref() {
            Some("not_planned" | "duplicate") => IssueStatus::NotPlanned,
            _ => IssueStatus::Completed,
        }
    }

    /// Last change, Unix milliseconds (0 if unknown).
    #[must_use]
    pub fn updated_millis(&self) -> i64 {
        rfc3339_millis(&self.updated_at).unwrap_or(0)
    }

    /// Creation, Unix milliseconds (0 if unknown).
    #[must_use]
    pub fn created_millis(&self) -> i64 {
        rfc3339_millis(&self.created_at).unwrap_or(0)
    }

    /// Its labels, assignees and milestone.
    #[must_use]
    pub fn meta(&self) -> PullMeta {
        PullMeta {
            reviewers: Vec::new(),
            labels: self.labels.iter().map(|l| l.name.clone()).collect(),
            assignees: self.assignees.iter().map(|a| a.login.clone()).collect(),
            milestone: self.milestone.as_ref().map(|m| m.number),
        }
    }
}

/// Filters applied to a list of issues.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueFilter {
    /// Only those opened by this login (empty: anyone).
    pub author: String,
    /// Only those assigned to this login (empty: anyone).
    pub assignee: String,
    /// Only those with this label (empty: any).
    pub label: String,
    /// Words to find in the title, the number or the author (case ignored).
    pub text: String,
}

impl IssueFilter {
    /// Whether `issue` passes the filter.
    #[must_use]
    pub fn matches(&self, issue: &Issue) -> bool {
        if !self.author.is_empty() && !issue.user.login.eq_ignore_ascii_case(&self.author) {
            return false;
        }
        if !self.assignee.is_empty()
            && !issue
                .assignees
                .iter()
                .any(|a| a.login.eq_ignore_ascii_case(&self.assignee))
        {
            return false;
        }
        if !self.label.is_empty() && !issue.labels.iter().any(|l| l.name == self.label) {
            return false;
        }
        let text = self.text.trim().to_lowercase();
        text.is_empty()
            || issue.number.to_string() == text.trim_start_matches('#')
            || issue.title.to_lowercase().contains(&text)
            || issue.user.login.to_lowercase().contains(&text)
    }
}

/// The titles of a renamed issue.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Rename {
    /// Before.
    #[serde(default)]
    pub from: String,
    /// After.
    #[serde(default)]
    pub to: String,
}

/// Something that happened to an issue (closed, labelled, assigned…).
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct IssueEvent {
    /// What, as GitHub names it (`closed`, `labeled`, `renamed`…).
    #[serde(default)]
    pub event: String,
    /// Who did it; none when the account is gone.
    #[serde(default)]
    pub actor: Option<Actor>,
    /// When (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// The label added or removed.
    #[serde(default)]
    pub label: Option<Label>,
    /// The person assigned or unassigned.
    #[serde(default)]
    pub assignee: Option<Actor>,
    /// The milestone set or removed.
    #[serde(default)]
    pub milestone: Option<Milestone>,
    /// The titles, when renamed.
    #[serde(default)]
    pub rename: Option<Rename>,
    /// Why it was closed.
    #[serde(default)]
    pub state_reason: Option<String>,
}

/// An issue to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewIssue {
    /// Title.
    pub title: String,
    /// Description (Markdown), may be empty.
    pub body: String,
    /// Labels, assignees and milestone (reviewers are ignored).
    pub meta: PullMeta,
}

impl NewIssue {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if !valid_title(&self.title) {
            return Err(bad("title"));
        }
        if self.body.chars().count() > MAX_BODY {
            return Err(bad("body"));
        }
        self.meta.validate()
    }
}

/// The changes of an issue: `None` keeps a field as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueEdit {
    /// New title.
    pub title: Option<String>,
    /// New description (Markdown).
    pub body: Option<String>,
}

impl IssueEdit {
    /// Whether nothing changes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.title.is_none() && self.body.is_none()
    }

    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if self.title.as_deref().is_some_and(|t| !valid_title(t)) {
            return Err(bad("title"));
        }
        if self.body.as_deref().is_some_and(|b| b.chars().count() > MAX_BODY) {
            return Err(bad("body"));
        }
        Ok(())
    }
}

pub(crate) fn issue_path(owner: &str, name: &str, number: u64) -> Result<String, AppError> {
    if number == 0 {
        return Err(bad("number"));
    }
    Ok(format!("{}/issues/{number}", repo_path(owner, name)?))
}

pub(crate) fn no_answer() -> AppError {
    AppError::new(ErrorCode::GitHubUnavailable)
}

impl Client {
    /// The issues of a repository, most recently updated first, without the
    /// pull requests GitHub mixes in (500 of both at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_NOT_FOUND` (parameter `gone` when the
    /// issues of the repository are disabled), `GITHUB_*`.
    pub fn issues(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        state: PullState,
        force: bool,
    ) -> Result<Vec<Issue>, AppError> {
        let path = format!(
            "{}/issues?state={}&sort=updated&direction=desc",
            repo_path(owner, name)?,
            state.as_str()
        );
        let (mut list, _): (Vec<Issue>, _) = self.get_pages(p, &path, TTL_LIST, force, MAX_ISSUE_PAGES)?;
        list.retain(|i| !i.is_pull);
        Ok(list)
    }

    /// An issue.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn issue(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Issue, AppError> {
        let path = issue_path(owner, name, number)?;
        self.get(p, &path, TTL_BRANCH, force).map(|(issue, _)| issue)
    }

    /// What happened to an issue, oldest first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn issue_events(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<IssueEvent>, AppError> {
        let path = format!("{}/events", issue_path(owner, name, number)?);
        self.get_pages(p, &path, TTL_BRANCH, force, MAX_EVENT_PAGES)
            .map(|(list, _)| list)
    }

    /// Opens an issue. GitHub ignores the labels, assignees and milestone
    /// of an account without push access.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn create_issue(&self, owner: &str, name: &str, new: &NewIssue) -> Result<Issue, AppError> {
        new.validate()?;
        let path = format!("{}/issues", repo_path(owner, name)?);
        let mut body = serde_json::json!({ "title": new.title.trim(), "body": new.body });
        if !new.meta.labels.is_empty() {
            body["labels"] = serde_json::json!(new.meta.labels);
        }
        if !new.meta.assignees.is_empty() {
            body["assignees"] = serde_json::json!(new.meta.assignees);
        }
        if let Some(milestone) = new.meta.milestone {
            body["milestone"] = milestone.into();
        }
        self.write("POST", &path, Some(&body))?.ok_or_else(no_answer)
    }

    /// Changes the title or the description of an issue.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn edit_issue(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        edit: &IssueEdit,
    ) -> Result<Issue, AppError> {
        edit.validate()?;
        let path = issue_path(owner, name, number)?;
        let mut body = serde_json::Map::new();
        if let Some(title) = &edit.title {
            body.insert("title".into(), title.trim().into());
        }
        if let Some(text) = &edit.body {
            body.insert("body".into(), text.as_str().into());
        }
        self.write("PATCH", &path, Some(&serde_json::Value::Object(body)))?
            .ok_or_else(no_answer)
    }

    /// Closes an issue for `reason`, or reopens it (`None`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn close_issue(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        reason: Option<CloseReason>,
    ) -> Result<Issue, AppError> {
        let path = issue_path(owner, name, number)?;
        let body = match reason {
            Some(reason) => serde_json::json!({ "state": "closed", "state_reason": reason.as_str() }),
            None => serde_json::json!({ "state": "open", "state_reason": "reopened" }),
        };
        self.write("PATCH", &path, Some(&body))?.ok_or_else(no_answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(json: serde_json::Value) -> Issue {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn the_status_reads_the_reason_of_a_closed_issue() {
        let of = |state: &str, reason: Option<&str>| {
            issue(serde_json::json!({"number": 1, "state": state, "state_reason": reason})).status()
        };
        assert_eq!(of("open", None), IssueStatus::Open);
        assert_eq!(of("open", Some("reopened")), IssueStatus::Open);
        assert_eq!(of("closed", None), IssueStatus::Completed);
        assert_eq!(of("closed", Some("completed")), IssueStatus::Completed);
        assert_eq!(of("closed", Some("not_planned")), IssueStatus::NotPlanned);
        assert_eq!(of("closed", Some("duplicate")), IssueStatus::NotPlanned);
    }

    #[test]
    fn a_pull_request_is_told_from_an_issue() {
        assert!(!issue(serde_json::json!({"number": 1})).is_pull);
        assert!(!issue(serde_json::json!({"number": 1, "pull_request": null})).is_pull);
        assert!(issue(serde_json::json!({"number": 1, "pull_request": {"url": "x"}})).is_pull);
    }

    #[test]
    fn filters_match_author_assignee_label_and_text() {
        let i = issue(serde_json::json!({
            "number": 12, "title": "Zoom is lost", "user": {"login": "octo"},
            "labels": [{"name": "bug"}], "assignees": [{"login": "Ann"}],
        }));
        let f = |author: &str, assignee: &str, label: &str, text: &str| {
            IssueFilter {
                author: author.into(),
                assignee: assignee.into(),
                label: label.into(),
                text: text.into(),
            }
            .matches(&i)
        };
        assert!(f("", "", "", ""));
        assert!(f("OCTO", "ann", "bug", "zoom"));
        assert!(!f("ann", "", "", ""));
        assert!(!f("", "octo", "", ""));
        assert!(!f("", "", "docs", ""));
        assert!(f("", "", "", "#12"));
        assert!(!f("", "", "", "#1"));
        assert!(f("", "", "", " octo "));
    }

    #[test]
    fn a_new_issue_is_checked() {
        let new = |title: &str, labels: &[&str]| NewIssue {
            title: title.into(),
            meta: PullMeta {
                labels: labels.iter().map(ToString::to_string).collect(),
                ..PullMeta::default()
            },
            ..NewIssue::default()
        };
        assert!(new("A title", &["bug"]).validate().is_ok());
        for wrong in [new("  ", &[]), new("a\nb", &[]), new("ok", &[""])] {
            assert_eq!(wrong.validate().unwrap_err().code(), ErrorCode::InvalidArgument);
        }
    }
}
