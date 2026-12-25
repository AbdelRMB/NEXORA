//! The labels and milestones of a project's repository, and the branch
//! that answers an issue.

use nexora_core::AppError;
use nexora_github::{Label, LabelDraft, MilestoneDraft, MilestoneInfo, Priority};

use super::GitHubService;

/// Longest part of a branch name taken from a title.
const MAX_SLUG: usize = 50;

/// What the issues of a repository are sorted with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sorting {
    /// Its labels.
    pub labels: Vec<Label>,
    /// Its milestones, open ones first, the soonest due first.
    pub milestones: Vec<MilestoneInfo>,
}

/// A change to a label or a milestone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortingChange {
    /// A new label, or what the one of this name becomes.
    Label(Option<String>, LabelDraft),
    /// This label deleted.
    DeleteLabel(String),
    /// A new milestone, or what the one of this number becomes.
    Milestone(Option<u64>, MilestoneDraft),
    /// This milestone opened again (`true`) or closed.
    OpenMilestone(u64, bool),
    /// This milestone deleted.
    DeleteMilestone(u64),
}

/// The branch proposed for an issue: `42-fix-the-zoom`.
#[must_use]
pub fn branch_for_issue(number: u64, title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if slug.len() >= MAX_SLUG {
            break;
        }
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("{number}-{slug}").trim_end_matches('-').to_string()
}

/// The issue a branch answers, from its name (`42-fix`, `fix/42-zoom`).
pub(super) fn issue_of_branch(branch: &str) -> Option<u64> {
    let name = branch.rsplit('/').next()?;
    let (number, rest) = name.split_once('-').unwrap_or((name, "-"));
    let usual = !number.starts_with('0') && !rest.is_empty();
    number.parse().ok().filter(|n| *n > 0 && usual)
}

impl GitHubService {
    /// The labels and milestones of the repository of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn sorting(&self, project_id: &str, force: bool) -> Result<Sorting, AppError> {
        let item = self.project(project_id)?;
        let client = &self.inner.client;
        let mut milestones = client.all_milestones(&item.owner, &item.name, force)?;
        milestones.sort_by_key(|m| (m.state == "closed", m.due_day().unwrap_or(i64::MAX), m.number));
        Ok(Sorting {
            labels: client.labels(&item.owner, &item.name)?,
            milestones,
        })
    }

    /// Creates, changes or deletes a label or a milestone.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_VALIDATION` (the name is
    /// taken), `GITHUB_*`.
    pub fn change_sorting(&self, project_id: &str, change: &SortingChange) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (c, owner, name) = (&self.inner.client, &item.owner, &item.name);
        match change {
            SortingChange::Label(None, label) => c.create_label(owner, name, label),
            SortingChange::Label(Some(current), label) => c.edit_label(owner, name, current, label),
            SortingChange::DeleteLabel(label) => c.delete_label(owner, name, label),
            SortingChange::Milestone(number, milestone) => c.save_milestone(owner, name, *number, milestone),
            SortingChange::OpenMilestone(number, open) => c.set_milestone_open(owner, name, *number, *open),
            SortingChange::DeleteMilestone(number) => c.delete_milestone(owner, name, *number),
        }
    }

    /// Creates the branch `branch` from the default branch fetched last
    /// (else from the current one), and checks it out.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GIT_REF_INVALID`, `GIT_BRANCH_EXISTS`, `GIT_*`.
    pub fn start_branch(&self, project_id: &str, branch: &str) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let git = &self.inner.git;
        let start = format!("{}/{}", item.remote, item.default_branch);
        let known = !item.default_branch.is_empty()
            && git
                .head_of(project_id, &format!("refs/remotes/{start}"))
                .is_ok_and(|sha| !sha.is_empty());
        git.create_branch(project_id, branch, if known { &start } else { "" }, true)
    }

    /// `body` with the line that closes the issue `head` is named after,
    /// when that issue is open and not named yet.
    pub(super) fn closing(&self, owner: &str, name: &str, head: &str, body: String) -> String {
        let Some(number) = issue_of_branch(head) else {
            return body;
        };
        let known = self
            .inner
            .client
            .issue(Priority::User, owner, name, number, false);
        if body.contains(&format!("#{number}")) || !known.is_ok_and(|i| i.state == "open") {
            return body;
        }
        let end = if body.is_empty() { "" } else { "\n\n" };
        format!("{}{end}Closes #{number}\n", body.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_named_after_its_issue() {
        assert_eq!(branch_for_issue(42, "Fix: the *Zoom* !"), "42-fix-the-zoom");
        assert_eq!(branch_for_issue(7, "Réparer l’écran"), "7-réparer-l-écran");
        assert_eq!(branch_for_issue(7, "…"), "7");
        assert!(branch_for_issue(1, &"long ".repeat(40)).len() < 60);
    }

    #[test]
    fn the_issue_is_read_back_from_the_branch() {
        for (branch, issue) in [
            ("42-fix-the-zoom", Some(42)),
            ("fix/42-zoom", Some(42)),
            ("42", Some(42)),
            ("main", None),
            ("0-x", None),
            ("2026.1", None),
            ("v2-x", None),
        ] {
            assert_eq!(issue_of_branch(branch), issue, "{branch}");
        }
    }
}
