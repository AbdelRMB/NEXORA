//! The answers of Bitbucket Cloud (API 2.0). Its issues can no longer be
//! read.

use nexora_core::clock::rfc3339_millis;
use serde::Deserialize;

use crate::model::{Change, Comment, Repository, Run, RunState, Stage, body, line};

/// A page of things.
#[derive(Deserialize)]
pub(crate) struct Values<T> {
    #[serde(default = "Vec::new")]
    pub values: Vec<T>,
    pub next: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Named {
    name: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct RepositoryAnswer {
    description: Option<String>,
    mainbranch: Option<Named>,
    is_private: bool,
}

/// The account connected.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct User {
    pub display_name: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Side {
    branch: Option<Named>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct PullRequest {
    id: u64,
    title: String,
    description: Option<String>,
    state: String,
    draft: bool,
    author: Option<User>,
    source: Option<Side>,
    destination: Option<Side>,
    updated_on: String,
    comment_count: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct State {
    name: String,
    result: Option<Named>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Commit {
    hash: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Target {
    ref_name: Option<String>,
    source: Option<String>,
    commit: Option<Commit>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Pipeline {
    build_number: u64,
    state: State,
    target: Target,
    created_on: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Content {
    raw: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct CommentAnswer {
    user: Option<User>,
    content: Content,
    created_on: String,
    deleted: bool,
}

fn name(user: Option<User>) -> String {
    line(&user.unwrap_or_default().display_name)
}

fn branch(side: Option<Side>) -> String {
    line(
        &side
            .and_then(|s| s.branch)
            .and_then(|b| b.name)
            .unwrap_or_default(),
    )
}

impl From<RepositoryAnswer> for Repository {
    fn from(r: RepositoryAnswer) -> Self {
        Self {
            description: line(&r.description.unwrap_or_default()),
            branch: line(&r.mainbranch.and_then(|b| b.name).unwrap_or_default()),
            private: r.is_private,
            issues: false,
        }
    }
}

impl From<PullRequest> for Change {
    fn from(p: PullRequest) -> Self {
        Self {
            number: p.id,
            title: line(&p.title),
            body: body(&p.description.unwrap_or_default()),
            stage: match p.state.as_str() {
                "OPEN" => Stage::Open,
                "MERGED" => Stage::Merged,
                _ => Stage::Closed,
            },
            draft: p.draft,
            author: name(p.author),
            source: branch(p.source),
            target: branch(p.destination),
            updated: rfc3339_millis(&p.updated_on).unwrap_or(0),
            comments: p.comment_count,
        }
    }
}

impl From<Pipeline> for Run {
    fn from(p: Pipeline) -> Self {
        let result = p.state.result.and_then(|r| r.name).unwrap_or_default();
        Self {
            number: p.build_number,
            state: match (p.state.name.as_str(), result.as_str()) {
                ("COMPLETED", "SUCCESSFUL") => RunState::Passed,
                ("COMPLETED", "FAILED" | "ERROR") => RunState::Failed,
                ("COMPLETED", _) => RunState::Stopped,
                ("IN_PROGRESS", _) => RunState::Running,
                _ => RunState::Waiting,
            },
            branch: line(&p.target.ref_name.or(p.target.source).unwrap_or_default()),
            commit: line(&p.target.commit.unwrap_or_default().hash)
                .chars()
                .take(8)
                .collect(),
            created: rfc3339_millis(&p.created_on).unwrap_or(0),
        }
    }
}

/// The comments that were not deleted.
pub(crate) fn comments(list: Vec<CommentAnswer>) -> Vec<Comment> {
    list.into_iter()
        .filter(|c| !c.deleted)
        .map(|c| Comment {
            author: name(c.user),
            body: body(&c.content.raw.unwrap_or_default()),
            created: rfc3339_millis(&c.created_on).unwrap_or(0),
        })
        .collect()
}
