//! The reactions, and the people and issues completed while writing.

use nexora_core::AppError;
use nexora_github::{Priority, PullState, Reaction};
use nexora_widgets::markdown_editor::Mentions;

use super::GitHubService;
use crate::git::joined;

impl GitHubService {
    /// Adds (`on`) or takes back a reaction to the message `subject`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn react(&self, subject: &str, reaction: Reaction, on: bool) -> Result<(), AppError> {
        self.inner.client.react(subject, reaction, on)
    }

    /// The people and the open issues and pull requests of a repository,
    /// the last changed first. What cannot be read is left out.
    #[must_use]
    pub fn mentions(&self, project_id: &str) -> Mentions {
        let Ok(item) = self.project(project_id) else {
            return Mentions::default();
        };
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let (people, issues, pulls) = std::thread::scope(|s| {
            // Only people with push access may list them.
            let people = s.spawn(|| c.collaborators(owner, name).unwrap_or_default());
            let issues = s.spawn(|| {
                c.issues(Priority::View, owner, name, PullState::Open, false)
                    .unwrap_or_default()
            });
            let pulls = c.pulls(Priority::View, owner, name, PullState::Open, false);
            (joined(people), joined(issues), pulls.unwrap_or_default())
        });
        let mut items: Vec<(i64, u64, String)> = issues
            .iter()
            .map(|i| (i.updated_millis(), i.number, i.title.clone()))
            .chain(
                pulls
                    .iter()
                    .map(|p| (p.updated_millis(), p.number, p.title.clone())),
            )
            .collect();
        items.sort_by_key(|(at, number, _)| std::cmp::Reverse((*at, *number)));
        let mut names: Vec<String> = people.into_iter().map(|c| c.login).collect();
        let authors = issues
            .iter()
            .map(|i| &i.user)
            .chain(pulls.iter().map(|p| &p.user));
        names.extend(authors.map(|a| a.login.clone()));
        names.retain(|n| !n.is_empty());
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        Mentions {
            people: names.into_iter().map(Into::into).collect(),
            items: items.into_iter().map(|(_, n, title)| (n, title.into())).collect(),
        }
    }
}
