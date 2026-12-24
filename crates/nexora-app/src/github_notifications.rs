//! The notifications of the account on GitHub, tied to the projects of
//! this computer.

use std::collections::{BTreeMap, HashMap};

use nexora_core::AppError;
use nexora_db::DbResultExt;
use nexora_db::queries::app_meta::{SetMetaParams, get_meta, set_meta};
use nexora_github::Notification;

use super::GitHubService;

/// Where the threads marked done are remembered.
const DONE_KEY: &str = "github.notifications.done";
/// Threads remembered: far more than the inbox shows.
const MAX_DONE: usize = 1000;

/// A thread, and the project of its repository if there is one here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InboxThread {
    /// The thread.
    pub thread: Notification,
    /// The project it can be opened in.
    pub project: Option<String>,
}

/// Something done to a thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadAction {
    /// Read.
    Read,
    /// Done: it leaves the inbox until it changes.
    Done,
    /// Not followed any more.
    Unsubscribe,
}

/// Takes away the threads done that did not change since: GitHub gives them
/// back among those already read.
fn without_done(list: Vec<Notification>, done: &BTreeMap<String, String>) -> Vec<Notification> {
    list.into_iter()
        .filter(|n| done.get(&n.id).is_none_or(|at| *at != n.updated_at))
        .collect()
}

/// Remembers a thread done, the oldest ones forgotten.
fn remember(done: &mut BTreeMap<String, String>, id: &str, updated_at: &str) {
    done.insert(id.to_string(), updated_at.to_string());
    while done.len() > MAX_DONE {
        let Some(oldest) = done.iter().min_by_key(|(_, at)| *at).map(|(id, _)| id.clone()) else {
            break;
        };
        done.remove(&oldest);
    }
}

impl GitHubService {
    fn done_threads(&self) -> BTreeMap<String, String> {
        let json = self
            .inner
            .db
            .read(|c| get_meta(c, DONE_KEY).db())
            .unwrap_or_default();
        serde_json::from_str(&json).unwrap_or_default()
    }

    /// The inbox, most recent first; `all`: the threads already read too.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`, database errors.
    pub fn inbox(&self, all: bool, force: bool) -> Result<Vec<InboxThread>, AppError> {
        let list = self.inner.client.notifications(all, force)?;
        let list = without_done(list, &self.done_threads());
        let projects = self.projects_by_repository()?;
        Ok(list
            .into_iter()
            .map(|thread| InboxThread {
                project: projects.get(&thread.repository.full_name.to_lowercase()).cloned(),
                thread,
            })
            .collect())
    }

    /// The project of each repository on this computer, by `owner/name` in
    /// lowercase; the clone used last when there are several.
    pub(super) fn projects_by_repository(&self) -> Result<HashMap<String, String>, AppError> {
        let mut projects: HashMap<String, (i64, String)> = HashMap::new();
        for repo in self.items()? {
            for name in [
                format!("{}/{}", repo.owner, repo.name),
                repo.full_name,
                repo.renamed_to,
            ] {
                let known = projects.entry(name.to_lowercase()).or_default();
                if known.1.is_empty() || known.0 < repo.last_commit_at {
                    *known = (repo.last_commit_at, repo.project_id.clone());
                }
            }
        }
        Ok(projects.into_iter().map(|(name, (_, id))| (name, id)).collect())
    }

    /// Marks a thread read or done, or unsubscribes from it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`, database errors.
    pub fn act_on_thread(&self, thread: &Notification, action: ThreadAction) -> Result<(), AppError> {
        let client = &self.inner.client;
        match action {
            ThreadAction::Read => client.read_thread(&thread.id),
            ThreadAction::Unsubscribe => client.unsubscribe_thread(&thread.id),
            ThreadAction::Done => {
                client.finish_thread(&thread.id)?;
                let mut done = self.done_threads();
                remember(&mut done, &thread.id, &thread.updated_at);
                let value = serde_json::to_string(&done).map_err(AppError::internal)?;
                self.inner.db.write(|tx| {
                    set_meta(
                        tx,
                        &SetMetaParams {
                            key: DONE_KEY.into(),
                            value,
                        },
                    )
                    .db()
                })
            }
        }
    }

    /// Marks read every thread changed up to `until` (Unix milliseconds),
    /// of a repository (`owner/name`) or of all of them.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn read_inbox(&self, repository: Option<&str>, until: i64) -> Result<(), AppError> {
        self.inner.client.read_all_threads(repository, until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_done_comes_back_when_it_changes() {
        let thread = |id: &str, at: &str| Notification {
            id: id.into(),
            updated_at: at.into(),
            ..Notification::default()
        };
        let mut done = BTreeMap::new();
        remember(&mut done, "1", "2026-01-01T00:00:00Z");
        remember(&mut done, "2", "2026-01-01T00:00:00Z");
        let left = without_done(
            vec![
                thread("1", "2026-01-01T00:00:00Z"),
                thread("2", "2026-01-02T00:00:00Z"),
                thread("3", "2026-01-01T00:00:00Z"),
            ],
            &done,
        );
        let ids: Vec<&str> = left.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["2", "3"]);
    }

    #[test]
    fn the_oldest_threads_done_are_forgotten() {
        let mut done = BTreeMap::new();
        for i in 0..=MAX_DONE {
            remember(&mut done, &i.to_string(), &format!("{i:05}"));
        }
        assert_eq!(done.len(), MAX_DONE);
        assert!(!done.contains_key("0"));
    }
}
