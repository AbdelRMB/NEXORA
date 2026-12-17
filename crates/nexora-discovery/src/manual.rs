//! Projects added by hand, folders hidden by the user, relocation, and the
//! verification of the known projects without a scan.

use std::fs::DirEntry;
use std::path::Path;

use nexora_core::{AppError, ErrorCode, pathguard};
use nexora_db::DbResultExt;
use nexora_db::queries::discovery as q;
use nexora_projects::Source;
use tracing::info;

use crate::detect::{detect_repository, folder_name, last_activity, technologies, workspace_of};
use crate::events::{PROJECTS_VERIFIED, Verified};
use crate::reconcile::Reconciler;
use crate::service::Service;
use crate::types::{Candidate, Kind};

/// A folder hidden by the user: scans do not import it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredPath {
    /// Path key.
    pub key: String,
    /// Folder.
    pub path: String,
    /// Why (`removed_by_user`).
    pub reason: String,
    /// Unix milliseconds.
    pub created_at: i64,
}

fn is_dir(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir())
}

fn path_not_found(path: &Path) -> AppError {
    AppError::new(ErrorCode::PathNotFound).param("path", path.display().to_string())
}

/// What the existing folder `clean` is: technologies, and Git identity when
/// it is a repository.
fn candidate_at(clean: &Path) -> Result<Candidate, AppError> {
    let entries: Vec<DirEntry> = std::fs::read_dir(clean)
        .and_then(Iterator::collect)
        .map_err(|e| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", clean.display().to_string())
                .with_cause(e)
        })?;
    let files: Vec<&DirEntry> = entries
        .iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .collect();
    let names: Vec<String> = files
        .iter()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    let mut c = Candidate {
        path: clean.display().to_string(),
        name: folder_name(clean),
        kind: Kind::Project,
        git: None,
        technologies: technologies(clean, &files),
        last_activity: None,
        volume_id: String::new(),
        parent: String::new(),
        workspace: workspace_of(clean, &names),
    };
    let dot_git = entries
        .iter()
        .find(|e| e.file_name() == ".git")
        .and_then(|e| e.file_type().ok());
    if let Some((info, kind)) = dot_git.and_then(|t| detect_repository(clean, t)) {
        c.kind = kind;
        c.last_activity = last_activity(&info);
        c.git = Some(info);
    }
    Ok(c)
}

impl Service {
    fn reconciler(&self, source: &str) -> Reconciler {
        Reconciler::new(
            self.cfg.db.clone(),
            self.cfg.bus.clone(),
            self.cfg.clock.clone(),
            String::new(),
            source,
        )
    }

    /// Adds a folder chosen by the user to the catalogue, whether it is a
    /// GitHub repository, another repository or any folder. A path the user
    /// had hidden is shown again. Returns the project id.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for a drive root, `PATH_NOT_FOUND`,
    /// `PATH_ACCESS_DENIED`, the errors of `pathguard::clean`; database
    /// errors.
    pub fn add_project(&self, path: &str) -> Result<String, AppError> {
        self.add(path, Source::Manual)
    }

    fn add(&self, path: &str, source: Source) -> Result<String, AppError> {
        let clean = pathguard::clean(path)?;
        if clean.parent().is_none() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
        }
        if !is_dir(&clean) {
            return Err(path_not_found(&clean));
        }
        let c = candidate_at(&clean)?;
        let reconciler = self.reconciler(source.as_str());
        let key = pathguard::key(&clean);
        let now = self.now();
        self.cfg.db.write(|tx| {
            q::delete_ignored_path(tx, &key).db()?;
            reconciler.upsert(tx, &c, &key, now).map(|(id, _)| id)
        })
    }

    /// The folders hidden by the user.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn ignored_paths(&self) -> Result<Vec<IgnoredPath>, AppError> {
        let rows = self.cfg.db.read(|conn| q::list_ignored_paths(conn).db())?;
        Ok(rows
            .into_iter()
            .map(|r| IgnoredPath {
                key: r.path_key,
                path: r.path,
                reason: r.reason,
                created_at: r.created_at,
            })
            .collect())
    }

    /// Shows a hidden folder again: it is imported at once when it still
    /// exists (as a discovered project), and by the next scans. Returns the
    /// project id, or `None` when the folder is gone.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn restore_ignored(&self, key: &str) -> Result<Option<String>, AppError> {
        let row = self.cfg.db.read(|conn| q::get_ignored_path(conn, key).db())?;
        if is_dir(Path::new(&row.path)) {
            return self.add(&row.path, Source::Discovered).map(Some);
        }
        self.cfg.db.write(|tx| q::delete_ignored_path(tx, key).db())?;
        Ok(None)
    }

    /// Points a project whose folder moved to its new folder, which must
    /// exist and not be another project, then detects it again.
    ///
    /// # Errors
    ///
    /// `PATH_NOT_FOUND`, `CONFLICT`, `NOT_FOUND`; database errors.
    pub fn relocate(&self, id: &str, path: &str) -> Result<(), AppError> {
        let clean = pathguard::clean(path)?;
        if !is_dir(&clean) {
            return Err(path_not_found(&clean));
        }
        let key = pathguard::key(&clean);
        let now = self.now();
        self.cfg.db.write(|tx| {
            if let Ok(other) = q::get_project_by_path_key(tx, &key)
                && other.id != id
            {
                return Err(AppError::new(ErrorCode::Conflict).param("path", clean.display().to_string()));
            }
            let rows = q::update_project_path(
                tx,
                &q::UpdateProjectPathParams {
                    path: clean.display().to_string(),
                    path_key: key.clone(),
                    updated_at: now,
                    id: id.to_string(),
                },
            )
            .db()?;
            if rows == 0 {
                return Err(AppError::new(ErrorCode::NotFound).param("project", id));
            }
            Ok(())
        })?;
        self.verify_project(id)
    }

    /// Checks the known projects without scanning the drives: a folder that
    /// disappeared is marked missing (or volume unavailable when its whole
    /// drive is gone), a folder that came back is active again, and the Git
    /// identity and technologies of present projects are read again. Only a
    /// few small files are read per project.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn verify(&self) -> Result<Verified, AppError> {
        let start = self.cfg.clock.now();
        let rows = self.cfg.db.read(|conn| q::list_projects_to_verify(conn).db())?;
        let mut result = Verified::default();
        for p in rows {
            result.checked += 1;
            self.verify_row(&p.id, &p.path, &p.path_key, &p.source, &p.status, &mut result)?;
        }
        let duration = self.cfg.clock.now().duration_since(start).unwrap_or_default();
        result.duration_ms = i64::try_from(duration.as_millis()).unwrap_or(i64::MAX);
        info!(
            checked = result.checked,
            missing = result.missing.len(),
            unavailable = result.unavailable.len(),
            restored = result.restored.len(),
            duration_ms = result.duration_ms,
            "projects verified"
        );
        self.cfg.bus.publish(PROJECTS_VERIFIED, result.clone());
        Ok(result)
    }

    /// Checks one known project, as [`Self::verify`] does for all.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn verify_project(&self, id: &str) -> Result<(), AppError> {
        let p = self.cfg.db.read(|conn| q::get_project_to_verify(conn, id).db())?;
        let mut result = Verified::default();
        self.verify_row(&p.id, &p.path, &p.path_key, &p.source, &p.status, &mut result)?;
        if !(result.missing.is_empty() && result.unavailable.is_empty() && result.restored.is_empty()) {
            self.cfg.bus.publish(PROJECTS_VERIFIED, result);
        }
        Ok(())
    }

    fn verify_row(
        &self,
        id: &str,
        path: &str,
        key: &str,
        source: &str,
        status: &str,
        result: &mut Verified,
    ) -> Result<(), AppError> {
        let folder = Path::new(path);
        match std::fs::metadata(folder) {
            Ok(m) if m.is_dir() => {}
            stat => {
                let new_status = if volume_gone(folder) {
                    "volume_unavailable"
                } else {
                    "missing"
                };
                let unreadable = stat
                    .as_ref()
                    .is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
                // Unchanged, or unreadable: the project is kept as it is.
                if status == new_status || unreadable {
                    return Ok(());
                }
                let now = self.now();
                self.cfg.db.write(|tx| {
                    q::set_project_status(
                        tx,
                        &q::SetProjectStatusParams {
                            status: new_status.into(),
                            updated_at: now,
                            id: id.to_string(),
                        },
                    )
                    .db()
                })?;
                let list = if new_status == "missing" {
                    &mut result.missing
                } else {
                    &mut result.unavailable
                };
                list.push(id.to_string());
                return Ok(());
            }
        }
        // Unreadable for now: kept as it is.
        let Ok(c) = candidate_at(folder) else {
            return Ok(());
        };
        let reconciler = self.reconciler(source);
        let now = self.now();
        self.cfg.db.write(|tx| reconciler.upsert(tx, &c, key, now))?;
        if status != "active" {
            result.restored.push(id.to_string());
        }
        Ok(())
    }
}

/// Whether the drive of `path` is not connected.
fn volume_gone(path: &Path) -> bool {
    let Some(root) = path.ancestors().last() else {
        return false;
    };
    if root == Path::new("/") || root.as_os_str().is_empty() {
        return false;
    }
    std::fs::metadata(root).is_err()
}
