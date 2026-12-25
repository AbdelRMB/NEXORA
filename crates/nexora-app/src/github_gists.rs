//! The gists of the account.

use nexora_core::AppError;
use nexora_github::{Gist, GistDraft};

use super::GitHubService;

/// The gists shown, and what the connection allows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GistList {
    /// The gists, the last changed first.
    pub gists: Vec<Gist>,
    /// The connected account.
    pub me: String,
    /// The connection may write gists (scope `gist`), or does not say.
    pub can_write: bool,
}

impl GitHubService {
    /// The gists of the account, or those it starred.
    ///
    /// # Errors
    ///
    /// `GITHUB_*`.
    pub fn gists(&self, starred: bool, force: bool) -> Result<GistList, AppError> {
        let gists = self.inner.client.gists(starred, force)?;
        let account = self.inner.auth.account()?.unwrap_or_default();
        let scopes = account.scopes;
        Ok(GistList {
            gists,
            me: account.login,
            can_write: scopes.is_empty() || scopes.iter().any(|s| s == "gist"),
        })
    }

    /// A gist with its files, and whether it is starred.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn gist(&self, id: &str) -> Result<(Gist, bool), AppError> {
        self.inner.client.gist(id)
    }

    /// Creates a gist, or changes `was`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn save_gist(&self, was: Option<&Gist>, draft: &GistDraft) -> Result<Gist, AppError> {
        self.inner.client.save_gist(was, draft)
    }

    /// Deletes a gist.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_gist(&self, id: &str) -> Result<(), AppError> {
        self.inner.client.delete_gist(id)
    }

    /// Stars a gist, or takes the star back.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn star_gist(&self, id: &str, on: bool) -> Result<(), AppError> {
        self.inner.client.star_gist(id, on)
    }
}
