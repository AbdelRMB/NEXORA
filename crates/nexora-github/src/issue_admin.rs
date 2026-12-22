//! What is done to an issue beyond its text: lock, pin, transfer, delete,
//! its sub-issues and its type.

use serde::Deserialize;
use serde_json::{Value, json};

use nexora_core::AppError;

use crate::client::{Client, Priority, TTL_BRANCH};
use crate::issues::{Issue, issue_path, no_answer};
use crate::merging::node;
use crate::pulls::bad;
use crate::repos::repo_path;

/// The type of an issue (Bug, Feature, Task…), defined by an organization.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct IssueType {
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Its description.
    #[serde(default)]
    pub description: Option<String>,
}

/// The sub-issues of an issue, counted.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct SubIssues {
    /// All of them.
    #[serde(default)]
    pub total: u32,
    /// Those closed.
    #[serde(default)]
    pub completed: u32,
}

/// Why a conversation is locked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockReason {
    /// Off topic.
    OffTopic,
    /// Too heated.
    TooHeated,
    /// Resolved.
    Resolved,
    /// Spam.
    Spam,
}

impl LockReason {
    /// Every reason, in the order shown.
    pub const ALL: [LockReason; 4] = [Self::OffTopic, Self::TooHeated, Self::Resolved, Self::Spam];

    /// The value GitHub expects.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::OffTopic => "off-topic",
            Self::TooHeated => "too heated",
            Self::Resolved => "resolved",
            Self::Spam => "spam",
        }
    }
}

/// What GraphQL alone tells of an issue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IssueFlags {
    /// Pinned to the repository.
    pub pinned: bool,
    /// The account may delete it.
    pub can_delete: bool,
}

/// Longest name of an issue type.
const MAX_TYPE: usize = 100;

impl Client {
    /// Locks the conversation of an issue (or pull request), or unlocks it
    /// (`None`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn lock_issue(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        lock: Option<Option<LockReason>>,
    ) -> Result<(), AppError> {
        let path = format!("{}/lock", issue_path(owner, name, number)?);
        match lock {
            Some(reason) => {
                let body = reason.map_or_else(|| json!({}), |r| json!({ "lock_reason": r.as_str() }));
                self.write::<Value>("PUT", &path, Some(&body)).map(drop)
            }
            None => self.write::<Value>("DELETE", &path, None).map(drop),
        }
    }

    /// Whether an issue is pinned, and whether the account may delete it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn issue_flags(&self, owner: &str, name: &str, number: u64) -> Result<IssueFlags, AppError> {
        issue_path(owner, name, number)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { \
             issue(number: $number) { isPinned viewerCanDelete } } }",
            &json!({ "owner": owner, "name": name, "number": number }),
        )?;
        let issue = &data["repository"]["issue"];
        Ok(IssueFlags {
            pinned: issue["isPinned"].as_bool().unwrap_or(false),
            can_delete: issue["viewerCanDelete"].as_bool().unwrap_or(false),
        })
    }

    /// Pins an issue to its repository, or unpins it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (three pinned already),
    /// `GITHUB_*`.
    pub fn pin_issue(&self, issue_node: &str, pinned: bool) -> Result<(), AppError> {
        let id = node(issue_node)?;
        let mutation = if pinned { "pinIssue" } else { "unpinIssue" };
        let query =
            format!("mutation($id: ID!) {{ {mutation}(input: {{issueId: $id}}) {{ clientMutationId }} }}");
        self.graphql(&query, &json!({ "id": id })).map(drop)
    }

    /// Moves an issue to the repository `owner/name`; gives its new number.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND` (no such repository),
    /// `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn transfer_issue(&self, issue_node: &str, owner: &str, name: &str) -> Result<u64, AppError> {
        let id = node(issue_node)?;
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { id } }",
            &json!({ "owner": owner, "name": name }),
        )?;
        let Some(repo) = data["repository"]["id"].as_str() else {
            return Err(AppError::new(nexora_core::ErrorCode::NotFound)
                .param("repository", format!("{owner}/{name}")));
        };
        let data = self.graphql(
            "mutation($id: ID!, $repo: ID!) { transferIssue(input: {issueId: $id, repositoryId: $repo}) { issue { number } } }",
            &json!({ "id": id, "repo": repo }),
        )?;
        data["transferIssue"]["issue"]["number"]
            .as_u64()
            .ok_or_else(no_answer)
    }

    /// Deletes an issue for good (repository administrators).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (not allowed), `GITHUB_*`.
    pub fn delete_issue(&self, issue_node: &str) -> Result<(), AppError> {
        let id = node(issue_node)?;
        self.graphql(
            "mutation($id: ID!) { deleteIssue(input: {issueId: $id}) { clientMutationId } }",
            &json!({ "id": id }),
        )
        .map(drop)
    }

    /// The sub-issues of an issue (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn sub_issues(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        force: bool,
    ) -> Result<Vec<Issue>, AppError> {
        let path = format!("{}/sub_issues?per_page=100", issue_path(owner, name, number)?);
        self.get(Priority::View, &path, TTL_BRANCH, force).map(|(v, _)| v)
    }

    /// Makes the issue whose REST identifier is `child` a sub-issue of
    /// `number`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (already the sub-issue of
    /// another, or of another repository not allowed), `GITHUB_*`.
    pub fn add_sub_issue(&self, owner: &str, name: &str, number: u64, child: u64) -> Result<(), AppError> {
        if child == 0 {
            return Err(bad("child"));
        }
        let path = format!("{}/sub_issues", issue_path(owner, name, number)?);
        self.write::<Value>("POST", &path, Some(&json!({ "sub_issue_id": child })))
            .map(drop)
    }

    /// Takes the sub-issue `child` (REST identifier) away from `number`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remove_sub_issue(&self, owner: &str, name: &str, number: u64, child: u64) -> Result<(), AppError> {
        if child == 0 {
            return Err(bad("child"));
        }
        let path = format!("{}/sub_issue", issue_path(owner, name, number)?);
        self.write::<Value>("DELETE", &path, Some(&json!({ "sub_issue_id": child })))
            .map(drop)
    }

    /// The issue types of an organization; none for a personal account.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*` (other than not found).
    pub fn issue_types(&self, org: &str) -> Result<Vec<IssueType>, AppError> {
        repo_path(org, "x")?;
        let path = format!("/orgs/{}/issue-types", crate::wire::path_segment(org));
        match self.get(Priority::View, &path, TTL_BRANCH, false) {
            Err(e) if e.code() == nexora_core::ErrorCode::NotFound => Ok(Vec::new()),
            other => other.map(|(v, _)| v),
        }
    }

    /// Gives an issue a type, or none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn set_issue_type(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        kind: Option<&str>,
    ) -> Result<Issue, AppError> {
        if kind.is_some_and(|k| k.trim().is_empty() || k.chars().count() > MAX_TYPE) {
            return Err(bad("type"));
        }
        let path = issue_path(owner, name, number)?;
        self.write("PATCH", &path, Some(&json!({ "type": kind })))?
            .ok_or_else(no_answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issue_reads_its_type_and_sub_issues() {
        let issue: Issue = serde_json::from_value(json!({"number": 3, "id": 30, "node_id": "I_3",
            "type": {"name": "Bug"}, "sub_issues_summary": {"total": 4, "completed": 1, "percent_completed": 25}}))
        .unwrap();
        assert_eq!(issue.issue_type.unwrap().name, "Bug");
        assert_eq!(issue.sub_issues_summary.unwrap().total, 4);
        assert_eq!((issue.id, issue.node_id.as_str()), (30, "I_3"));
        assert_eq!(LockReason::TooHeated.as_str(), "too heated");
    }
}
