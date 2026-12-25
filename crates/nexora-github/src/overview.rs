//! Many repositories read in one request, for the list of the user's
//! repositories.

use std::fmt::Write as _;

use nexora_core::{AppError, ErrorCode};
use serde_json::{Map, Value, json};

use crate::client::{Client, Priority};
use crate::repos::{Owner, Parent, Permissions, Repository};

/// The most repositories read in one request.
pub const MAX_OVERVIEW: usize = 40;

/// What is asked of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// Its owner.
    pub owner: String,
    /// Its name.
    pub name: String,
    /// The branch to read; empty for none.
    pub branch: String,
}

/// What GitHub said of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    /// The repository: what the list shows of it, nothing more.
    pub repository: Repository,
    /// The commit of the branch asked; none when GitHub has no such branch.
    pub head: Option<String>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn count(v: &Value) -> i64 {
    v["totalCount"].as_i64().unwrap_or_default()
}

fn overview(v: &Value) -> Option<Overview> {
    let full_name = v["nameWithOwner"].as_str()?.to_string();
    let (owner, name) = full_name.split_once('/')?;
    let permission = v["viewerPermission"].as_str().unwrap_or_default();
    Some(Overview {
        head: v["ref"]["target"]["oid"].as_str().map(str::to_string),
        repository: Repository {
            name: name.to_string(),
            owner: Owner {
                login: owner.to_string(),
                ..Owner::default()
            },
            description: v["description"].as_str().map(str::to_string),
            private: v["isPrivate"].as_bool().unwrap_or_default(),
            visibility: v["visibility"].as_str().map(str::to_lowercase),
            default_branch: v["defaultBranchRef"]["name"].as_str().map(str::to_string),
            fork: v["isFork"].as_bool().unwrap_or_default(),
            archived: v["isArchived"].as_bool().unwrap_or_default(),
            disabled: v["isDisabled"].as_bool().unwrap_or_default(),
            stars: v["stargazerCount"].as_i64().unwrap_or_default(),
            // As REST counts them.
            open_issues: count(&v["issues"]) + count(&v["pullRequests"]),
            pushed_at: v["pushedAt"].as_str().map(str::to_string),
            html_url: text(&v["url"]),
            parent: v["parent"]["nameWithOwner"].as_str().map(|p| Parent {
                full_name: p.to_string(),
                ..Parent::default()
            }),
            permissions: Permissions {
                admin: permission == "ADMIN",
                push: matches!(permission, "ADMIN" | "MAINTAIN" | "WRITE"),
            },
            full_name,
            ..Repository::default()
        },
    })
}

impl Client {
    /// Reads up to [`MAX_OVERVIEW`] repositories in one request and keeps
    /// what GitHub says of them; `None` for those it does not give, without
    /// the reason ([`Client::repository`] tells it).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (too many), `GITHUB_*`.
    pub fn overview(&self, p: Priority, asked: &[Asked]) -> Result<Vec<Option<Overview>>, AppError> {
        const FIELDS: &str = "fragment R on Repository { nameWithOwner description visibility isPrivate \
            isFork isArchived isDisabled stargazerCount pushedAt url viewerPermission \
            parent { nameWithOwner } defaultBranchRef { name } \
            issues(states: OPEN) { totalCount } pullRequests(states: OPEN) { totalCount } }";
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        if asked.len() > MAX_OVERVIEW {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "repositories"));
        }
        let (mut params, mut body, mut variables) = (String::new(), String::new(), Map::new());
        for (i, a) in asked.iter().enumerate() {
            // The names travel as variables, never in the text of the query.
            let _ = write!(params, "$o{i}: String!, $n{i}: String!, $b{i}: String!, ");
            let _ = write!(
                body,
                "r{i}: repository(owner: $o{i}, name: $n{i}) {{ ...R \
                 ref(qualifiedName: $b{i}) {{ target {{ oid }} }} }} "
            );
            variables.insert(format!("o{i}"), json!(a.owner));
            variables.insert(format!("n{i}"), json!(a.name));
            variables.insert(format!("b{i}"), json!(format!("refs/heads/{}", a.branch)));
        }
        let query = format!("query({}) {{ {body}}} {FIELDS}", params.trim_end_matches(", "));
        let data = self.graphql_read(p, &query, &Value::Object(variables))?;
        let mut out = Vec::with_capacity(asked.len());
        for (i, a) in asked.iter().enumerate() {
            let seen = overview(&data[format!("r{i}")]);
            if let Some(seen) = &seen {
                self.keep_repository(&a.owner, &a.name, &seen.repository)?;
            }
            out.push(seen);
        }
        Ok(out)
    }
}
