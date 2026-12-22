//! The review of a pull request: its threads, the files viewed, replies,
//! resolution, and the review being written, kept on this computer until it
//! is sent.

use nexora_core::AppError;
use nexora_db::DbResultExt;
use nexora_db::queries::app_meta::{SetMetaParams, get_meta, set_meta};
use nexora_github::{DraftComment, ReviewEvent, ReviewState};
use serde::{Deserialize, Serialize};

use super::GitHubService;

/// A review being written: its summary and its comments on lines.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingReview {
    /// The summary.
    #[serde(default)]
    pub body: String,
    /// The comments on lines.
    #[serde(default)]
    pub comments: Vec<DraftComment>,
}

impl PendingReview {
    /// Nothing written.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.body.trim().is_empty() && self.comments.is_empty()
    }
}

fn draft_key(project_id: &str, number: u64) -> String {
    format!("github.review.{project_id}.{number}")
}

impl GitHubService {
    /// The threads and the files viewed of a pull request.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn review_state(&self, project_id: &str, number: u64) -> Result<ReviewState, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.review_state(&item.owner, &item.name, number)
    }

    /// The review being written for a pull request, kept locally.
    #[must_use]
    pub fn pending_review(&self, project_id: &str, number: u64) -> PendingReview {
        let json = self
            .inner
            .db
            .read(|c| get_meta(c, &draft_key(project_id, number)).db())
            .unwrap_or_default();
        serde_json::from_str(&json).unwrap_or_default()
    }

    /// Keeps the review being written (removed when empty).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_review(&self, project_id: &str, number: u64, review: &PendingReview) -> Result<(), AppError> {
        let value = if review.is_empty() {
            String::new()
        } else {
            serde_json::to_string(review).unwrap_or_default()
        };
        self.inner.db.write(|tx| {
            set_meta(
                tx,
                &SetMetaParams {
                    key: draft_key(project_id, number),
                    value,
                },
            )
            .db()
        })
    }

    /// Sends the review being written of the commit `sha`, then forgets
    /// it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_VALIDATION`, `GITHUB_*`;
    /// the review is kept when it is not sent.
    pub fn submit_review(
        &self,
        project_id: &str,
        number: u64,
        sha: &str,
        event: ReviewEvent,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let review = self.pending_review(project_id, number);
        self.inner.client.submit_review(
            &item.owner,
            &item.name,
            number,
            sha,
            event,
            &review.body,
            &review.comments,
        )?;
        self.keep_review(project_id, number, &PendingReview::default())
    }

    /// Answers a thread of a pull request.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn reply_thread(
        &self,
        project_id: &str,
        number: u64,
        comment_id: u64,
        body: &str,
    ) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .reply_review_comment(&item.owner, &item.name, number, comment_id, body)
    }

    /// Resolves a thread, or opens it again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn resolve_thread(&self, thread_id: &str, resolved: bool) -> Result<(), AppError> {
        self.inner.client.set_thread_resolved(thread_id, resolved)
    }

    /// Marks a file of a pull request viewed, or not.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn set_file_viewed(&self, pull_node_id: &str, path: &str, viewed: bool) -> Result<(), AppError> {
        self.inner.client.set_file_viewed(pull_node_id, path, viewed)
    }
}
