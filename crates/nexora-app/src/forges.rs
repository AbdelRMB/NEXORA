//! The repositories of GitLab and Bitbucket the projects come from, for the
//! views.

use std::sync::Arc;

use nexora_core::AppError;
use nexora_db::queries::forges as q;
use nexora_db::{Db, DbResultExt};
use nexora_forges::{Forges, Kind, Place};

/// A repository of a forge, and the project it is on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeProject {
    /// The name of the project.
    pub name: String,
    /// Where its repository is.
    pub place: Place,
}

/// The forges. Every method blocks.
#[derive(Clone, Debug)]
pub struct ForgeService {
    db: Arc<Db>,
    /// What is asked of them.
    pub forges: Forges,
}

impl ForgeService {
    /// The forges, for the projects of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, forges: Forges) -> Self {
        Self { db, forges }
    }

    /// The repositories of the projects, by name of project. A server that
    /// is not gitlab.com is known as GitLab once an account is connected to
    /// it.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn projects(&self) -> Result<Vec<ForgeProject>, AppError> {
        let servers = self.forges.accounts()?;
        let rows = self.db.read(|c| q::list_forge_remotes(c).db())?;
        let mut found: Vec<ForgeProject> = Vec::new();
        for row in rows {
            let kind = Kind::from_id(&row.provider)
                .or_else(|| servers.iter().find(|a| a.host == row.host).map(|a| a.kind));
            let place = kind.and_then(|kind| Place::new(kind, &row.host, &row.owner, &row.repo_name).ok());
            let Some(place) = place else { continue };
            let project = ForgeProject {
                name: row.name,
                place,
            };
            if !found.contains(&project) {
                found.push(project);
            }
        }
        Ok(found)
    }
}
