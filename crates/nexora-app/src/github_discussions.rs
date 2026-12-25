//! The discussions of the repository of a project.

use nexora_core::AppError;
use nexora_github::{DiscussionThread, Discussions};

use super::GitHubService;

/// What is written in a discussion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscussionChange {
    /// A comment: the discussion, the comment answered if any, the text.
    Comment(String, Option<String>, String),
    /// A comment answers the discussion, or does not any more.
    Answer(String, bool),
}

impl GitHubService {
    /// The discussions of a project, in one category when given.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn discussions(&self, project_id: &str, category: Option<&str>) -> Result<Discussions, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.discussions(&item.owner, &item.name, category)
    }

    /// A discussion with its comments.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn discussion(&self, project_id: &str, number: u64) -> Result<DiscussionThread, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.discussion(&item.owner, &item.name, number)
    }

    /// Starts a discussion; returns its number.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn create_discussion(
        &self,
        repository: &str,
        category: &str,
        title: &str,
        body: &str,
    ) -> Result<u64, AppError> {
        self.inner
            .client
            .create_discussion(repository, category, title, body)
    }

    /// Writes in a discussion.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_discussion(&self, change: &DiscussionChange) -> Result<(), AppError> {
        let client = &self.inner.client;
        match change {
            DiscussionChange::Comment(discussion, to, body) => {
                client.comment_discussion(discussion, to.as_deref(), body)
            }
            DiscussionChange::Answer(comment, on) => client.mark_answer(comment, *on),
        }
    }
}
