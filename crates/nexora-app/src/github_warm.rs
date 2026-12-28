//! The GitHub pages are read before they are opened: with their answers
//! kept, they show at once. One request after the other, only what is
//! missing or old, and never with more than half of the quota.

use std::time::Duration;

use nexora_core::{AppError, CancelToken};
use nexora_github::PullState;
use nexora_jobs::{Scheduler, Task};

use super::GitHubService;
use crate::extensions::ids;

/// How often the pages are read ahead.
const EVERY: Duration = Duration::from_mins(15);
/// After the start of the application, which comes first.
const FIRST: Duration = Duration::from_secs(5);
/// The repositories read ahead, those of the last commits.
const PROJECTS: usize = 12;
/// Among them, those whose open pull requests and issues are read too.
const PROJECTS_IN_DEPTH: usize = 4;
/// The pull requests, and the issues, of each of these.
const SUBJECTS: usize = 5;

/// Reading ahead, until something says to stop.
struct Ahead<'a> {
    github: &'a GitHubService,
    cancel: &'a CancelToken,
}

impl Ahead<'_> {
    /// The user keeps at least half of the requests of the hour.
    fn goes_on(&self) -> bool {
        let rate = self.github.status().map_or_default(|s| s.rate);
        !self.cancel.is_cancelled()
            && self.github.client.online()
            && (rate.limit == 0 || rate.remaining * 2 > rate.limit)
    }

    /// The answer of `read`, asked to GitHub unless it was a moment ago.
    fn fresh<T>(&self, read: impl Fn(&GitHubService) -> Result<T, AppError>) -> Option<T> {
        self.read(read, |fresh, _| fresh)
    }

    /// The same, for what GitHub cannot compare with the answer kept: asked
    /// only when nothing is kept.
    fn once<T>(&self, read: impl Fn(&GitHubService) -> Result<T, AppError>) -> Option<T> {
        self.read(read, |_, whole| whole)
    }

    fn read<T>(
        &self,
        read: impl Fn(&GitHubService) -> Result<T, AppError>,
        enough: impl Fn(bool, bool) -> bool,
    ) -> Option<T> {
        if let Some(kept) = self.github.kept(&read)
            && enough(kept.fresh, kept.whole)
        {
            return Some(kept.value);
        }
        if !self.goes_on() {
            return None;
        }
        read(self.github)
            .inspect_err(|e| tracing::debug!(error = %e, "page not read ahead"))
            .ok()
    }

    fn project(&self, id: &str, in_depth: bool) {
        let pulls = self.fresh(|g| g.pull_requests(id, PullState::Open, false));
        let issues = self.fresh(|g| g.issues(id, PullState::Open, false));
        self.fresh(|g| g.runs(id, false));
        if let Some(refs) = self.fresh(|g| g.code_refs(id, false))
            && let Some(first) = refs.branches.first()
        {
            self.once(|g| g.code_tree(id, &first.sha));
            self.fresh(|g| g.code_home(id, &first.sha, false));
            self.once(|g| g.attention(id));
        }
        if let Some(refs) = self.fresh(|g| g.timeline_refs(id, false))
            && let Some(first) = refs.branches.first()
        {
            self.fresh(|g| g.timeline(id, first, 1, false));
        }
        self.fresh(|g| g.releases(id, false));
        self.once(|g| g.discussions(id, None));
        if !in_depth {
            return;
        }
        for pull in pulls.iter().flatten().take(SUBJECTS) {
            self.once(|g| g.pull_request(id, pull.number, Some(&pull.head.sha), false));
        }
        for issue in issues.iter().flatten().take(SUBJECTS) {
            self.once(|g| g.issue(id, issue.number, false));
        }
    }
}

impl GitHubService {
    /// Reads ahead what the GitHub pages show first.
    fn read_ahead(&self, cancel: &CancelToken) -> Result<(), AppError> {
        let ahead = Ahead { github: self, cancel };
        let mut items = self.items()?;
        items.sort_by_key(|i| std::cmp::Reverse(i.last_commit_at));
        ahead.fresh(|g| g.my_pulls(false));
        ahead.fresh(|g| g.inbox(false, false));
        for (i, item) in items.iter().take(PROJECTS).enumerate() {
            if !ahead.goes_on() {
                return Ok(());
            }
            ahead.project(&item.project_id, i < PROJECTS_IN_DEPTH);
        }
        ahead.fresh(|g| g.explore_home(false));
        ahead.fresh(|g| g.gists(false, false));
        ahead.once(GitHubService::stars);
        if let Some(boards) = ahead.once(GitHubService::boards)
            && let Some(first) = boards.list.first()
        {
            ahead.once(|g| g.board(&first.id));
        }
        Ok(())
    }

    /// Reads the pages ahead from time to time, unless GitHub is only asked
    /// by hand.
    pub(super) fn schedule_ahead(&self, scheduler: &Scheduler) {
        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new(
                "github.ahead",
                || EVERY,
                move |cancel| this.inner.extensions.run(ids::GITHUB, || this.read_ahead(cancel)),
            )
            .first_delay(FIRST)
            .ready(move || {
                due.inner.extensions.enabled(ids::GITHUB)
                    && due.sync_interval().is_some()
                    && due.client.online()
                    && due.connected()
            }),
        );
    }
}
