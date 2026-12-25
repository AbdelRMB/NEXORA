//! Opening a pull request from the current branch of a project: what the
//! form starts with, the push the branch may need, then the request; and
//! the actions on a pull request (comment, close, reopen, merge).

use std::io::Read;
use std::path::Path;

use nexora_core::pathguard::Guard;
use nexora_core::{AppError, ErrorCode};
use nexora_git::{PushOptions, Status};
use nexora_github::{
    Comment, Label, MergeMethod, Milestone, NewPull, Priority, PullEdit, PullMeta, PullRequest,
};

use super::GitHubService;

/// Where GitHub looks for the template of a pull request.
const TEMPLATES: [&str; 6] = [
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "pull_request_template.md",
    "PULL_REQUEST_TEMPLATE.md",
    "docs/pull_request_template.md",
    "docs/PULL_REQUEST_TEMPLATE.md",
];
/// Largest template read.
const MAX_TEMPLATE: u64 = 64 * 1024;
/// Longest title proposed.
const MAX_TITLE: usize = 256;

/// The push a branch needs before its pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushFirst {
    /// Everything is on GitHub.
    No,
    /// The branch is not on GitHub.
    Publish,
    /// This many commits are not on GitHub.
    Commits(u32),
}

/// What the form of a new pull request starts with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullDraft {
    /// `owner/name` of the repository on GitHub.
    pub repository: String,
    /// The remote linked to it.
    pub remote: String,
    /// The current branch, under its name on GitHub.
    pub head: String,
    /// The default branch.
    pub base: String,
    /// The branches of the remote, the default one first.
    pub bases: Vec<String>,
    /// Subject of the last commit.
    pub title: String,
    /// The template of the repository, if any.
    pub body: String,
    /// The push it needs.
    pub push: PushFirst,
}

/// What the reviewers, assignees, labels and milestone of a pull request
/// can be chosen from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullChoices {
    /// Logins of the collaborators, sorted; empty when GitHub does not
    /// show them (no push access).
    pub people: Vec<String>,
    /// Labels of the repository.
    pub labels: Vec<Label>,
    /// Open milestones.
    pub milestones: Vec<Milestone>,
}

/// The name of the current branch on `remote` and the push it needs.
///
/// # Errors
///
/// `INVALID_ARGUMENT` without a branch (detached, no commit), or when the
/// branch follows another remote: its tracking is never changed silently.
fn head_of(status: &Status, remote: &str) -> Result<(String, PushFirst), AppError> {
    let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
    let head = &status.head;
    if head.detached || head.unborn || head.branch.is_empty() {
        return Err(invalid("head"));
    }
    if status.upstream.is_empty() {
        return Ok((head.branch.clone(), PushFirst::Publish));
    }
    let name = status
        .upstream
        .strip_prefix(remote)
        .and_then(|n| n.strip_prefix('/'))
        .ok_or_else(|| invalid("upstream"))?;
    let push = match status.ahead_behind {
        // The upstream is configured but gone from the remote.
        None => PushFirst::Publish,
        Some(a) if a.ahead > 0 => PushFirst::Commits(a.ahead),
        Some(_) => PushFirst::No,
    };
    Ok((name.to_string(), push))
}

/// The template of the pull requests, empty without one. Links leaving the
/// repository are refused.
fn template(dir: &Path) -> String {
    let Ok(guard) = Guard::new(&[dir.display().to_string()]) else {
        return String::new();
    };
    TEMPLATES
        .iter()
        .find_map(|rel| {
            let path = guard.join(dir, rel).ok()?;
            let file = std::fs::File::open(path).ok()?;
            let meta = file.metadata().ok()?;
            if !meta.is_file() || meta.len() > MAX_TEMPLATE {
                return None;
            }
            let mut text = String::new();
            file.take(MAX_TEMPLATE).read_to_string(&mut text).ok()?;
            Some(text.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
        })
        .unwrap_or_default()
}

impl GitHubService {
    /// What a pull request from the current branch of a project starts
    /// with. Sends nothing.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (no branch to propose), `GIT_*`,
    /// `GITHUB_*`.
    pub fn pull_draft(&self, project_id: &str) -> Result<PullDraft, AppError> {
        let item = self.project(project_id)?;
        let details = self.inner.git.details(project_id)?;
        let (head, push) = head_of(&details.status, &item.remote)?;
        let base = if item.default_branch.is_empty() {
            self.inner
                .client
                .repository(Priority::User, &item.owner, &item.name, false)?
                .default_branch
                .unwrap_or_default()
        } else {
            item.default_branch
        };
        let bases = self.bases(project_id, &item.remote, &base)?;
        let body = self.closing(&item.owner, &item.name, &head, template(Path::new(&item.path)));
        Ok(PullDraft {
            repository: format!("{}/{}", item.owner, item.name),
            remote: item.remote,
            head,
            base,
            bases,
            title: details
                .last_commit
                .map_or_else(String::new, |c| c.subject.chars().take(MAX_TITLE).collect()),
            body,
            push,
        })
    }

    /// Pushes the current branch if `draft` says so, then opens the pull
    /// request. The branch must still be the one of the draft: another one
    /// could have been checked out meanwhile.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GIT_*` (nothing is opened when the push fails),
    /// `GITHUB_*`.
    pub fn create_pull_request(
        &self,
        project_id: &str,
        draft: &PullDraft,
        new: &NewPull,
    ) -> Result<PullRequest, AppError> {
        new.validate()?;
        let item = self.project(project_id)?;
        let status = self.inner.git.details(project_id)?.status;
        let (head, push) = head_of(&status, &item.remote)?;
        if head != new.head || format!("{}/{}", item.owner, item.name) != draft.repository {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "head"));
        }
        match push {
            PushFirst::No => {}
            // Only what the user was told about is pushed.
            _ if draft.push == PushFirst::No => {}
            PushFirst::Publish => self.inner.git.push(
                project_id,
                PushOptions {
                    set_upstream: true,
                    remote: item.remote.clone(),
                    ..PushOptions::default()
                },
            )?,
            PushFirst::Commits(_) => self.inner.git.push(project_id, PushOptions::default())?,
        }
        self.inner.client.create_pull(&item.owner, &item.name, new)
    }

    /// The branches of `remote` a pull request can go into, `first` first.
    fn bases(&self, project_id: &str, remote: &str, first: &str) -> Result<Vec<String>, AppError> {
        let prefix = format!("{remote}/");
        let mut bases: Vec<String> = self
            .inner
            .git
            .branches(project_id)?
            .into_iter()
            .filter(|b| b.remote)
            .filter_map(|b| b.name.strip_prefix(&prefix).map(String::from))
            .filter(|b| b != "HEAD" && b != first)
            .collect();
        bases.sort();
        if !first.is_empty() {
            bases.insert(0, first.to_string());
        }
        Ok(bases)
    }

    /// The branches a pull request of a project can go into, `current`
    /// (its base) first.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GIT_*`.
    pub fn pull_bases(&self, project_id: &str, current: &str) -> Result<Vec<String>, AppError> {
        let item = self.project(project_id)?;
        self.bases(project_id, &item.remote, current)
    }

    /// Changes the title, the description or the base of a pull request.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn edit_pull(&self, project_id: &str, number: u64, edit: &PullEdit) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .edit_pull(&item.owner, &item.name, number, edit)
            .map(drop)
    }

    /// Turns a pull request into a draft, or marks it ready for review.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_pull_draft(&self, node_id: &str, draft: bool) -> Result<(), AppError> {
        self.inner.client.set_pull_draft(node_id, draft)
    }

    /// What the reviewers, assignees, labels and milestone of a pull
    /// request of a project can be chosen from.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn pull_choices(&self, project_id: &str) -> Result<PullChoices, AppError> {
        let item = self.project(project_id)?;
        let client = &self.inner.client;
        // Only people with push access may list collaborators: without it
        // the lists keep the people already chosen.
        let mut people: Vec<String> = client
            .collaborators(&item.owner, &item.name)
            .map_or_else(|_| Vec::new(), |list| list.into_iter().map(|c| c.login).collect());
        people.sort_by_key(|l| l.to_lowercase());
        Ok(PullChoices {
            people,
            labels: client.labels(&item.owner, &item.name)?,
            milestones: client.milestones(&item.owner, &item.name)?,
        })
    }

    /// Changes the reviewers, assignees, labels and milestone of a pull
    /// request from `was` to `now`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_pull_meta(
        &self,
        project_id: &str,
        number: u64,
        was: &PullMeta,
        now: &PullMeta,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .set_pull_meta(&item.owner, &item.name, number, was, now)
    }

    /// Adds a comment to a pull request of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn comment_pull(&self, project_id: &str, number: u64, body: &str) -> Result<Comment, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .comment_pull(&item.owner, &item.name, number, body)
    }

    /// Closes (`open` false) or reopens a pull request of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_pull_open(&self, project_id: &str, number: u64, open: bool) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .set_pull_open(&item.owner, &item.name, number, open)
            .map(drop)
    }

    /// Merges a pull request of a project as `request` says (its branch
    /// still at the commit seen), then deletes its branch when asked.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`;
    /// the branch not deleted is only logged: the merge is done.
    pub fn merge_pull_as(
        &self,
        project_id: &str,
        pull: &PullRequest,
        request: &nexora_github::MergeRequest,
        delete_branch: bool,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let client = &self.inner.client;
        client.merge_pull_as(&item.owner, &item.name, pull.number, request)?;
        let same_repo = pull.head.repo.as_ref().is_some_and(|r| {
            r.full_name
                .eq_ignore_ascii_case(&format!("{}/{}", item.owner, item.name))
        });
        if delete_branch
            && same_repo
            && let Err(e) = client.delete_branch(&item.owner, &item.name, &pull.head.branch)
        {
            tracing::warn!(error = %e, "merged branch not deleted");
        }
        Ok(())
    }

    /// Asks GitHub to merge a pull request once it can (`Some`), or not.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn set_auto_merge(
        &self,
        node_id: &str,
        merge: Option<(MergeMethod, &str, &str)>,
    ) -> Result<(), AppError> {
        self.inner.client.set_auto_merge(node_id, merge)
    }

    /// Adds a pull request to the merge queue of its base branch.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn enqueue_pull(&self, node_id: &str) -> Result<(), AppError> {
        self.inner.client.enqueue_pull(node_id)
    }

    /// The same with a rebase, from the commit `sha`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (conflicts), `GITHUB_*`.
    pub fn rebase_pull_branch(&self, node_id: &str, sha: &str) -> Result<(), AppError> {
        self.inner.client.rebase_branch(node_id, sha)
    }

    /// Brings the branch of a pull request up to date with its base.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn update_pull_branch(&self, project_id: &str, number: u64, sha: &str) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .update_branch(&item.owner, &item.name, number, sha)
    }

    /// Runs a check of a pull request again.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn rerun_check(&self, project_id: &str, rerun: nexora_github::Rerun) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.rerun_check(&item.owner, &item.name, rerun)
    }

    /// Merges a pull request of a project if its branch is still at `sha`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`.
    pub fn merge_pull(
        &self,
        project_id: &str,
        number: u64,
        method: MergeMethod,
        sha: &str,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .merge_pull(&item.owner, &item.name, number, method, sha)
    }
}

#[cfg(test)]
mod tests {
    use nexora_git::AheadBehind;

    use super::*;

    fn status(branch: &str, upstream: &str, ahead: Option<u32>) -> Status {
        let mut s = Status::default();
        s.head.branch = branch.into();
        s.upstream = upstream.into();
        s.ahead_behind = ahead.map(|ahead| AheadBehind { ahead, behind: 0 });
        s
    }

    #[test]
    fn the_branch_is_named_as_on_github_with_the_push_it_needs() {
        let of = |s: &Status| head_of(s, "origin").unwrap();
        assert_eq!(of(&status("a", "", None)), ("a".into(), PushFirst::Publish));
        assert_eq!(
            of(&status("a", "origin/feat/b", Some(2))),
            ("feat/b".into(), PushFirst::Commits(2))
        );
        assert_eq!(of(&status("a", "origin/a", Some(0))).1, PushFirst::No);
        assert_eq!(of(&status("a", "origin/a", None)).1, PushFirst::Publish);
        assert!(head_of(&status("a", "fork/a", Some(0)), "origin").is_err());
        assert!(head_of(&status("a", "origin2/a", Some(0)), "origin").is_err());
        assert!(head_of(&status("", "", None), "origin").is_err());
    }

    #[test]
    fn the_template_is_read_where_github_looks_for_it() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(template(dir.path()), "");
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join("docs/pull_request_template.md"), "docs").unwrap();
        assert_eq!(template(dir.path()), "docs");
        std::fs::create_dir(dir.path().join(".github")).unwrap();
        std::fs::write(
            dir.path().join(".github/pull_request_template.md"),
            "\u{feff}## Why\r\n",
        )
        .unwrap();
        assert_eq!(template(dir.path()), "## Why\n");
    }
}
