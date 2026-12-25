//! The history of a branch, of this computer and of GitHub at once: which
//! commits are not pushed, which are not fetched, and where the two part.

use std::collections::HashSet;

use nexora_core::{AppError, ErrorCode};
use nexora_git::{Commit, LogOptions};
use nexora_github::{COMMIT_PAGE, CommitFiles, PullCommit, Range, time_millis};

use super::{GitHubService, Repo};
use crate::git::CommitDetail;

/// Where a commit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// On this computer and on GitHub.
    Both,
    /// On this computer only: not pushed.
    Local,
    /// On GitHub only: not fetched, or not in the branch of this computer.
    Remote,
}

/// A commit of the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineCommit {
    /// Its hash.
    pub sha: String,
    /// The first line of its message.
    pub title: String,
    /// Its author, as Git has it.
    pub author: String,
    /// The GitHub account of its author, when known.
    pub login: String,
    /// When it was written, Unix milliseconds.
    pub at: i64,
    /// GitHub verified its signature.
    pub verified: bool,
    /// Where it is.
    pub presence: Presence,
}

/// Where a branch is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BranchAt {
    /// On this computer and on GitHub.
    #[default]
    Both,
    /// On this computer only.
    Here,
    /// On GitHub only.
    There,
    /// GitHub did not answer: the last fetch stands for it.
    Offline,
}

/// The history of a branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Timeline {
    /// The commits, most recent first.
    pub commits: Vec<TimelineCommit>,
    /// There are older ones.
    pub more: bool,
    /// Where the branch is.
    pub at: BranchAt,
    /// Where both parted: the last commit they share.
    pub fork: Option<String>,
}

/// The names of the branches and tags of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimelineRefs {
    /// The branches of GitHub and of this computer, the one checked out
    /// first.
    pub branches: Vec<String>,
    /// The tags of GitHub.
    pub tags: Vec<String>,
    /// The default branch of GitHub.
    pub default: String,
}

/// A part of a history: the commits read, and whether there are older ones.
struct Window<T> {
    commits: Vec<T>,
    more: bool,
}

fn from_local(c: &Commit, presence: Presence) -> TimelineCommit {
    TimelineCommit {
        sha: c.hash.clone(),
        title: c.subject.clone(),
        author: c.author_name.clone(),
        login: String::new(),
        at: c.author_time.saturating_mul(1000),
        verified: false,
        presence,
    }
}

fn from_remote(c: &PullCommit, presence: Presence) -> TimelineCommit {
    TimelineCommit {
        sha: c.sha.clone(),
        title: c.title().to_string(),
        author: c.commit.author.name.clone(),
        login: c.author.as_ref().map_or_default(|a| a.login.clone()),
        at: time_millis(&c.commit.author.date),
        verified: c.commit.verification.verified,
        presence,
    }
}

/// Joins two histories, each most recent first: their order is kept, and a
/// commit of only one of them comes before the next one they share. Stops
/// where one of them was not read further: what follows is not known yet.
fn join(local: &Window<Commit>, remote: &Window<PullCommit>) -> (Vec<TimelineCommit>, bool) {
    let here: HashSet<&str> = local.commits.iter().map(|c| c.hash.as_str()).collect();
    let there: HashSet<&str> = remote.commits.iter().map(|c| c.sha.as_str()).collect();
    let mut done: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    let (mut mine, mut theirs) = (0, 0);
    loop {
        while local
            .commits
            .get(mine)
            .is_some_and(|c| done.contains(c.hash.as_str()))
        {
            mine += 1;
        }
        while remote
            .commits
            .get(theirs)
            .is_some_and(|c| done.contains(c.sha.as_str()))
        {
            theirs += 1;
        }
        let (next, other) = (local.commits.get(mine), remote.commits.get(theirs));
        if (next.is_none() && local.more) || (other.is_none() && remote.more) {
            return (out, true);
        }
        let next = next.map(|c| (c, !there.contains(c.hash.as_str())));
        let other = other.map(|c| (c, !here.contains(c.sha.as_str())));
        match (next, other) {
            (None, None) => return (out, false),
            (Some((x, true)), Some((y, true))) => {
                if x.author_time.saturating_mul(1000) >= time_millis(&y.commit.author.date) {
                    out.push(from_local(x, Presence::Local));
                    mine += 1;
                } else {
                    out.push(from_remote(y, Presence::Remote));
                    theirs += 1;
                }
            }
            (Some((x, true)), _) => {
                out.push(from_local(x, Presence::Local));
                mine += 1;
            }
            (_, Some((y, true))) => {
                out.push(from_remote(y, Presence::Remote));
                theirs += 1;
            }
            // Shared: what GitHub knows of it (account, signature) is shown.
            (_, Some((y, false))) => {
                out.push(from_remote(y, Presence::Both));
                done.insert(y.sha.as_str());
            }
            (Some((x, false)), None) => {
                out.push(from_local(x, Presence::Both));
                done.insert(x.hash.as_str());
            }
        }
    }
}

/// Where both parted, when each has commits of its own.
fn fork_of(commits: &[TimelineCommit]) -> Option<String> {
    let last = |p: Presence| commits.iter().rposition(|c| c.presence == p);
    let after = last(Presence::Local)?.max(last(Presence::Remote)?);
    commits[after..]
        .iter()
        .find(|c| c.presence == Presence::Both)
        .map(|c| c.sha.clone())
}

impl GitHubService {
    /// The branches and tags whose history can be shown. Without GitHub,
    /// those of this computer.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*` when this computer
    /// has no branch either.
    pub fn timeline_refs(&self, project_id: &str, force: bool) -> Result<TimelineRefs, AppError> {
        let item = self.project(project_id)?;
        let refs = self.code_refs(project_id, force);
        let mut branches: Vec<String> = Vec::new();
        if !item.detached && !item.branch.is_empty() {
            branches.push(item.branch.clone());
        }
        let here = self.inner.git.branches(project_id).unwrap_or_default();
        let there = refs.as_ref().map_or(&[][..], |r| r.branches.as_slice());
        let names = there
            .iter()
            .map(|b| &b.name)
            .chain(here.iter().filter(|b| !b.remote).map(|b| &b.name));
        for name in names {
            if !branches.contains(name) {
                branches.push(name.clone());
            }
        }
        match refs {
            Err(e) if branches.is_empty() => Err(e),
            Err(_) => Ok(TimelineRefs {
                branches,
                default: item.default_branch,
                tags: Vec::new(),
            }),
            Ok(refs) => Ok(TimelineRefs {
                branches,
                tags: refs.tags.into_iter().map(|t| t.name).collect(),
                default: refs.default,
            }),
        }
    }

    /// The history of `branch`, its `pages` first pages. Without GitHub,
    /// what was fetched last stands for it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `INVALID_ARGUMENT`,
    /// `GITHUB_*` when neither GitHub nor this computer has the branch,
    /// `GIT_*`.
    pub fn timeline(
        &self,
        project_id: &str,
        branch: &str,
        pages: usize,
        force: bool,
    ) -> Result<Timeline, AppError> {
        let item = self.project(project_id)?;
        let git = &self.inner.git;
        let max = pages.max(1) * COMMIT_PAGE;
        let log = |reference: String| -> Result<Window<Commit>, AppError> {
            let mut commits = Vec::new();
            while commits.len() < max {
                let options = LogOptions {
                    reference: reference.clone(),
                    skip: commits.len(),
                    max: (max - commits.len()).min(nexora_git::MAX_LOG_PAGE),
                    ..LogOptions::default()
                };
                let page = git.log(project_id, &options)?;
                let last = page.len() < options.max;
                commits.extend(page);
                if last {
                    return Ok(Window { commits, more: false });
                }
            }
            Ok(Window { commits, more: true })
        };
        let there = |reference: &str| {
            git.head_of(project_id, reference)
                .is_ok_and(|sha| !sha.is_empty())
        };
        let (local, tracking) = (
            format!("refs/heads/{branch}"),
            format!("refs/remotes/{}/{branch}", item.remote),
        );
        let local = if there(&local) { Some(log(local)?) } else { None };
        let remote = self.remote_window(&item, branch, pages.max(1), force);
        let mut timeline = Timeline::default();
        match (local, remote) {
            (Some(local), Ok(remote)) => {
                (timeline.commits, timeline.more) = join(&local, &remote);
            }
            (None, Ok(remote)) => {
                timeline.at = BranchAt::There;
                timeline.commits = remote
                    .commits
                    .iter()
                    .map(|c| from_remote(c, Presence::Remote))
                    .collect();
                timeline.more = remote.more;
            }
            (Some(local), Err(e)) if e.code() == ErrorCode::GitHubNotFound => {
                timeline.at = BranchAt::Here;
                timeline.commits = local
                    .commits
                    .iter()
                    .map(|c| from_local(c, Presence::Local))
                    .collect();
                timeline.more = local.more;
            }
            (local, Err(e)) => {
                timeline.at = BranchAt::Offline;
                let fetched = if there(&tracking) {
                    Some(log(tracking)?)
                } else {
                    None
                };
                (timeline.commits, timeline.more) = match (local, fetched) {
                    (None, None) => return Err(e),
                    (Some(only), None) | (None, Some(only)) => {
                        let commits = only.commits.iter().map(|c| from_local(c, Presence::Both));
                        (commits.collect(), only.more)
                    }
                    (Some(local), Some(fetched)) => {
                        let fetched = Window {
                            commits: fetched.commits.iter().map(as_remote).collect(),
                            more: fetched.more,
                        };
                        join(&local, &fetched)
                    }
                };
            }
        }
        timeline.fork = fork_of(&timeline.commits);
        Ok(timeline)
    }

    /// The first `pages` pages GitHub has of `branch`.
    fn remote_window(
        &self,
        item: &Repo,
        branch: &str,
        pages: usize,
        force: bool,
    ) -> Result<Window<PullCommit>, AppError> {
        let mut out = Window {
            commits: Vec::new(),
            more: false,
        };
        for page in 1..=pages {
            let read = self
                .inner
                .client
                .branch_commits(&item.owner, &item.name, branch, page, force)?;
            out.commits.extend(read.commits);
            out.more = read.more;
            if !read.more {
                break;
            }
        }
        Ok(out)
    }

    /// A commit GitHub has, with its files.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn remote_commit(&self, project_id: &str, sha: &str) -> Result<CommitFiles, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.commit_with_files(&item.owner, &item.name, sha)
    }

    /// A commit of this computer, with its files.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GIT_*`.
    pub fn local_commit(&self, project_id: &str, sha: &str) -> Result<CommitDetail, AppError> {
        self.inner.git.commit_detail(project_id, sha)
    }

    /// What `head` has that `base` has not, on GitHub.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn compare_refs(&self, project_id: &str, base: &str, head: &str) -> Result<Range, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .compare_refs(&item.owner, &item.name, base, head)
    }
}

/// A commit fetched, as GitHub would give it.
fn as_remote(c: &Commit) -> PullCommit {
    let mut out = PullCommit {
        sha: c.hash.clone(),
        ..PullCommit::default()
    };
    out.commit.message.clone_from(&c.subject);
    out.commit.author.name.clone_from(&c.author_name);
    out.commit.author.date = nexora_github::rfc3339(c.author_time.saturating_mul(1000));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(list: &[(&str, i64)], more: bool) -> Window<Commit> {
        let commits = list
            .iter()
            .map(|(hash, at)| Commit {
                hash: (*hash).into(),
                author_time: *at,
                ..Commit::default()
            })
            .collect();
        Window { commits, more }
    }

    fn remote(list: &[(&str, i64)], more: bool) -> Window<PullCommit> {
        let commits = local(list, more).commits.iter().map(as_remote).collect();
        Window { commits, more }
    }

    fn marks(commits: &[TimelineCommit]) -> String {
        let mark = |p| match p {
            Presence::Both => '=',
            Presence::Local => '+',
            Presence::Remote => '-',
        };
        commits.iter().fold(String::new(), |mut out, c| {
            out.push(mark(c.presence));
            out.push_str(&c.sha);
            out.push(' ');
            out
        })
    }

    #[test]
    fn two_histories_are_joined_and_part_where_they_differ() {
        let (list, more) = join(
            &local(&[("l2", 9), ("l1", 5), ("b", 3), ("a", 1)], false),
            &remote(&[("r2", 8), ("r1", 6), ("b", 3), ("a", 1)], false),
        );
        assert_eq!(marks(&list), "+l2 -r2 -r1 +l1 =b =a ");
        assert!(!more);
        assert_eq!(fork_of(&list).as_deref(), Some("b"));
        // Only commits to push: they do not part.
        let (list, _) = join(&local(&[("c", 5), ("b", 3)], false), &remote(&[("b", 3)], false));
        assert_eq!((marks(&list).as_str(), fork_of(&list)), ("+c =b ", None));
    }

    #[test]
    fn a_rebased_commit_keeps_its_place() {
        // Its author date is older than the commit below it.
        let (list, _) = join(&local(&[("x", 1), ("b", 9)], false), &remote(&[("b", 9)], false));
        assert_eq!(marks(&list), "+x =b ");
    }

    #[test]
    fn nothing_is_said_of_what_was_not_read() {
        // GitHub has many more commits: whether `b` is there is not known.
        let (list, more) = join(
            &local(&[("b", 3), ("a", 1)], false),
            &remote(&[("r3", 9), ("r2", 8)], true),
        );
        assert_eq!((marks(&list).as_str(), more), ("-r3 -r2 ", true));
    }

    #[test]
    fn histories_without_anything_in_common_do_not_loop() {
        let (list, more) = join(&local(&[("a", 1)], false), &remote(&[("z", 2)], false));
        assert_eq!(
            (marks(&list).as_str(), more, fork_of(&list)),
            ("-z +a ", false, None)
        );
        assert_eq!(join(&local(&[], false), &remote(&[], false)), (Vec::new(), false));
    }
}
