//! Code review of a pull request: the threads of comments on its lines,
//! the files marked viewed, replies, resolution, and the review sent with
//! its comments (Comment, Approve, Request changes).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use nexora_core::AppError;

use crate::client::Client;
use crate::pulls::{bad, time_millis};
use crate::repos::{is_sha, repo_path};

/// The side of a diff a comment is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    /// The old version (removed lines).
    #[serde(rename = "LEFT")]
    Left,
    /// The new version (added and context lines).
    #[default]
    #[serde(rename = "RIGHT")]
    Right,
}

impl Side {
    /// The value GitHub expects.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Side::Left => "LEFT",
            Side::Right => "RIGHT",
        }
    }
}

/// A comment of a thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadComment {
    /// Its REST identifier (replies are sent to it).
    pub id: u64,
    /// Its author.
    pub author: String,
    /// Markdown.
    pub body: String,
    /// When, Unix milliseconds.
    pub at: i64,
}

/// A thread of comments on lines of a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewThread {
    /// Its GraphQL identifier (resolution).
    pub id: String,
    /// The file.
    pub path: String,
    /// The last line commented; `None` when the lines changed since.
    pub line: Option<u32>,
    /// The first line of a range.
    pub start_line: Option<u32>,
    /// The side of the lines.
    pub side: Side,
    /// Resolved.
    pub resolved: bool,
    /// The lines changed since it was written.
    pub outdated: bool,
    /// Its comments, oldest first.
    pub comments: Vec<ThreadComment>,
}

/// What the review of a pull request shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReviewState {
    /// Its threads.
    pub threads: Vec<ReviewThread>,
    /// The files the account marked viewed.
    pub viewed: HashMap<String, bool>,
}

/// A comment of a review not sent yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftComment {
    /// The file.
    pub path: String,
    /// The last line.
    pub line: u32,
    /// The first line of a range, on the same side.
    #[serde(default)]
    pub start_line: Option<u32>,
    /// The side.
    #[serde(default)]
    pub side: Side,
    /// Markdown (a `suggestion` block proposes code).
    pub body: String,
}

/// How a review ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewEvent {
    /// Comments only.
    Comment,
    /// Approves the changes.
    Approve,
    /// Asks for changes.
    RequestChanges,
}

impl ReviewEvent {
    /// The value GitHub expects.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ReviewEvent::Comment => "COMMENT",
            ReviewEvent::Approve => "APPROVE",
            ReviewEvent::RequestChanges => "REQUEST_CHANGES",
        }
    }
}

/// Longest comment sent.
const MAX_BODY: usize = 65_536;
/// Most comments in one review.
const MAX_COMMENTS: usize = 200;

impl DraftComment {
    fn validate(&self) -> Result<(), AppError> {
        if self.path.is_empty() || self.path.len() > 4096 || self.path.starts_with('/') {
            return Err(bad("path"));
        }
        if self.line == 0 || self.start_line.is_some_and(|s| s == 0 || s >= self.line) {
            return Err(bad("line"));
        }
        if self.body.trim().is_empty() || self.body.chars().count() > MAX_BODY {
            return Err(bad("body"));
        }
        Ok(())
    }
}

/// A `suggestion` block replacing the commented lines with `code`.
#[must_use]
pub fn suggestion(code: &str) -> String {
    let fence = if code.contains("```") { "````" } else { "```" };
    format!("{fence}suggestion\n{}\n{fence}\n", code.trim_end_matches('\n'))
}

fn read_comment(c: &Value) -> ThreadComment {
    ThreadComment {
        id: c["databaseId"].as_u64().unwrap_or(0),
        author: c["author"]["login"].as_str().unwrap_or("ghost").to_string(),
        body: c["body"].as_str().unwrap_or_default().to_string(),
        at: time_millis(c["createdAt"].as_str().unwrap_or_default()),
    }
}

fn read_thread(t: &Value) -> ReviewThread {
    ReviewThread {
        id: t["id"].as_str().unwrap_or_default().to_string(),
        path: t["path"].as_str().unwrap_or_default().to_string(),
        line: t["line"].as_u64().and_then(|l| u32::try_from(l).ok()),
        start_line: t["startLine"].as_u64().and_then(|l| u32::try_from(l).ok()),
        side: if t["diffSide"] == "LEFT" {
            Side::Left
        } else {
            Side::Right
        },
        resolved: t["isResolved"].as_bool().unwrap_or(false),
        outdated: t["isOutdated"].as_bool().unwrap_or(false),
        comments: t["comments"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(read_comment)
            .collect(),
    }
}

fn read_threads(data: &Value) -> ReviewState {
    let pull = &data["repository"]["pullRequest"];
    let threads = pull["reviewThreads"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(read_thread)
        .collect();
    let viewed = pull["files"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let path = f["path"].as_str()?.to_string();
            Some((path, f["viewerViewedState"] == "VIEWED"))
        })
        .collect();
    ReviewState { threads, viewed }
}

impl Client {
    /// The threads of comments of a pull request and the files the account
    /// marked viewed (100 threads and 100 files at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn review_state(&self, owner: &str, name: &str, number: u64) -> Result<ReviewState, AppError> {
        repo_path(owner, name)?;
        if number == 0 {
            return Err(bad("number"));
        }
        let query = "query($owner: String!, $name: String!, $number: Int!) { \
            repository(owner: $owner, name: $name) { pullRequest(number: $number) { \
            reviewThreads(first: 100) { nodes { id path line startLine diffSide isResolved isOutdated \
            comments(first: 50) { nodes { databaseId author { login } body createdAt } } } } \
            files(first: 100) { nodes { path viewerViewedState } } } } }";
        let data = self.graphql(query, &json!({ "owner": owner, "name": name, "number": number }))?;
        Ok(read_threads(&data))
    }

    /// Answers a thread, under its comment `comment_id`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn reply_review_comment(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        comment_id: u64,
        body: &str,
    ) -> Result<(), AppError> {
        if body.trim().is_empty() || body.chars().count() > MAX_BODY {
            return Err(bad("body"));
        }
        if number == 0 || comment_id == 0 {
            return Err(bad("comment"));
        }
        let path = format!(
            "{}/pulls/{number}/comments/{comment_id}/replies",
            repo_path(owner, name)?
        );
        self.write::<Value>("POST", &path, Some(&json!({ "body": body })))
            .map(drop)
    }

    /// Resolves a thread, or opens it again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn set_thread_resolved(&self, thread_id: &str, resolved: bool) -> Result<(), AppError> {
        let id = crate::merging::node(thread_id)?;
        let mutation = if resolved {
            "resolveReviewThread"
        } else {
            "unresolveReviewThread"
        };
        let query =
            format!("mutation($id: ID!) {{ {mutation}(input: {{threadId: $id}}) {{ clientMutationId }} }}");
        self.graphql(&query, &json!({ "id": id })).map(drop)
    }

    /// Marks a file of a pull request viewed, or not.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn set_file_viewed(&self, pull_node_id: &str, path: &str, viewed: bool) -> Result<(), AppError> {
        let id = crate::merging::node(pull_node_id)?;
        if path.is_empty() || path.len() > 4096 {
            return Err(bad("path"));
        }
        let mutation = if viewed {
            "markFileAsViewed"
        } else {
            "unmarkFileAsViewed"
        };
        let query = format!(
            "mutation($id: ID!, $path: String!) {{ {mutation}(input: {{pullRequestId: $id, path: $path}}) {{ clientMutationId }} }}"
        );
        self.graphql(&query, &json!({ "id": id, "path": path })).map(drop)
    }

    /// Sends a review of the commit `commit_id`: its `body`, its comments
    /// on lines, and how it ends.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (a line outside the diff,
    /// one's own pull request approved), `GITHUB_*`.
    #[allow(clippy::too_many_arguments, reason = "the pull request, then the review")]
    pub fn submit_review(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        commit_id: &str,
        event: ReviewEvent,
        body: &str,
        comments: &[DraftComment],
    ) -> Result<(), AppError> {
        if !is_sha(commit_id) {
            return Err(bad("sha"));
        }
        if number == 0 {
            return Err(bad("number"));
        }
        if body.chars().count() > MAX_BODY || comments.len() > MAX_COMMENTS {
            return Err(bad("body"));
        }
        // GitHub asks for a body when changes are requested or nothing else
        // is said.
        if body.trim().is_empty()
            && (event == ReviewEvent::RequestChanges
                || (event == ReviewEvent::Comment && comments.is_empty()))
        {
            return Err(bad("body"));
        }
        for c in comments {
            c.validate()?;
        }
        let comments: Vec<Value> = comments
            .iter()
            .map(|c| {
                let mut v =
                    json!({ "path": c.path, "line": c.line, "side": c.side.as_str(), "body": c.body });
                if let Some(start) = c.start_line {
                    v["start_line"] = json!(start);
                    v["start_side"] = json!(c.side.as_str());
                }
                v
            })
            .collect();
        let mut review = json!({ "commit_id": commit_id, "event": event.as_str(), "comments": comments });
        if !body.trim().is_empty() {
            review["body"] = json!(body);
        }
        let path = format!("{}/pulls/{number}/reviews", repo_path(owner, name)?);
        self.write::<Value>("POST", &path, Some(&review)).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_and_viewed_files_are_read() {
        let data = json!({"repository": {"pullRequest": {
            "reviewThreads": {"nodes": [{"id": "T_1", "path": "a.rs", "line": 4, "startLine": 2, "diffSide": "RIGHT",
                "isResolved": false, "isOutdated": false,
                "comments": {"nodes": [{"databaseId": 11, "author": {"login": "ana"}, "body": "Why?", "createdAt": "2026-01-01T00:00:00Z"}]}}]},
            "files": {"nodes": [{"path": "a.rs", "viewerViewedState": "VIEWED"}, {"path": "b.rs", "viewerViewedState": "UNVIEWED"}]}
        }}});
        let state = read_threads(&data);
        assert_eq!(state.threads.len(), 1);
        let t = &state.threads[0];
        assert_eq!((t.line, t.start_line, t.side), (Some(4), Some(2), Side::Right));
        assert_eq!(t.comments[0].id, 11);
        assert_eq!(state.viewed.get("a.rs"), Some(&true));
        assert_eq!(state.viewed.get("b.rs"), Some(&false));
    }

    #[test]
    fn comments_are_checked_and_suggestions_fenced() {
        let ok = DraftComment {
            path: "a.rs".into(),
            line: 3,
            start_line: Some(1),
            side: Side::Right,
            body: "x".into(),
        };
        assert!(ok.validate().is_ok());
        assert!(
            DraftComment {
                start_line: Some(3),
                ..ok.clone()
            }
            .validate()
            .is_err()
        );
        assert!(
            DraftComment {
                body: " ".into(),
                ..ok
            }
            .validate()
            .is_err()
        );
        assert_eq!(suggestion("let a = 1;\n"), "```suggestion\nlet a = 1;\n```\n");
        assert!(suggestion("```\n").starts_with("````suggestion"));
    }
}
