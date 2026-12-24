//! The pull requests that concern the account, on every repository.

use nexora_core::AppError;
use nexora_github::{Concern, FoundPull, Priority};

use super::GitHubService;
use crate::deep::{Found, Place, Target};

/// An open pull request, why it concerns the account, and the project of
/// its repository if there is one here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPull {
    /// The pull request.
    pub pull: FoundPull,
    /// Why, the most pressing reason first.
    pub concerns: Vec<Concern>,
    /// The project it can be opened in.
    pub project: Option<String>,
}

/// One entry for each pull request, with every reason it was found for; the
/// most recently updated first.
fn merged(found: Vec<(Concern, Vec<FoundPull>)>) -> Vec<MyPull> {
    let mut out: Vec<MyPull> = Vec::new();
    for (concern, list) in found {
        for pull in list {
            let same =
                |m: &&mut MyPull| m.pull.number == pull.number && m.pull.repository() == pull.repository();
            match out.iter_mut().find(same) {
                Some(known) => known.concerns.push(concern),
                None => out.push(MyPull {
                    pull,
                    concerns: vec![concern],
                    project: None,
                }),
            }
        }
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.pull.updated_millis()));
    out
}

impl GitHubService {
    /// The open pull requests to review, opened by the account or assigned
    /// to it (`force`: past the cache).
    ///
    /// # Errors
    ///
    /// `GITHUB_*`, database errors.
    pub fn my_pulls(&self, force: bool) -> Result<Vec<MyPull>, AppError> {
        let client = &self.inner.client;
        let answers = std::thread::scope(|scope| {
            Concern::ALL
                .map(|c| scope.spawn(move || client.my_pulls(Priority::Page, c, force).map(|l| (c, l))))
                .map(|t| {
                    t.join()
                        .unwrap_or_else(|_| Err(AppError::internal("search stopped")))
                })
        });
        let found = answers.into_iter().collect::<Result<Vec<_>, _>>()?;
        let projects = self.projects_by_repository()?;
        let mut list = merged(found);
        for item in &mut list {
            item.project = projects.get(&item.pull.repository().to_lowercase()).cloned();
        }
        Ok(list)
    }
}

impl GitHubService {
    /// The issues and pull requests of the lists already read, with their
    /// project on this computer, if any. Nothing is asked to GitHub.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, database errors.
    pub fn cached_subjects(&self) -> Result<Vec<Found>, AppError> {
        let projects = self.projects_by_repository()?;
        Ok(self
            .inner
            .client
            .cached_subjects()?
            .into_iter()
            .map(|s| Found {
                place: Place {
                    id: projects
                        .get(&s.repository.to_lowercase())
                        .cloned()
                        .unwrap_or_default(),
                    title: s.repository,
                },
                detail: format!("#{}", s.number),
                title: s.title,
                at: s.updated,
                target: if s.pull {
                    Target::Pull(s.number, s.url)
                } else {
                    Target::Issue(s.number, s.url)
                },
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_found_twice_is_listed_once() {
        let pull = |number: u64, day: u32| -> FoundPull {
            serde_json::from_value(serde_json::json!({
                "number": number, "updated_at": format!("2026-12-{day:02}T10:00:00Z"),
                "repository_url": "https://api.github.com/repos/octo/app",
            }))
            .unwrap()
        };
        let list = merged(vec![
            (Concern::Review, vec![pull(1, 1)]),
            (Concern::Author, vec![pull(2, 3)]),
            (Concern::Assigned, vec![pull(1, 1), pull(2, 3)]),
        ]);
        assert_eq!(list.iter().map(|m| m.pull.number).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(list[1].concerns, [Concern::Review, Concern::Assigned]);
    }
}
