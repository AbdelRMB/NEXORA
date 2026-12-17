//! Deleting the folder of a project: to the Recycle Bin, behind guards.

use std::path::Path;

use nexora_core::{AppError, ErrorCode, pathguard};
use nexora_db::DbResultExt;
use nexora_db::queries::discovery as q;
use nexora_platform::files;
use nexora_projects::Source;

use crate::service::Service;

/// Why a deletion is refused (`reason` of `PROJECT_DELETE_REFUSED`).
const REFUSE_VOLUME_ROOT: &str = "volumeRoot";
const REFUSE_PROTECTED_FOLDER: &str = "protectedFolder";
const REFUSE_NOT_REPOSITORY: &str = "notRepository";
const REFUSE_LINK: &str = "link";

fn refuse(reason: &str, path: &Path) -> AppError {
    AppError::new(ErrorCode::ProjectDeleteRefused)
        .param("reason", reason)
        .param("path", path.display().to_string())
}

impl Service {
    /// Moves the folder of a known project to the Recycle Bin and removes
    /// the project from the catalogue. A discovered folder must be a Git
    /// repository; no folder may be a drive, the user profile, a parent of
    /// it, or a folder of NEXORA. The caller asks the user to confirm.
    ///
    /// # Errors
    ///
    /// `PROJECT_DELETE_REFUSED` (`reason`, `path`), `PATH_NOT_FOUND`,
    /// `CANCELLED` when the user declined a permanent deletion,
    /// `TRASH_FAILED`, `UNSUPPORTED_PLATFORM`; database errors.
    pub fn delete_from_disk(&self, id: &str) -> Result<(), AppError> {
        let p = self.cfg.db.read(|conn| q::get_project_path(conn, id).db())?;
        let path = pathguard::clean(&p.path)?;
        self.check_deletable(&path, p.source != Source::Manual.as_str())?;
        (self.cfg.trash)(&path)?;
        self.cfg.db.write(|tx| q::delete_project(tx, id).db())
    }

    fn check_deletable(&self, path: &Path, require_repository: bool) -> Result<(), AppError> {
        if path.parent().is_none() {
            return Err(refuse(REFUSE_VOLUME_ROOT, path));
        }
        // The user profile itself and its parents are never deleted;
        // projects inside it can be.
        if !self.cfg.home.is_empty() && pathguard::within(path, Path::new(&self.cfg.home)) {
            return Err(refuse(REFUSE_PROTECTED_FOLDER, path));
        }
        // NEXORA's own folders: neither them, their parents nor their content.
        let protected = self.cfg.app_dirs.iter().filter(|d| !d.is_empty()).any(|d| {
            let dir = Path::new(d);
            pathguard::within(path, dir) || pathguard::within(dir, path)
        });
        if protected {
            return Err(refuse(REFUSE_PROTECTED_FOLDER, path));
        }
        let not_found = || AppError::new(ErrorCode::PathNotFound).param("path", path.display().to_string());
        let meta = std::fs::symlink_metadata(path).map_err(|e| not_found().with_cause(e))?;
        if meta.file_type().is_symlink() {
            return Err(refuse(REFUSE_LINK, path));
        }
        if !meta.is_dir() {
            return Err(not_found());
        }
        if files::attributes(path).is_ok_and(|a| a.reparse_point) {
            return Err(refuse(REFUSE_LINK, path));
        }
        if require_repository && std::fs::symlink_metadata(path.join(".git")).is_err() {
            return Err(refuse(REFUSE_NOT_REPOSITORY, path));
        }
        Ok(())
    }
}
