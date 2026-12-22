//! The releases of a project's repository.

use std::path::Path;

use nexora_core::{AppError, ErrorCode};
use nexora_github::{Release, ReleaseAsset, ReleaseDraft};

use super::GitHubService;

/// A file that cannot be read.
fn read_error(e: std::io::Error) -> AppError {
    let code = match e.kind() {
        std::io::ErrorKind::NotFound => ErrorCode::PathNotFound,
        std::io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
        _ => return AppError::internal(e),
    };
    AppError::new(code).with_cause(e)
}

impl GitHubService {
    /// The releases of the repository of a project, newest first.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn releases(&self, project_id: &str, force: bool) -> Result<Vec<Release>, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.releases(&item.owner, &item.name, force)
    }

    /// Makes a release, or changes the release `id`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn save_release(
        &self,
        project_id: &str,
        id: Option<u64>,
        draft: &ReleaseDraft,
    ) -> Result<Release, AppError> {
        let item = self.project(project_id)?;
        let c = &self.inner.client;
        match id {
            Some(id) => c.edit_release(&item.owner, &item.name, id, draft),
            None => c.create_release(&item.owner, &item.name, draft),
        }
    }

    /// Deletes a release; its tag stays.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_release(&self, project_id: &str, id: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.delete_release(&item.owner, &item.name, id)
    }

    /// The notes GitHub would write for `tag`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn release_notes(&self, project_id: &str, tag: &str, target: &str) -> Result<String, AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .generate_notes(&item.owner, &item.name, tag, target)
    }

    /// Attaches the file at `path` to a release.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (too large), `PATH_NOT_FOUND`, `PERMISSION_DENIED`, `NOT_FOUND`, `GITHUB_*`.
    pub fn upload_asset(
        &self,
        project_id: &str,
        release: u64,
        path: &Path,
    ) -> Result<ReleaseAsset, AppError> {
        let item = self.project(project_id)?;
        let size = std::fs::metadata(path).map_err(read_error)?.len();
        if size > nexora_github::MAX_ASSET {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        let bytes = std::fs::read(path).map_err(read_error)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "name"))?;
        self.inner
            .client
            .upload_asset(&item.owner, &item.name, release, name, bytes)
    }

    /// Deletes a file of a release.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_asset(&self, project_id: &str, asset: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.delete_asset(&item.owner, &item.name, asset)
    }
}
