//! Pull requests: lists, details, commits, files, comments, reviews and the
//! checks of their last commit (read only).

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;

use crate::client::{Client, Priority, TTL_BRANCH, TTL_LIST};
use crate::repos::{is_sha, repo_path, rfc3339_millis};

/// Pages read at most for a list of pull requests (300).
const MAX_PULL_PAGES: usize = 3;
/// Pages read at most for the files of a pull request (GitHub sends 3 000
/// files at most).
const MAX_FILE_PAGES: usize = 30;

/// Which pull requests to list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PullState {
    /// Open ones (drafts included).
    #[default]
    Open,
    /// Closed or merged ones.
    Closed,
    /// All of them.
    All,
}

impl PullState {
    /// The `state` parameter of GitHub.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            PullState::Open => "open",
            PullState::Closed => "closed",
            PullState::All => "all",
        }
    }
}

/// Where a pull request stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullStatus {
    /// Open, ready for review.
    Open,
    /// Open, as a draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without merging.
    Closed,
}

/// A GitHub account, as named in an answer.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Actor {
    /// Login.
    #[serde(default)]
    pub login: String,
    /// Avatar.
    #[serde(default)]
    pub avatar_url: String,
}

/// A label.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Label {
    /// Name.
    #[serde(default)]
    pub name: String,
    /// Colour, `rrggbb` without `#`.
    #[serde(default)]
    pub color: String,
    /// What it is for.
    #[serde(default)]
    pub description: Option<String>,
}

/// A milestone of a repository.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Milestone {
    /// Number, the key GitHub expects.
    #[serde(default)]
    pub number: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
}

/// The reviewers, labels, assignees and milestone of a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullMeta {
    /// Logins asked to review.
    pub reviewers: Vec<String>,
    /// Label names.
    pub labels: Vec<String>,
    /// Logins assigned.
    pub assignees: Vec<String>,
    /// Milestone number.
    pub milestone: Option<u64>,
}

impl PullMeta {
    /// What `pull` has now.
    #[must_use]
    pub fn of(pull: &PullRequest) -> Self {
        let logins = |list: &[Actor]| list.iter().map(|a| a.login.clone()).collect();
        Self {
            reviewers: logins(&pull.requested_reviewers),
            labels: pull.labels.iter().map(|l| l.name.clone()).collect(),
            assignees: logins(&pull.assignees),
            milestone: pull.milestone.as_ref().map(|m| m.number),
        }
    }

    /// Checks the logins and the label names.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        let login = |l: &String| {
            !l.is_empty()
                && l.len() <= 39
                && !l.starts_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        let label = |l: &String| {
            let l = l.trim();
            !l.is_empty() && l.chars().count() <= 50 && !l.chars().any(char::is_control)
        };
        if self.reviewers.len() > MAX_PEOPLE || !self.reviewers.iter().all(login) {
            return Err(bad("reviewers"));
        }
        if self.assignees.len() > MAX_ASSIGNEES || !self.assignees.iter().all(login) {
            return Err(bad("assignees"));
        }
        if self.labels.len() > MAX_PEOPLE || !self.labels.iter().all(label) {
            return Err(bad("labels"));
        }
        if self.milestone == Some(0) {
            return Err(bad("milestone"));
        }
        Ok(())
    }
}

/// At most this many reviewers or labels in one change.
const MAX_PEOPLE: usize = 100;
/// GitHub keeps at most 10 assignees.
const MAX_ASSIGNEES: usize = 10;

/// The repository of a branch.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct RefRepo {
    /// `owner/name`.
    #[serde(default)]
    pub full_name: String,
}

/// A side of a pull request: its branch.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct PullRef {
    /// Branch name.
    #[serde(default, rename = "ref")]
    pub branch: String,
    /// `owner:branch`.
    #[serde(default)]
    pub label: String,
    /// Commit.
    #[serde(default)]
    pub sha: String,
    /// Its repository (`None`: the fork was deleted).
    #[serde(default)]
    pub repo: Option<RefRepo>,
}

/// A pull request. The counts (`comments`, `commits`, `additions`…) and
/// `mergeable` come only with the detail.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct PullRequest {
    /// Number.
    pub number: u64,
    /// Title.
    #[serde(default)]
    pub title: String,
    /// `open` or `closed`.
    #[serde(default)]
    pub state: String,
    /// A draft.
    #[serde(default)]
    pub draft: bool,
    /// Identifier of the GraphQL API (draft or ready).
    #[serde(default)]
    pub node_id: String,
    /// When it was merged (RFC 3339).
    #[serde(default)]
    pub merged_at: Option<String>,
    /// Author.
    #[serde(default)]
    pub user: Actor,
    /// The branch to merge.
    #[serde(default)]
    pub head: PullRef,
    /// The branch it merges into.
    #[serde(default)]
    pub base: PullRef,
    /// Description, Markdown.
    #[serde(default)]
    pub body: Option<String>,
    /// Creation (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Last change (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// Page on GitHub.
    #[serde(default)]
    pub html_url: String,
    /// Labels.
    #[serde(default)]
    pub labels: Vec<Label>,
    /// People asked to review.
    #[serde(default)]
    pub requested_reviewers: Vec<Actor>,
    /// Assignees.
    #[serde(default)]
    pub assignees: Vec<Actor>,
    /// Milestone, if any.
    #[serde(default)]
    pub milestone: Option<Milestone>,
    /// Comments of the conversation (detail only).
    #[serde(default)]
    pub comments: u32,
    /// Comments on the code (detail only).
    #[serde(default)]
    pub review_comments: u32,
    /// Commits (detail only).
    #[serde(default)]
    pub commits: u32,
    /// Lines added (detail only).
    #[serde(default)]
    pub additions: u32,
    /// Lines removed (detail only).
    #[serde(default)]
    pub deletions: u32,
    /// Files changed (detail only).
    #[serde(default)]
    pub changed_files: u32,
    /// Whether it can be merged; `None` while GitHub computes it.
    #[serde(default)]
    pub mergeable: Option<bool>,
    /// `clean`, `blocked`, `behind`, `dirty`, `unstable`, `draft`…
    #[serde(default)]
    pub mergeable_state: String,
    /// The automatic merge asked, if any.
    #[serde(default)]
    pub auto_merge: Option<crate::merging::AutoMerge>,
}

impl PullRequest {
    /// Where it stands.
    #[must_use]
    pub fn status(&self) -> PullStatus {
        if self.merged_at.as_deref().is_some_and(|m| !m.is_empty()) {
            PullStatus::Merged
        } else if self.state == "closed" {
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

    /// Creation, Unix milliseconds (0 if unknown).
    #[must_use]
    pub fn created_millis(&self) -> i64 {
        rfc3339_millis(&self.created_at).unwrap_or(0)
    }

    /// Whether `login` is asked to review it.
    #[must_use]
    pub fn review_requested_from(&self, login: &str) -> bool {
        self.requested_reviewers
            .iter()
            .any(|r| r.login.eq_ignore_ascii_case(login))
    }
}

/// Filters applied to a list of pull requests (GitHub lists by state only).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullFilter {
    /// Only those opened by this login (empty: anyone).
    pub author: String,
    /// Only those whose review is asked of this login (empty: any).
    pub review_requested: String,
    /// Words to find in the title, the number or the branch (case ignored).
    pub text: String,
}

impl PullFilter {
    /// Whether `pull` passes the filter.
    #[must_use]
    pub fn matches(&self, pull: &PullRequest) -> bool {
        if !self.author.is_empty() && !pull.user.login.eq_ignore_ascii_case(&self.author) {
            return false;
        }
        if !self.review_requested.is_empty() && !pull.review_requested_from(&self.review_requested) {
            return false;
        }
        let text = self.text.trim().to_lowercase();
        if text.is_empty() {
            return true;
        }
        let number = text.trim_start_matches('#');
        pull.number.to_string() == number
            || pull.title.to_lowercase().contains(&text)
            || pull.head.branch.to_lowercase().contains(&text)
            || pull.user.login.to_lowercase().contains(&text)
    }
}

/// The author of a commit, as written in Git.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct GitAuthor {
    /// Name.
    #[serde(default)]
    pub name: String,
    /// Date (RFC 3339).
    #[serde(default)]
    pub date: String,
}

/// What GitHub says of the signature of a commit.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Verification {
    /// The signature is good, and of its author.
    #[serde(default)]
    pub verified: bool,
}

/// The Git part of a commit.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct GitCommit {
    /// Message.
    #[serde(default)]
    pub message: String,
    /// Author.
    #[serde(default)]
    pub author: GitAuthor,
    /// Its signature.
    #[serde(default)]
    pub verification: Verification,
}

/// A commit of a pull request.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct PullCommit {
    /// Hash.
    #[serde(default)]
    pub sha: String,
    /// Message and author.
    #[serde(default)]
    pub commit: GitCommit,
    /// The GitHub account of the author, if known.
    #[serde(default)]
    pub author: Option<Actor>,
}

impl PullCommit {
    /// First line of the message.
    #[must_use]
    pub fn title(&self) -> &str {
        self.commit.message.lines().next().unwrap_or_default()
    }
}

/// A file changed by a pull request.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct PullFile {
    /// Path.
    #[serde(default)]
    pub filename: String,
    /// Path before a rename.
    #[serde(default)]
    pub previous_filename: Option<String>,
    /// `added`, `removed`, `modified`, `renamed`, `copied`, `changed`,
    /// `unchanged`.
    #[serde(default)]
    pub status: String,
    /// Lines added.
    #[serde(default)]
    pub additions: u32,
    /// Lines removed.
    #[serde(default)]
    pub deletions: u32,
    /// The unified diff, without its header; absent for binary or too
    /// large files.
    #[serde(default)]
    pub patch: Option<String>,
}

/// A comment of the conversation.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Comment {
    /// Identifier.
    #[serde(default)]
    pub id: u64,
    /// Author.
    #[serde(default)]
    pub user: Actor,
    /// Text, Markdown.
    #[serde(default)]
    pub body: String,
    /// Creation (RFC 3339).
    #[serde(default)]
    pub created_at: String,
}

/// A review.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Review {
    /// Identifier.
    #[serde(default)]
    pub id: u64,
    /// Reviewer.
    #[serde(default)]
    pub user: Actor,
    /// `APPROVED`, `CHANGES_REQUESTED`, `COMMENTED`, `DISMISSED`, `PENDING`.
    #[serde(default)]
    pub state: String,
    /// Text, Markdown.
    #[serde(default)]
    pub body: String,
    /// When it was sent (RFC 3339).
    #[serde(default)]
    pub submitted_at: Option<String>,
}

/// Where a check, or all of them, stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckState {
    /// No check.
    #[default]
    None,
    /// Every check passed (or was skipped).
    Success,
    /// Queued or running.
    Pending,
    /// At least one failed.
    Failure,
}

/// A check of a commit: a check run (GitHub Actions, apps) or a commit
/// status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Name.
    pub name: String,
    /// Where it stands.
    pub state: CheckState,
    /// Its conclusion or state as GitHub says it (`success`, `failure`,
    /// `in_progress`…).
    pub detail: String,
    /// Its page.
    pub url: String,
    /// How to run it again, when it can be.
    pub rerun: Option<crate::merging::Rerun>,
}

/// The checks of a commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checks {
    /// Every check, failures first.
    pub items: Vec<Check>,
    /// The overall state: failure if one failed, else pending if one
    /// runs, else success.
    pub state: CheckState,
}

#[derive(Deserialize, Default)]
struct CheckRun {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    details_url: Option<String>,
    #[serde(default)]
    app: Option<CheckApp>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    html_url: String,
}

#[derive(Deserialize, Default)]
struct CheckApp {
    #[serde(default)]
    slug: String,
}

#[derive(Deserialize, Default)]
struct CheckRuns {
    #[serde(default)]
    check_runs: Vec<CheckRun>,
}

#[derive(Deserialize, Default)]
struct Status {
    #[serde(default)]
    context: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    target_url: Option<String>,
}

#[derive(Deserialize, Default)]
struct CombinedStatus {
    #[serde(default)]
    statuses: Vec<Status>,
}

fn run_state(run: &CheckRun) -> CheckState {
    if run.status != "completed" {
        return CheckState::Pending;
    }
    match run.conclusion.as_deref() {
        Some("success" | "neutral" | "skipped") => CheckState::Success,
        Some("action_required" | "stale") => CheckState::Pending,
        _ => CheckState::Failure,
    }
}

fn status_state(state: &str) -> CheckState {
    match state {
        "success" => CheckState::Success,
        "pending" => CheckState::Pending,
        _ => CheckState::Failure,
    }
}

/// The checks of `runs` and `statuses`, failures first, then running ones.
fn merge_checks(runs: Vec<CheckRun>, statuses: Vec<Status>) -> Checks {
    let mut items: Vec<Check> = runs
        .into_iter()
        .map(|r| {
            let actions = r.app.as_ref().is_some_and(|a| a.slug == "github-actions");
            let job = r.details_url.as_deref().and_then(crate::merging::job_of);
            // Only a finished check runs again.
            let target = match job {
                Some(job) if actions => crate::merging::Rerun::Job(job),
                _ => crate::merging::Rerun::CheckRun(r.id),
            };
            let rerun = (r.status == "completed" && r.id > 0).then_some(target);
            Check {
                state: run_state(&r),
                detail: r.conclusion.clone().unwrap_or_else(|| r.status.clone()),
                name: r.name,
                url: r.html_url,
                rerun,
            }
        })
        .chain(statuses.into_iter().map(|s| Check {
            state: status_state(&s.state),
            detail: s.state,
            name: s.context,
            url: s.target_url.unwrap_or_default(),
            rerun: None,
        }))
        .collect();
    items.sort_by(|a, b| b.state.cmp(&a.state).then_with(|| a.name.cmp(&b.name)));
    let state = items.iter().map(|c| c.state).max().unwrap_or(CheckState::None);
    // "Success" only when every check succeeded: max() already gives
    // failure over pending over success.
    Checks { items, state }
}

/// A pull request to open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewPull {
    /// Branch it goes into.
    pub base: String,
    /// Branch it comes from.
    pub head: String,
    /// Title.
    pub title: String,
    /// Description (Markdown), may be empty.
    pub body: String,
    /// Opened as a draft.
    pub draft: bool,
}

/// Longest title GitHub keeps.
const MAX_TITLE: usize = 256;
/// Longest description GitHub accepts.
pub(crate) const MAX_BODY: usize = 65_536;

impl NewPull {
    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        if !valid_branch(&self.base) {
            return Err(bad("base"));
        }
        if !valid_branch(&self.head) || self.base == self.head {
            return Err(bad("head"));
        }
        if !valid_title(&self.title) {
            return Err(bad("title"));
        }
        if self.body.chars().count() > MAX_BODY {
            return Err(bad("body"));
        }
        Ok(())
    }
}

/// How a pull request is merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeMethod {
    /// A merge commit.
    Merge,
    /// One commit with all the changes.
    Squash,
    /// The commits replayed on the base branch.
    Rebase,
}

impl MergeMethod {
    /// The value GitHub expects.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::Rebase => "rebase",
        }
    }
}

/// The changes of a pull request: `None` keeps a field as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullEdit {
    /// New title.
    pub title: Option<String>,
    /// New description (Markdown).
    pub body: Option<String>,
    /// New branch it goes into.
    pub base: Option<String>,
}

impl PullEdit {
    /// Whether nothing changes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.title.is_none() && self.body.is_none() && self.base.is_none()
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
        if self.base.as_deref().is_some_and(|b| !valid_branch(b)) {
            return Err(bad("base"));
        }
        Ok(())
    }
}

/// The same names, in any order.
fn same(a: &[String], b: &[String]) -> bool {
    let mut a: Vec<&String> = a.iter().collect();
    let mut b: Vec<&String> = b.iter().collect();
    a.sort();
    b.sort();
    a == b
}

pub(crate) fn bad(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// A branch name GitHub can receive.
pub(crate) fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 255
        && !b.starts_with('-')
        && !b.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && !b.contains("..")
}

/// A title: not empty once trimmed, on one line, not too long.
pub(crate) fn valid_title(title: &str) -> bool {
    let title = title.trim();
    !title.is_empty() && title.chars().count() <= MAX_TITLE && !title.chars().any(char::is_control)
}

/// Checks a comment before it is sent.
fn valid_comment(body: &str) -> Result<(), AppError> {
    if body.trim().is_empty() || body.chars().count() > MAX_BODY {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "body"));
    }
    Ok(())
}

/// Unix milliseconds of a time sent by GitHub (RFC 3339, UTC); 0 when it
/// cannot be read.
#[must_use]
pub fn time_millis(at: &str) -> i64 {
    rfc3339_millis(at).unwrap_or(0)
}

fn pull_path(owner: &str, name: &str, number: u64) -> Result<String, AppError> {
    if number == 0 {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "number"));
    }
    Ok(format!("{}/pulls/{number}", repo_path(owner, name)?))
}

impl Client {
    /// The pull requests of a repository, most recently updated first (300
    /// at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pulls(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        state: PullState,
        force: bool,
    ) -> Result<Vec<PullRequest>, AppError> {
        let path = format!(
            "{}/pulls?state={}&sort=updated&direction=desc",
            repo_path(owner, name)?,
            state.as_str()
        );
        self.get_pages(p, &path, TTL_LIST, force, MAX_PULL_PAGES)
            .map(|(list, _)| list)
    }

    /// Opens a pull request between two branches of the repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION` (no
    /// commit between the branches, already open…), `GITHUB_*`.
    pub fn create_pull(&self, owner: &str, name: &str, new: &NewPull) -> Result<PullRequest, AppError> {
        new.validate()?;
        let path = format!("{}/pulls", repo_path(owner, name)?);
        let body = serde_json::json!({
            "title": new.title.trim(),
            "head": new.head,
            "base": new.base,
            "body": new.body,
            "draft": new.draft,
        });
        self.write("POST", &path, Some(&body))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Adds a comment to the conversation of a pull request.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn comment_pull(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        body: &str,
    ) -> Result<Comment, AppError> {
        valid_comment(body)?;
        pull_path(owner, name, number)?;
        let path = format!("{}/issues/{number}/comments", repo_path(owner, name)?);
        self.write("POST", &path, Some(&serde_json::json!({ "body": body })))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Changes the title, the description or the base branch of a pull
    /// request.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn edit_pull(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        edit: &PullEdit,
    ) -> Result<PullRequest, AppError> {
        edit.validate()?;
        let path = pull_path(owner, name, number)?;
        let mut body = serde_json::Map::new();
        if let Some(title) = &edit.title {
            body.insert("title".into(), title.trim().into());
        }
        if let Some(text) = &edit.body {
            body.insert("body".into(), text.as_str().into());
        }
        if let Some(base) = &edit.base {
            body.insert("base".into(), base.as_str().into());
        }
        self.write("PATCH", &path, Some(&serde_json::Value::Object(body)))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Turns a pull request into a draft (`draft` true) or marks it ready
    /// for review; only the GraphQL API does it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`node`), `GITHUB_VALIDATION` (refused by
    /// GitHub), `GITHUB_*`.
    pub fn set_pull_draft(&self, node_id: &str, draft: bool) -> Result<(), AppError> {
        if node_id.is_empty()
            || node_id.len() > 100
            || !node_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '='))
        {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "node"));
        }
        let mutation = if draft {
            "convertPullRequestToDraft"
        } else {
            "markPullRequestReadyForReview"
        };
        let query = format!(
            "mutation($id: ID!) {{ {mutation}(input: {{pullRequestId: $id}}) {{ clientMutationId }} }}"
        );
        let body = serde_json::json!({ "query": query, "variables": { "id": node_id } });
        let reply: Option<serde_json::Value> = self.write("POST", "/graphql", Some(&body))?;
        // GraphQL answers 200 even when it refuses: the errors are in the body.
        match reply
            .as_ref()
            .and_then(|r| r["errors"].as_array())
            .and_then(|e| e.first())
        {
            Some(error) => Err(AppError::new(ErrorCode::GitHubValidation)
                .param("message", error["message"].as_str().unwrap_or_default())),
            None => Ok(()),
        }
    }

    /// The labels of a repository (300 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn labels(&self, owner: &str, name: &str) -> Result<Vec<Label>, AppError> {
        let path = format!("{}/labels", repo_path(owner, name)?);
        self.get_pages(Priority::View, &path, TTL_LIST, false, 3)
            .map(|(list, _)| list)
    }

    /// The open milestones of a repository (300 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn milestones(&self, owner: &str, name: &str) -> Result<Vec<Milestone>, AppError> {
        let path = format!("{}/milestones?state=open", repo_path(owner, name)?);
        self.get_pages(Priority::View, &path, TTL_LIST, false, 3)
            .map(|(list, _)| list)
    }

    /// Changes the reviewers, labels, assignees and milestone of a pull
    /// request from `was` to `now`: only what differs is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_VALIDATION`,
    /// `GITHUB_*`.
    pub fn set_pull_meta(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        was: &PullMeta,
        now: &PullMeta,
    ) -> Result<(), AppError> {
        now.validate()?;
        let pull = pull_path(owner, name, number)?;
        let issue = format!("{}/issues/{number}", repo_path(owner, name)?);
        let mut fields = serde_json::Map::new();
        if !same(&was.labels, &now.labels) {
            fields.insert("labels".into(), serde_json::json!(now.labels));
        }
        if !same(&was.assignees, &now.assignees) {
            fields.insert("assignees".into(), serde_json::json!(now.assignees));
        }
        if was.milestone != now.milestone {
            fields.insert("milestone".into(), serde_json::json!(now.milestone));
        }
        if !fields.is_empty() {
            let _: Option<serde_json::Value> =
                self.write("PATCH", &issue, Some(&serde_json::Value::Object(fields)))?;
        }
        let added: Vec<&String> = now
            .reviewers
            .iter()
            .filter(|r| !was.reviewers.contains(r))
            .collect();
        let removed: Vec<&String> = was
            .reviewers
            .iter()
            .filter(|r| !now.reviewers.contains(r))
            .collect();
        let reviewers = format!("{pull}/requested_reviewers");
        if !added.is_empty() {
            let body = serde_json::json!({ "reviewers": added });
            let _: Option<serde_json::Value> = self.write("POST", &reviewers, Some(&body))?;
        }
        if !removed.is_empty() {
            let body = serde_json::json!({ "reviewers": removed });
            let _: Option<serde_json::Value> = self.write("DELETE", &reviewers, Some(&body))?;
        }
        Ok(())
    }

    /// Closes (`open` false) or reopens a pull request.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (a merged one cannot be
    /// reopened), `GITHUB_*`.
    pub fn set_pull_open(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        open: bool,
    ) -> Result<PullRequest, AppError> {
        let path = pull_path(owner, name, number)?;
        let state = if open { "open" } else { "closed" };
        self.write("PATCH", &path, Some(&serde_json::json!({ "state": state })))?
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Merges a pull request, only if its branch is still at `sha` (the
    /// commit the user saw).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (not mergeable, the branch
    /// moved, method not allowed), `GITHUB_*`.
    pub fn merge_pull(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        method: MergeMethod,
        sha: &str,
    ) -> Result<(), AppError> {
        if !is_sha(sha) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "sha"));
        }
        let path = format!("{}/merge", pull_path(owner, name, number)?);
        let body = serde_json::json!({ "merge_method": method.as_str(), "sha": sha });
        self.write::<serde_json::Value>("PUT", &path, Some(&body))
            .map(drop)
    }

    /// A pull request, with its counts and whether it can be merged.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pull(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<PullRequest, AppError> {
        let path = pull_path(owner, name, number)?;
        self.get(p, &path, TTL_BRANCH, force).map(|(pull, _)| pull)
    }

    /// The commits of a pull request (250 at most, as GitHub sends them).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pull_commits(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<PullCommit>, AppError> {
        let path = format!("{}/commits", pull_path(owner, name, number)?);
        self.get_pages(p, &path, TTL_BRANCH, force, MAX_PULL_PAGES)
            .map(|(list, _)| list)
    }

    /// The files changed by a pull request, with their diff.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pull_files(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<PullFile>, AppError> {
        let path = format!("{}/files", pull_path(owner, name, number)?);
        self.get_pages(p, &path, TTL_BRANCH, force, MAX_FILE_PAGES)
            .map(|(list, _)| list)
    }

    /// The comments of the conversation of a pull request (or an issue).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn issue_comments(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<Comment>, AppError> {
        if number == 0 {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "number"));
        }
        let path = format!("{}/issues/{number}/comments", repo_path(owner, name)?);
        self.get_pages(p, &path, TTL_BRANCH, force, MAX_PULL_PAGES)
            .map(|(list, _)| list)
    }

    /// The reviews of a pull request.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pull_reviews(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<Review>, AppError> {
        let path = format!("{}/reviews", pull_path(owner, name, number)?);
        self.get_pages(p, &path, TTL_BRANCH, force, MAX_PULL_PAGES)
            .map(|(list, _)| list)
    }

    /// The checks of a commit: its check runs and its commit statuses.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn checks(
        &self,
        p: Priority,
        owner: &str,
        name: &str,
        sha: &str,
        force: bool,
    ) -> Result<Checks, AppError> {
        if !is_sha(sha) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "sha"));
        }
        let repo = repo_path(owner, name)?;
        std::thread::scope(|s| {
            let status = s.spawn(|| {
                self.get::<CombinedStatus>(p, &format!("{repo}/commits/{sha}/status"), TTL_BRANCH, force)
            });
            let (runs, _): (CheckRuns, _) = self.get(
                p,
                &format!("{repo}/commits/{sha}/check-runs?per_page=100"),
                TTL_BRANCH,
                force,
            )?;
            let (status, _) = status
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))?;
            Ok(merge_checks(runs.check_runs, status.statuses))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(state: &str, draft: bool, merged: Option<&str>) -> PullRequest {
        PullRequest {
            number: 7,
            title: "Add the zoom".into(),
            state: state.into(),
            draft,
            merged_at: merged.map(String::from),
            user: Actor {
                login: "octo".into(),
                ..Actor::default()
            },
            head: PullRef {
                branch: "feat/zoom".into(),
                ..PullRef::default()
            },
            requested_reviewers: vec![Actor {
                login: "Hubot".into(),
                ..Actor::default()
            }],
            ..PullRequest::default()
        }
    }

    #[test]
    fn the_status_reads_merged_before_closed_and_draft() {
        assert_eq!(pull("open", false, None).status(), PullStatus::Open);
        assert_eq!(pull("open", true, None).status(), PullStatus::Draft);
        assert_eq!(pull("closed", false, None).status(), PullStatus::Closed);
        assert_eq!(
            pull("closed", false, Some("2026-12-01T10:00:00Z")).status(),
            PullStatus::Merged
        );
    }

    #[test]
    fn filters_match_author_reviewer_and_text() {
        let p = pull("open", false, None);
        let f = |author: &str, review: &str, text: &str| PullFilter {
            author: author.into(),
            review_requested: review.into(),
            text: text.into(),
        };
        assert!(f("", "", "").matches(&p));
        assert!(f("OCTO", "", "").matches(&p));
        assert!(!f("someone", "", "").matches(&p));
        assert!(f("", "hubot", "").matches(&p));
        assert!(!f("", "octo", "").matches(&p));
        assert!(f("", "", "#7").matches(&p));
        assert!(f("", "", "ZOOM").matches(&p));
        assert!(!f("", "", "#8").matches(&p));
    }

    #[test]
    fn checks_put_failures_first_and_give_the_worst_state() {
        let run = |name: &str, status: &str, conclusion: Option<&str>| CheckRun {
            name: name.into(),
            status: status.into(),
            conclusion: conclusion.map(String::from),
            html_url: String::new(),
            id: 7,
            details_url: Some("https://github.com/o/r/actions/runs/1/job/9".into()),
            app: Some(CheckApp {
                slug: "github-actions".into(),
            }),
        };
        let checks = merge_checks(
            vec![
                run("build", "completed", Some("success")),
                run("lint", "in_progress", None),
                run("docs", "completed", Some("skipped")),
            ],
            vec![Status {
                context: "ci/legacy".into(),
                state: "failure".into(),
                target_url: None,
            }],
        );
        assert_eq!(checks.state, CheckState::Failure);
        assert_eq!(checks.items[0].name, "ci/legacy");
        assert_eq!(checks.items[1].state, CheckState::Pending);
        let ok = merge_checks(vec![run("build", "completed", Some("success"))], Vec::new());
        assert_eq!(ok.state, CheckState::Success);
        assert_eq!(merge_checks(Vec::new(), Vec::new()).state, CheckState::None);
    }

    #[test]
    fn invalid_numbers_and_hashes_are_refused() {
        assert!(pull_path("octo", "demo", 0).is_err());
        assert_eq!(pull_path("octo", "demo", 3).unwrap(), "/repos/octo/demo/pulls/3");
        assert!(pull_path("octo/x", "demo", 3).is_err());
    }
}
