//! The wiki of a repository on GitHub: a copy of its own, in the folder of
//! the application, read and sent with Git.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use nexora_core::{AppError, CancelToken, ErrorCode};
use nexora_git::{WikiEdit, WikiOutcome, WikiPage, WikiText, wiki_url};

use super::GitHubService;

/// One operation at a time on the copies.
static USED: Mutex<()> = Mutex::new(());

/// What is known of a wiki.
#[derive(Debug, Default)]
pub struct Wiki {
    /// Its address on GitHub.
    pub url: String,
    /// Its pages; none when Git found no wiki, or none it may read.
    pub pages: Option<Vec<WikiPage>>,
    /// Why the pages are those of the last time.
    pub stale: Option<AppError>,
}

/// Whether Git was told there is no wiki, or was not let in. Through SSH the
/// answer looks like a failure of the network.
fn is_absent(e: &AppError) -> bool {
    let told = |text: &String| text.to_lowercase().contains("repository not found");
    matches!(e.code(), ErrorCode::GitFailed | ErrorCode::GitAuthRequired)
        || e.params().get("output").is_some_and(told)
}

impl GitHubService {
    /// The folder of the copy, and the address Git reads it from.
    fn wiki_of(&self, project_id: &str) -> Result<(PathBuf, String, (String, String)), AppError> {
        let item = self.project(project_id)?;
        let root = self.inner.wikis.clone();
        Ok((root, wiki_url(&item.remote_url), (item.owner, item.name)))
    }

    fn wiki_folder(&self, project_id: &str) -> Result<String, AppError> {
        let (root, _, (owner, name)) = self.wiki_of(project_id)?;
        let dir = root.join(owner).join(name);
        if !dir.is_dir() {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        Ok(dir.to_string_lossy().into_owned())
    }

    /// The pages of the wiki of a project, brought up to date.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `PATH_*`, `GIT_*`.
    pub fn wiki(&self, project_id: &str) -> Result<Wiki, AppError> {
        let (root, from, (owner, name)) = self.wiki_of(project_id)?;
        let url = nexora_core::github_host::current().page(&format!("{owner}/{name}/wiki"));
        let _one = USED.lock().unwrap_or_else(PoisonError::into_inner);
        let git = self.inner.git.git();
        if self.client.is_kept() {
            // The copy of the last time.
            let dir = self.wiki_folder(project_id)?;
            return Ok(Wiki {
                url,
                pages: Some(git.wiki_pages(std::path::Path::new(&dir))),
                stale: None,
            });
        }
        match git.open_wiki(&from, &root, (&owner, &name), &CancelToken::new()) {
            Ok((dir, stale)) => Ok(Wiki {
                url,
                pages: Some(git.wiki_pages(&dir)),
                stale,
            }),
            Err(e) if is_absent(&e) => {
                tracing::debug!(error = %e, "no wiki read");
                Ok(Wiki {
                    url,
                    ..Wiki::default()
                })
            }
            Err(e) => Err(e),
        }
    }

    /// The text of a page, as last read from GitHub.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `PATH_*`.
    pub fn wiki_page(&self, project_id: &str, path: &str) -> Result<WikiText, AppError> {
        let dir = self.wiki_folder(project_id)?;
        let git = self.inner.git.git();
        // The copy may be on its way to date, which takes the time of the
        // network: the page is read without waiting, and once more after it
        // when it is not there.
        if let Ok(text) = git.wiki_text(&dir, path) {
            return Ok(text);
        }
        let _one = USED.lock().unwrap_or_else(PoisonError::into_inner);
        git.wiki_text(&dir, path)
    }

    /// Writes a page on GitHub.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `CONFLICT`, `PATH_*`, `GIT_*`.
    pub fn save_wiki_page(&self, project_id: &str, edit: &WikiEdit) -> Result<WikiOutcome, AppError> {
        let dir = self.wiki_folder(project_id)?;
        let _one = USED.lock().unwrap_or_else(PoisonError::into_inner);
        self.inner
            .git
            .git()
            .save_wiki_page(&dir, edit, &CancelToken::new())
    }

    /// Deletes a page on GitHub, read as `seen`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `PATH_*`, `GIT_*`.
    pub fn delete_wiki_page(
        &self,
        project_id: &str,
        page: (&str, &str),
        message: &str,
    ) -> Result<WikiOutcome, AppError> {
        let dir = self.wiki_folder(project_id)?;
        let _one = USED.lock().unwrap_or_else(PoisonError::into_inner);
        self.inner
            .git
            .git()
            .delete_wiki_page(&dir, page, message, &CancelToken::new())
    }
}
