//! Moving the folder of a project into another folder, with the projects it
//! holds. On the same drive the folder is renamed; to another drive it is
//! copied, and the original goes to the Recycle Bin once the copy is
//! complete and recorded.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nexora_core::{AppError, ErrorCode, pathguard};
use nexora_db::DbResultExt;
use nexora_db::queries::discovery as q;
use nexora_platform::files::path_error;
use nexora_platform::tree;
use tracing::{info, warn};

use crate::service::Service;

/// Reasons of `PROJECT_MOVE_REFUSED` besides those of a deletion.
const REFUSE_LINKED: &str = "linked";
const REFUSE_TARGET_INSIDE: &str = "targetInside";

/// A folder just used (antivirus, indexer) refuses a rename for a moment.
const RENAME_TRIES: u32 = 5;
const RENAME_WAIT: Duration = Duration::from_millis(200);

/// The Windows codes of a file used by another program.
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;

/// A project moved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    /// Its folder now.
    pub path: PathBuf,
    /// The original is still there: the copy is complete, but the original
    /// could not go to the Recycle Bin.
    pub original_left: bool,
}

fn refuse(reason: &str, path: &Path) -> AppError {
    AppError::new(ErrorCode::ProjectMoveRefused)
        .param("reason", reason)
        .param("path", path.display().to_string())
}

/// Renames `from`; `false` when `to` is on another drive.
fn rename(from: &Path, to: &Path) -> Result<bool, AppError> {
    let mut tries = 0;
    loop {
        let error = match std::fs::rename(from, to) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => return Ok(false),
            Err(e) => e,
        };
        let used = error.kind() == io::ErrorKind::PermissionDenied
            || matches!(
                error.raw_os_error(),
                Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
            );
        if !used {
            return Err(path_error(error, from));
        }
        tries += 1;
        if tries == RENAME_TRIES {
            return Err(AppError::new(ErrorCode::ProjectInUse)
                .param("path", from.display().to_string())
                .with_cause(error));
        }
        std::thread::sleep(RENAME_WAIT);
    }
}

/// Points the worktrees of the repository moved from `old` to `new` at it
/// again: Git keeps absolute paths in both directions.
fn repair_worktrees(old: &Path, new: &Path) {
    let Ok(entries) = std::fs::read_dir(new.join(".git").join("worktrees")) else {
        return;
    };
    let slashes = |p: &Path| p.to_string_lossy().replace('\\', "/");
    for admin in entries.flatten().map(|e| e.path()) {
        let link = admin.join("gitdir");
        let Ok(text) = std::fs::read_to_string(&link) else {
            continue;
        };
        let Ok(worktree) = pathguard::clean(text.trim()) else {
            // Relative links (`worktree.useRelativePaths`) are left alone.
            continue;
        };
        let worktree = tree::rebase(&worktree, old, new);
        // A worktree deleted without `git worktree remove` has no file left.
        if !worktree.is_file() {
            continue;
        }
        let result = std::fs::write(&link, format!("{}\n", slashes(&worktree)))
            .and_then(|()| std::fs::write(&worktree, format!("gitdir: {}\n", slashes(&admin))));
        if let Err(e) = result {
            warn!(error = %e, "worktree not linked again after a move");
        }
    }
}

impl Service {
    /// The folder of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, the errors of `pathguard::clean`; database errors.
    pub fn project_folder(&self, id: &str) -> Result<PathBuf, AppError> {
        let p = self.cfg.db.read(|conn| q::get_project_path(conn, id).db())?;
        pathguard::clean(&p.path)
    }

    /// Moves the folder of a project into `parent`, created if needed, and
    /// records the new folder of the project and of those inside it. A
    /// project already in `parent` stays where it is. `gate` stops a copy
    /// (cancellation), `report` gets the bytes copied and their total
    /// (nothing on the same drive: the folder is only renamed).
    ///
    /// # Errors
    ///
    /// `PROJECT_MOVE_REFUSED` (`reason`, `path`), `PROJECT_IN_USE`,
    /// `CONFLICT` (a folder or a project has that place), `PATH_*`,
    /// `CANCELLED`; database errors. The project is then where it was.
    pub fn move_project(
        &self,
        id: &str,
        parent: &Path,
        gate: &dyn Fn() -> Result<(), AppError>,
        report: &dyn Fn(u64, u64),
    ) -> Result<Moved, AppError> {
        let old = self.project_folder(id)?;
        let parent = pathguard::clean(&parent.to_string_lossy())?;
        if pathguard::within(&parent, &old) {
            return Ok(Moved {
                path: old,
                original_left: false,
            });
        }
        if let Some(reason) = self.protection(&old)? {
            return Err(refuse(reason, &old));
        }
        if pathguard::within(&old, &parent) {
            return Err(refuse(REFUSE_TARGET_INSIDE, &old));
        }
        // A worktree or a submodule belongs to another repository.
        if old.join(".git").is_file() {
            return Err(refuse(REFUSE_LINKED, &old));
        }
        let name = old
            .file_name()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "path"))?;
        let new = parent.join(name);
        let taken = self
            .cfg
            .db
            .read(|conn| Ok(q::get_project_by_path_key(conn, &pathguard::key(&new)).is_ok()))?;
        if taken || new.symlink_metadata().is_ok() {
            return Err(AppError::new(ErrorCode::Conflict).param("path", new.display().to_string()));
        }
        std::fs::create_dir_all(&parent).map_err(|e| path_error(e, &parent))?;
        gate()?;

        let renamed = rename(&old, &new)?;
        if !renamed {
            self.copy_to(&old, &new, gate, report)?;
        }
        if let Err(e) = self.record_move(&old, &new) {
            let undone = if renamed {
                std::fs::rename(&new, &old)
            } else {
                std::fs::remove_dir_all(&new)
            };
            if let Err(undo) = undone {
                warn!(error = %undo, "a move could not be undone");
            }
            return Err(e);
        }
        repair_worktrees(&old, &new);
        let original_left = !renamed
            && (self.cfg.trash)(&old)
                .inspect_err(|e| warn!(error = %e, "the original of a move stays"))
                .is_err();
        info!(renamed, original_left, "project moved");
        Ok(Moved {
            path: new,
            original_left,
        })
    }

    /// Copies `old` beside its new place, then gives it its name: a folder
    /// half copied never looks like the project.
    fn copy_to(
        &self,
        old: &Path,
        new: &Path,
        gate: &dyn Fn() -> Result<(), AppError>,
        report: &dyn Fn(u64, u64),
    ) -> Result<(), AppError> {
        let total = tree::size(old, gate)?;
        report(0, total);
        let stamp = self.now();
        let name = new.file_name().unwrap_or_default().to_string_lossy();
        let temp = new.with_file_name(format!(".{name}.{stamp}.nexora-move"));
        let copied = tree::copy(old, &temp, new, gate, &|done| report(done, total))
            .and_then(|()| std::fs::rename(&temp, new).map_err(|e| path_error(e, new)));
        if copied.is_err()
            && temp.exists()
            && let Err(e) = std::fs::remove_dir_all(&temp)
        {
            warn!(error = %e, "a stopped copy could not be removed");
        }
        copied
    }

    /// Records the new folder of every project in `old`.
    fn record_move(&self, old: &Path, new: &Path) -> Result<(), AppError> {
        let now = self.now();
        let known: Vec<String> = self.cfg.db.write(|tx| {
            let mut moved = Vec::new();
            for p in q::list_project_paths(tx).db()? {
                let path = PathBuf::from(&p.path);
                if !pathguard::within(old, &path) {
                    continue;
                }
                let path = tree::rebase(&path, old, new);
                let key = pathguard::key(&path);
                q::delete_ignored_path(tx, &key).db()?;
                q::update_project_path(
                    tx,
                    &q::UpdateProjectPathParams {
                        path: path.display().to_string(),
                        path_key: key,
                        updated_at: now,
                        id: p.id.clone(),
                    },
                )
                .db()?;
                moved.push(p.id);
            }
            Ok(moved)
        })?;
        for id in known {
            // The Git folders recorded for the project are read again.
            if let Err(e) = self.verify_project(&id) {
                warn!(error = %e, "project not verified after a move");
            }
        }
        Ok(())
    }
}
