//! The pull requests followed: those opened by the account, assigned to it
//! or waiting for its review. What happens to them is announced
//! ([`PULL_NEWS`]).

use std::collections::HashMap;
use std::time::Duration;

use nexora_core::{AppError, EventName};
use nexora_github::{About, PullNews, WatchedPull};
use nexora_jobs::{Scheduler, Task};

use super::{GitHubService, lock};

/// Something happened to a pull request followed. Payload: [`PullChange`].
pub const PULL_NEWS: EventName = EventName::new("github.pullNews");

/// How often they are read.
const EVERY: Duration = Duration::from_mins(5);

/// Payload of [`PULL_NEWS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullChange {
    /// The project of its repository, if it is on this computer.
    pub project_id: Option<String>,
    /// Its repository, `owner/name`.
    pub repository: String,
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// What happened.
    pub news: PullNews,
}

/// What was read last for each account; nothing before the first time.
#[derive(Debug, Default)]
pub(super) struct Watched(HashMap<String, Vec<WatchedPull>>);

impl Watched {
    /// What happened to those of `me` since the last time; nothing the first
    /// time.
    fn take(&mut self, me: &str, now: Vec<WatchedPull>) -> Vec<(WatchedPull, PullNews)> {
        let Some(before) = self.0.insert(me.to_string(), now.clone()) else {
            return Vec::new();
        };
        now.into_iter()
            .flat_map(|pull| {
                let known = before
                    .iter()
                    .find(|b| b.number == pull.number && b.repository == pull.repository);
                let news = pull.news(known, me);
                news.into_iter().map(move |n| (pull.clone(), n))
            })
            .collect()
    }
}

impl GitHubService {
    /// Reads the pull requests followed, and announces what happened.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`, database errors.
    pub fn watch_pulls(&self) -> Result<(), AppError> {
        let mut news = Vec::new();
        for account in self.accounts()?.into_iter().filter(|a| a.status == "connected") {
            let now = self.inner.client.at(About::Account(account.id)).watched_pulls()?;
            news.extend(lock(&self.inner.watched).take(&account.login, now));
        }
        if news.is_empty() {
            return Ok(());
        }
        let projects = self.projects_by_repository()?;
        for (pull, news) in news {
            self.inner.bus.publish(
                PULL_NEWS,
                PullChange {
                    project_id: projects.get(&pull.repository.to_lowercase()).cloned(),
                    repository: pull.repository,
                    number: pull.number,
                    title: pull.title,
                    news,
                },
            );
        }
        Ok(())
    }

    pub(super) fn schedule_pulls(&self, scheduler: &Scheduler) {
        let (this, due) = (self.clone(), self.clone());
        scheduler.add(
            Task::new("github.pulls", || EVERY, move |_| this.watch_pulls())
                .first_delay(Duration::from_mins(2))
                .ready(move || due.inner.client.online() && due.connected()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_announced_the_first_time() {
        let asked = WatchedPull {
            number: 1,
            to_review: true,
            ..WatchedPull::default()
        };
        let mut watched = Watched::default();
        assert_eq!(watched.take("me", vec![asked.clone()]), []);
        let other = WatchedPull {
            number: 2,
            ..asked.clone()
        };
        let news = watched.take("me", vec![asked.clone(), other.clone()]);
        assert_eq!(news, [(other, PullNews::ReviewAsked)]);
        // Another account starts on its own.
        assert_eq!(watched.take("ana", vec![asked]), []);
    }
}
