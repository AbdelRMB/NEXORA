//! The favourite files of the projects.

use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::files as q;
use nexora_db::{Db, DbResultExt};

/// Most favourites of a project.
const MAX_FAVORITES: usize = 200;

/// The favourites, kept in the database.
#[derive(Clone, Debug)]
pub struct Favorites {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

impl Favorites {
    /// The favourites of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    /// The paths of the favourites of a project, by name.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn list(&self, project: &str) -> Result<Vec<String>, AppError> {
        let id = Id::parse(project)?;
        self.db.read(|c| q::list_file_favorites(c, id.as_str()).db())
    }

    /// Adds the file `path` of a project, or removes it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (also with too many favourites), database errors.
    pub fn set(&self, project: &str, path: &str, favorite: bool) -> Result<(), AppError> {
        let id = Id::parse(project)?;
        let now = unix_millis(self.clock.now());
        self.db.write(|tx| {
            if !favorite {
                return q::delete_file_favorite(tx, id.as_str(), path).db().map(|_| ());
            }
            if q::list_file_favorites(tx, id.as_str()).db()?.len() >= MAX_FAVORITES {
                return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "favorites"));
            }
            q::add_file_favorite(tx, id.as_str(), path, now).db().map(|_| ())
        })
    }
}
