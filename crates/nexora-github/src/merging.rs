//! Merging a pull request the way its repository allows: the methods it
//! accepts, an edited commit message, the branch deleted after, the merge
//! left to GitHub once the checks pass (auto-merge), or the merge queue;
//! and what blocks a merge, with the checks to run again.

use serde::Deserialize;
use serde_json::{Value, json};

use nexora_core::{AppError, ErrorCode};

use crate::client::Client;
use crate::pulls::{CheckState, Checks, MergeMethod, PullRequest, PullStatus, bad, valid_branch};
use crate::repos::{Repository, is_sha, repo_path};
use crate::wire;

/// What the merge of a pull request does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeRequest {
    /// How.
    pub method: MergeMethod,
    /// The commit the user saw: the merge fails if the branch moved.
    pub sha: String,
    /// Title of the commit made (merge and squash), GitHub's when empty.
    pub title: String,
    /// Message of the commit made, GitHub's when empty.
    pub message: String,
}

/// Longest commit message sent.
const MAX_MESSAGE: usize = 65_536;

impl MergeRequest {
    fn validate(&self) -> Result<(), AppError> {
        if !is_sha(&self.sha) {
            return Err(bad("sha"));
        }
        if self.title.chars().count() > 256 || self.title.chars().any(char::is_control) {
            return Err(bad("title"));
        }
        if self.message.chars().count() > MAX_MESSAGE {
            return Err(bad("message"));
        }
        Ok(())
    }
}

/// What keeps a pull request from being merged now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// It is a draft.
    Draft,
    /// Its branch conflicts with the base branch.
    Conflicts,
    /// Its branch is behind the base branch, which requires it up to date.
    Behind,
    /// Checks failed.
    ChecksFailed,
    /// Checks still run.
    ChecksPending,
    /// A rule of the branch is not met (required reviews, for instance).
    Rules,
    /// GitHub has not computed whether it can be merged yet.
    Computing,
}

/// Why `pull` cannot be merged now; empty when it can. Closed and merged
/// ones have nothing to merge.
#[must_use]
pub fn blockers(pull: &PullRequest, checks: &Checks) -> Vec<Blocker> {
    let mut out = Vec::new();
    match pull.status() {
        PullStatus::Draft => out.push(Blocker::Draft),
        PullStatus::Open => {}
        PullStatus::Closed | PullStatus::Merged => return out,
    }
    if pull.mergeable == Some(false) || pull.mergeable_state == "dirty" {
        out.push(Blocker::Conflicts);
    }
    if pull.mergeable_state == "behind" {
        out.push(Blocker::Behind);
    }
    match checks.state {
        CheckState::Failure => out.push(Blocker::ChecksFailed),
        CheckState::Pending => out.push(Blocker::ChecksPending),
        CheckState::Success | CheckState::None => {}
    }
    // "blocked" with nothing else known: a rule such as required reviews.
    if pull.mergeable_state == "blocked"
        && !out
            .iter()
            .any(|b| matches!(b, Blocker::ChecksFailed | Blocker::ChecksPending))
    {
        out.push(Blocker::Rules);
    }
    if pull.mergeable.is_none() && out.is_empty() && pull.status() == PullStatus::Open {
        out.push(Blocker::Computing);
    }
    out
}

impl Repository {
    /// The merge methods the repository accepts, in GitHub's order (all
    /// when it did not say).
    #[must_use]
    pub fn merge_methods(&self) -> Vec<MergeMethod> {
        [
            (MergeMethod::Merge, self.allow_merge_commit),
            (MergeMethod::Squash, self.allow_squash_merge),
            (MergeMethod::Rebase, self.allow_rebase_merge),
        ]
        .into_iter()
        .filter(|(_, allowed)| allowed.unwrap_or(true))
        .map(|(m, _)| m)
        .collect()
    }
}

/// A check to run again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rerun {
    /// A job of GitHub Actions.
    Job(u64),
    /// A check run of another application (asked to run again).
    CheckRun(u64),
}

/// The job of GitHub Actions a check run shows, from its details address
/// (`…/actions/runs/{run}/job/{job}`).
#[must_use]
pub fn job_of(details_url: &str) -> Option<u64> {
    let (_, rest) = details_url.split_once("/actions/runs/")?;
    let (_, job) = rest.split_once("/job/")?;
    job.split(['/', '?', '#']).next()?.parse().ok()
}

/// A GraphQL node identifier, checked before it is sent.
pub(crate) fn node(id: &str) -> Result<&str, AppError> {
    if id.is_empty()
        || id.len() > 100
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '='))
    {
        return Err(bad("node"));
    }
    Ok(id)
}

const fn graphql_method(method: MergeMethod) -> &'static str {
    match method {
        MergeMethod::Merge => "MERGE",
        MergeMethod::Squash => "SQUASH",
        MergeMethod::Rebase => "REBASE",
    }
}

impl Client {
    /// Runs a GraphQL request; GitHub answers 200 even when it refuses, its
    /// errors are in the body. A query only reads: its answer is kept, and it
    /// does not wait for the writes.
    ///
    /// # Errors
    ///
    /// `GITHUB_VALIDATION` (refused), `GITHUB_*`.
    pub fn graphql(&self, query: &str, variables: &Value) -> Result<Value, AppError> {
        let reply: Value = if query.trim_start().starts_with("mutation") {
            let body = json!({ "query": query, "variables": variables });
            self.write_at(self.place_of(variables), "POST", "/graphql", Some(&body))?
                .unwrap_or(Value::Null)
        } else {
            self.graphql_kept(query, variables)?
        };
        if let Some(error) = reply["errors"].as_array().and_then(|e| e.first()) {
            return Err(AppError::new(ErrorCode::GitHubValidation)
                .param("message", error["message"].as_str().unwrap_or_default()));
        }
        Ok(reply["data"].clone())
    }

    /// Merges a pull request as `request` says, only if its branch is still
    /// at the commit the user saw.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (not mergeable, the branch
    /// moved, method not allowed), `GITHUB_*`.
    pub fn merge_pull_as(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        request: &MergeRequest,
    ) -> Result<(), AppError> {
        request.validate()?;
        if number == 0 {
            return Err(bad("number"));
        }
        let path = format!("{}/pulls/{number}/merge", repo_path(owner, name)?);
        let mut body = json!({ "merge_method": request.method.as_str(), "sha": request.sha });
        if request.method != MergeMethod::Rebase {
            if !request.title.trim().is_empty() {
                body["commit_title"] = json!(request.title.trim());
            }
            if !request.message.trim().is_empty() {
                body["commit_message"] = json!(request.message);
            }
        }
        self.write::<Value>("PUT", &path, Some(&body)).map(drop)
    }

    /// Deletes a branch on GitHub (after its pull request was merged).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (protected), `GITHUB_*`.
    pub fn delete_branch(&self, owner: &str, name: &str, branch: &str) -> Result<(), AppError> {
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let segments: Vec<String> = branch.split('/').map(wire::path_segment).collect();
        let path = format!(
            "{}/git/refs/heads/{}",
            repo_path(owner, name)?,
            segments.join("/")
        );
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// Brings the branch of a pull request up to date with its base (a
    /// merge commit on GitHub), only if it is still at `sha`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (conflicts), `GITHUB_*`.
    pub fn update_branch(&self, owner: &str, name: &str, number: u64, sha: &str) -> Result<(), AppError> {
        if !is_sha(sha) {
            return Err(bad("sha"));
        }
        if number == 0 {
            return Err(bad("number"));
        }
        let path = format!("{}/pulls/{number}/update-branch", repo_path(owner, name)?);
        self.write::<Value>("PUT", &path, Some(&json!({ "expected_head_sha": sha })))
            .map(drop)
    }

    /// The same with a rebase: the commits of the branch are written again
    /// on top of its base.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (conflicts), `GITHUB_*`.
    pub fn rebase_branch(&self, node_id: &str, sha: &str) -> Result<(), AppError> {
        if !is_sha(sha) {
            return Err(bad("sha"));
        }
        self.graphql(
            "mutation($id: ID!, $sha: GitObjectID!) { updatePullRequestBranch(input: {pullRequestId: $id, \
             expectedHeadOid: $sha, updateMethod: REBASE}) { clientMutationId } }",
            &json!({ "id": node(node_id)?, "sha": sha }),
        )
        .map(drop)
    }

    /// Asks GitHub to merge the pull request once its checks and rules are
    /// met (`Some`), or not any more (`None`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (auto-merge off in the
    /// repository), `GITHUB_*`.
    pub fn set_auto_merge(
        &self,
        node_id: &str,
        merge: Option<(MergeMethod, &str, &str)>,
    ) -> Result<(), AppError> {
        let id = node(node_id)?;
        match merge {
            Some((method, title, message)) => {
                let query = "mutation($id: ID!, $method: PullRequestMergeMethod!, $title: String, $body: String) { \
                             enablePullRequestAutoMerge(input: {pullRequestId: $id, mergeMethod: $method, \
                             commitHeadline: $title, commitBody: $body}) { clientMutationId } }";
                let blank = |s: &str| if s.trim().is_empty() { Value::Null } else { json!(s) };
                self.graphql(query, &json!({ "id": id, "method": graphql_method(method), "title": blank(title), "body": blank(message) }),
                )
                .map(drop)
            }
            None => self.graphql("mutation($id: ID!) { disablePullRequestAutoMerge(input: {pullRequestId: $id}) { clientMutationId } }", &json!({ "id": id }),
                )
                .map(drop),
        }
    }

    /// Adds a pull request to the merge queue of its base branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn enqueue_pull(&self, node_id: &str) -> Result<(), AppError> {
        let id = node(node_id)?;
        self.graphql(
            "mutation($id: ID!) { enqueuePullRequest(input: {pullRequestId: $id}) { clientMutationId } }",
            &json!({ "id": id }),
        )
        .map(drop)
    }

    /// Whether `branch` merges through a merge queue.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn merge_queue(&self, owner: &str, name: &str, branch: &str) -> Result<bool, AppError> {
        repo_path(owner, name)?;
        if !valid_branch(branch) {
            return Err(bad("branch"));
        }
        let data = self.graphql(
            "query($owner: String!, $name: String!, $branch: String!) { \
             repository(owner: $owner, name: $name) { mergeQueue(branch: $branch) { id } } }",
            &json!({ "owner": owner, "name": name, "branch": branch }),
        )?;
        Ok(!data["repository"]["mergeQueue"].is_null())
    }

    /// Runs a check again: the job of GitHub Actions, or the check run of
    /// another application.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*` (the scope
    /// `workflow` is needed for a job).
    pub fn rerun_check(&self, owner: &str, name: &str, rerun: Rerun) -> Result<(), AppError> {
        let repo = repo_path(owner, name)?;
        let path = match rerun {
            Rerun::Job(id) => format!("{repo}/actions/jobs/{id}/rerun"),
            Rerun::CheckRun(id) => format!("{repo}/check-runs/{id}/rerequest"),
        };
        self.write::<Value>("POST", &path, None).map(drop)
    }
}

/// The automatic merge asked for a pull request.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct AutoMerge {
    /// `merge`, `squash` or `rebase`.
    #[serde(default)]
    pub merge_method: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pulls::Check;

    fn pull(state: &str, draft: bool, mergeable: Option<bool>, merge_state: &str) -> PullRequest {
        PullRequest {
            number: 1,
            state: state.into(),
            draft,
            mergeable,
            mergeable_state: merge_state.into(),
            ..PullRequest::default()
        }
    }

    fn checks(state: CheckState) -> Checks {
        Checks {
            items: vec![Check {
                state,
                ..Check::default()
            }],
            state,
        }
    }

    #[test]
    fn what_blocks_a_merge_is_said() {
        let none = Checks::default();
        assert_eq!(blockers(&pull("open", false, Some(true), "clean"), &none), []);
        assert_eq!(
            blockers(&pull("open", true, Some(true), "draft"), &none),
            [Blocker::Draft]
        );
        assert_eq!(
            blockers(
                &pull("open", false, Some(false), "dirty"),
                &checks(CheckState::Failure)
            ),
            [Blocker::Conflicts, Blocker::ChecksFailed]
        );
        assert_eq!(
            blockers(&pull("open", false, Some(true), "blocked"), &none),
            [Blocker::Rules]
        );
        assert_eq!(
            blockers(
                &pull("open", false, Some(true), "blocked"),
                &checks(CheckState::Pending)
            ),
            [Blocker::ChecksPending]
        );
        assert_eq!(
            blockers(&pull("open", false, Some(true), "behind"), &none),
            [Blocker::Behind]
        );
        assert_eq!(
            blockers(&pull("open", false, None, "unknown"), &none),
            [Blocker::Computing]
        );
        assert_eq!(blockers(&pull("closed", false, None, ""), &none), []);
    }

    #[test]
    fn actions_jobs_are_found_in_check_addresses() {
        assert_eq!(
            job_of("https://github.com/o/r/actions/runs/12/job/345"),
            Some(345)
        );
        assert_eq!(
            job_of("https://github.com/o/r/actions/runs/12/job/345?pr=3"),
            Some(345)
        );
        assert_eq!(job_of("https://ci.example.com/build/9"), None);
    }

    #[test]
    fn the_repository_says_which_methods_it_accepts() {
        let repo = Repository {
            allow_merge_commit: Some(false),
            allow_rebase_merge: Some(true),
            ..Repository::default()
        };
        assert_eq!(repo.merge_methods(), [MergeMethod::Squash, MergeMethod::Rebase]);
        assert_eq!(Repository::default().merge_methods().len(), 3);
    }

    #[test]
    fn a_merge_is_checked_before_it_is_sent() {
        let request = MergeRequest {
            method: MergeMethod::Squash,
            sha: "zz".into(),
            title: String::new(),
            message: String::new(),
        };
        assert!(request.validate().is_err());
    }
}
