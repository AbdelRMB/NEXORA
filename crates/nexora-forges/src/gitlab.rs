//! The answers of GitLab (API v4).

use nexora_core::clock::rfc3339_millis;
use serde::Deserialize;

use crate::model::{Change, Comment, Issue, Repository, Run, RunState, Stage, body, line};

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Project {
    description: Option<String>,
    default_branch: Option<String>,
    visibility: String,
    issues_enabled: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct User {
    username: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct MergeRequest {
    iid: u64,
    title: String,
    description: Option<String>,
    state: String,
    draft: bool,
    author: Option<User>,
    source_branch: String,
    target_branch: String,
    updated_at: String,
    user_notes_count: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct IssueAnswer {
    iid: u64,
    title: String,
    description: Option<String>,
    state: String,
    author: Option<User>,
    labels: Vec<String>,
    updated_at: String,
    user_notes_count: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Pipeline {
    id: u64,
    status: String,
    #[serde(rename = "ref")]
    branch: Option<String>,
    sha: String,
    created_at: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Note {
    author: Option<User>,
    body: String,
    created_at: String,
    /// Written by GitLab: "assigned to…".
    system: bool,
}

/// The account connected.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Me {
    pub username: String,
}

fn author(user: Option<User>) -> String {
    line(&user.unwrap_or_default().username)
}

fn stage(state: &str) -> Stage {
    match state {
        "opened" => Stage::Open,
        "merged" => Stage::Merged,
        // `closed`, and `locked`: closed to comments.
        _ => Stage::Closed,
    }
}

impl From<Project> for Repository {
    fn from(p: Project) -> Self {
        Self {
            description: line(&p.description.unwrap_or_default()),
            branch: line(&p.default_branch.unwrap_or_default()),
            private: !p.visibility.is_empty() && p.visibility != "public",
            issues: p.issues_enabled.unwrap_or(true),
        }
    }
}

impl From<MergeRequest> for Change {
    fn from(m: MergeRequest) -> Self {
        Self {
            number: m.iid,
            title: line(&m.title),
            body: body(&m.description.unwrap_or_default()),
            stage: stage(&m.state),
            draft: m.draft,
            author: author(m.author),
            source: line(&m.source_branch),
            target: line(&m.target_branch),
            updated: rfc3339_millis(&m.updated_at).unwrap_or(0),
            comments: m.user_notes_count,
        }
    }
}

impl From<IssueAnswer> for Issue {
    fn from(i: IssueAnswer) -> Self {
        Self {
            number: i.iid,
            title: line(&i.title),
            body: body(&i.description.unwrap_or_default()),
            stage: stage(&i.state),
            author: author(i.author),
            labels: i.labels.iter().map(|l| line(l)).collect(),
            updated: rfc3339_millis(&i.updated_at).unwrap_or(0),
            comments: i.user_notes_count,
        }
    }
}

impl From<Pipeline> for Run {
    fn from(p: Pipeline) -> Self {
        Self {
            number: p.id,
            state: match p.status.as_str() {
                "running" => RunState::Running,
                "success" => RunState::Passed,
                "failed" => RunState::Failed,
                "canceled" | "canceling" | "skipped" => RunState::Stopped,
                _ => RunState::Waiting,
            },
            branch: line(&p.branch.unwrap_or_default()),
            commit: line(&p.sha).chars().take(8).collect(),
            created: rfc3339_millis(&p.created_at).unwrap_or(0),
        }
    }
}

/// The comments people wrote.
pub(crate) fn comments(notes: Vec<Note>) -> Vec<Comment> {
    notes
        .into_iter()
        .filter(|n| !n.system)
        .map(|n| Comment {
            author: author(n.author),
            body: body(&n.body),
            created: rfc3339_millis(&n.created_at).unwrap_or(0),
        })
        .collect()
}
