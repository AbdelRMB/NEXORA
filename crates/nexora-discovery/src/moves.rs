//! Projects moved by hand: a missing project and a new one that is the same
//! repository. The user decides; the project keeps its identity, so its
//! tasks, notes and terminals follow it.

use nexora_core::{AppError, ErrorCode};
use nexora_db::DbResultExt;
use nexora_db::queries::{discovery as q, moves};
use tracing::info;

use crate::service::Service;

/// A missing project that seems to be somewhere else now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundMove {
    /// The missing project.
    pub missing: String,
    /// Its title.
    pub name: String,
    /// Where it was.
    pub old_path: String,
    /// The project discovered in the new folder.
    pub found: String,
    /// Where it seems to be.
    pub new_path: String,
}

impl Service {
    /// The missing projects that seem to have moved, one folder for each and
    /// one project for each folder.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn found_moves(&self) -> Result<Vec<FoundMove>, AppError> {
        let rows = self.cfg.db.read(|conn| moves::list_project_moves(conn).db())?;
        let mut found: Vec<FoundMove> = Vec::new();
        for r in rows {
            if found
                .iter()
                .any(|f| f.missing == r.missing_id || f.found == r.found_id)
            {
                continue;
            }
            found.push(FoundMove {
                missing: r.missing_id,
                name: r.name,
                old_path: r.old_path,
                found: r.found_id,
                new_path: r.new_path,
            });
        }
        Ok(found)
    }

    /// The missing project `missing` is the one found as `found`: it takes
    /// its folder and what was attached to it since.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` when the pair is no longer proposed; database errors.
    pub fn accept_move(&self, missing: &str, found: &str) -> Result<(), AppError> {
        let now = self.now();
        self.cfg.db.write(|tx| {
            // Checked again: the folder may be back since it was proposed.
            if !moves::list_project_moves(tx)
                .db()?
                .iter()
                .any(|r| r.missing_id == missing && r.found_id == found)
            {
                return Err(AppError::new(ErrorCode::NotFound).param("project", missing));
            }
            let target = q::get_project_path(tx, found).db()?;
            moves::absorb_project(tx, missing, found).db()?;
            q::delete_project(tx, found).db()?;
            q::update_project_path(
                tx,
                &q::UpdateProjectPathParams {
                    path: target.path,
                    path_key: target.path_key,
                    updated_at: now,
                    id: missing.to_string(),
                },
            )
            .db()?;
            Ok(())
        })?;
        info!("a moved project was found again");
        self.verify_project(missing)
    }

    /// The two projects are different: the pair is not proposed again.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn refuse_move(&self, missing: &str, found: &str) -> Result<(), AppError> {
        self.cfg
            .db
            .write(|tx| moves::refuse_project_move(tx, missing, found).db())
    }
}
