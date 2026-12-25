//! What the workflows of a repository leave behind: the artifacts of a run
//! and the caches.

use nexora_core::AppError;
use serde::Deserialize;
use serde_json::Value;

use crate::client::{Client, Priority};
use crate::pulls::bad;
use crate::repos::repo_path;
use crate::time_millis;

/// Largest artifact downloaded.
pub const MAX_ARTIFACT: u64 = 500 << 20;

/// A file, or a folder, a run left.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Artifact {
    /// Its number.
    pub id: u64,
    /// Its name.
    #[serde(default)]
    pub name: String,
    /// Its size, compressed.
    #[serde(default, rename = "size_in_bytes")]
    pub size: u64,
    /// Deleted by GitHub: its time is over.
    #[serde(default)]
    pub expired: bool,
    #[serde(default)]
    expires_at: Option<String>,
}

impl Artifact {
    /// When GitHub deletes it, Unix milliseconds.
    #[must_use]
    pub fn expires_millis(&self) -> Option<i64> {
        self.expires_at.as_deref().map(time_millis).filter(|at| *at > 0)
    }
}

/// A cache of the workflows.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Cache {
    /// Its number.
    pub id: u64,
    /// The key workflows find it by.
    #[serde(default)]
    pub key: String,
    /// The branch it belongs to, `refs/…`.
    #[serde(default, rename = "ref")]
    pub reference: String,
    /// Its size.
    #[serde(default, rename = "size_in_bytes")]
    pub size: u64,
    #[serde(default)]
    last_accessed_at: String,
}

impl Cache {
    /// The branch or the pull request it belongs to, in short.
    #[must_use]
    pub fn branch(&self) -> &str {
        let short = self.reference.strip_prefix("refs/").unwrap_or(&self.reference);
        short.strip_prefix("heads/").unwrap_or(short)
    }

    /// Last used at, Unix milliseconds.
    #[must_use]
    pub fn used_millis(&self) -> i64 {
        time_millis(&self.last_accessed_at)
    }
}

impl Client {
    /// The artifacts of a run (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn artifacts(
        &self,
        owner: &str,
        name: &str,
        run: u64,
        force: bool,
    ) -> Result<Vec<Artifact>, AppError> {
        #[derive(Default, Deserialize)]
        struct Page {
            #[serde(default)]
            artifacts: Vec<Artifact>,
        }
        if run == 0 {
            return Err(bad("run"));
        }
        let path = format!(
            "{}/actions/runs/{run}/artifacts?per_page=100",
            repo_path(owner, name)?
        );
        let ttl = std::time::Duration::from_secs(60);
        let (page, _): (Page, _) = self.get(Priority::View, &path, ttl, force)?;
        Ok(page.artifacts)
    }

    /// An artifact, as a ZIP archive: one too large is an error rather than
    /// a broken file.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`: `size`), `GITHUB_NOT_FOUND`
    /// (expired), `GITHUB_*`.
    pub fn artifact(&self, owner: &str, name: &str, id: u64) -> Result<Vec<u8>, AppError> {
        let path = format!("{}/actions/artifacts/{id}/zip", repo_path(owner, name)?);
        let (bytes, cut) = self.download(Priority::User, &path, MAX_ARTIFACT)?;
        if cut { Err(bad("size")) } else { Ok(bytes) }
    }

    /// Deletes an artifact.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_artifact(&self, owner: &str, name: &str, id: u64) -> Result<(), AppError> {
        let path = format!("{}/actions/artifacts/{id}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }

    /// The caches of the workflows, the largest first (100 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn caches(&self, owner: &str, name: &str) -> Result<Vec<Cache>, AppError> {
        #[derive(Default, Deserialize)]
        struct Page {
            #[serde(default)]
            actions_caches: Vec<Cache>,
        }
        let path = format!(
            "{}/actions/caches?per_page=100&sort=size_in_bytes&direction=desc",
            repo_path(owner, name)?
        );
        let (page, _): (Page, _) = self.get(Priority::User, &path, std::time::Duration::ZERO, true)?;
        Ok(page.actions_caches)
    }

    /// Deletes a cache: the next run makes it again.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_cache(&self, owner: &str, name: &str, id: u64) -> Result<(), AppError> {
        let path = format!("{}/actions/caches/{id}", repo_path(owner, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_branch_of_a_cache_is_short() {
        let of = |r: &str| Cache {
            reference: r.into(),
            ..Cache::default()
        };
        assert_eq!(of("refs/heads/feat/a").branch(), "feat/a");
        assert_eq!(of("refs/pull/3/merge").branch(), "pull/3/merge");
    }
}
