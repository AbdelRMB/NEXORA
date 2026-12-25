//! The requests kept in the database, by project.

use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::requests::{self as q, RequestRow};
use nexora_db::{Db, DbResultExt};

use crate::model::{Draft, Request};

/// Requests of a project at most.
pub const MAX_REQUESTS: usize = 1000;

/// The requests of every project.
#[derive(Clone)]
pub struct Requests {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Requests {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Requests").finish_non_exhaustive()
    }
}

fn row(project: &str, id: String, draft: Draft, now: i64) -> RequestRow {
    RequestRow {
        id,
        project_id: project.to_string(),
        folder: draft.folder,
        name: draft.name,
        method: draft.method,
        url: draft.url,
        headers: draft.headers,
        body: draft.body,
        created_at: now,
        updated_at: now,
    }
}

impl Requests {
    /// The requests of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    /// The requests of a project, by folder then in the order they were made.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self, project: &str) -> Result<Vec<Request>, AppError> {
        let rows = self.db.read(|c| q::list_requests(c, project).db())?;
        Ok(rows
            .into_iter()
            .map(|r| Request {
                id: r.id,
                draft: Draft {
                    folder: r.folder,
                    name: r.name,
                    method: r.method,
                    url: r.url,
                    headers: r.headers,
                    body: r.body,
                },
            })
            .collect())
    }

    /// Adds requests, all of them or none; gives their ids.
    ///
    /// # Errors
    ///
    /// Those of [`Draft::checked`], `CONFLICT` (`limit`) past
    /// [`MAX_REQUESTS`], database errors.
    pub fn add(&self, project: &str, drafts: Vec<Draft>) -> Result<Vec<String>, AppError> {
        let drafts = drafts
            .into_iter()
            .map(Draft::checked)
            .collect::<Result<Vec<_>, _>>()?;
        let now = unix_millis(self.clock.now());
        self.db.write(|tx| {
            let there = q::list_requests(tx, project).db()?.len();
            if there + drafts.len() > MAX_REQUESTS {
                return Err(AppError::new(ErrorCode::Conflict).param("limit", MAX_REQUESTS.to_string()));
            }
            let mut ids = Vec::with_capacity(drafts.len());
            for draft in drafts {
                let id = Id::new().to_string();
                q::insert_request(tx, &row(project, id.clone(), draft, now)).db()?;
                ids.push(id);
            }
            Ok(ids)
        })
    }

    /// Writes a request again.
    ///
    /// # Errors
    ///
    /// Those of [`Draft::checked`], `NOT_FOUND`, database errors.
    pub fn save(&self, id: &str, draft: Draft) -> Result<(), AppError> {
        let row = row(
            "",
            id.to_string(),
            draft.checked()?,
            unix_millis(self.clock.now()),
        );
        match self.db.write(|tx| q::update_request(tx, &row).db())? {
            0 => Err(AppError::new(ErrorCode::NotFound)),
            _ => Ok(()),
        }
    }

    /// Removes a request.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_request(tx, id).db().map(drop))
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use nexora_core::SystemClock;

    use super::*;

    fn open() -> (Requests, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        db.write(|tx| {
            tx.execute(
                "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at)
                 VALUES ('p', 'p', 'C:/p', 'c:/p', 'manual', 1, 1)",
                [],
            )
            .db()
            .map(drop)
        })
        .unwrap();
        (Requests::new(db, Arc::new(SystemClock)), dir)
    }

    fn draft(folder: &str, name: &str) -> Draft {
        Draft {
            folder: folder.into(),
            name: name.into(),
            method: "GET".into(),
            url: "{{HOST}}/".into(),
            ..Draft::default()
        }
    }

    #[test]
    fn requests_are_kept_by_folder_changed_and_removed() {
        let (requests, _dir) = open();
        let ids = requests
            .add("p", vec![draft("Pets", "b"), draft("", "z"), draft("Pets", "a")])
            .unwrap();
        let names = || -> Vec<String> {
            let list = requests.list("p").unwrap();
            list.into_iter().map(|r| r.draft.name).collect()
        };
        assert_eq!(names(), ["z", "b", "a"]);
        requests.save(&ids[0], draft("", "c")).unwrap();
        assert_eq!(names(), ["c", "z", "a"]);
        requests.delete(&ids[1]).unwrap();
        assert_eq!(names(), ["c", "a"]);
        let gone = requests.save(&ids[1], draft("", "c")).unwrap_err();
        assert_eq!(gone.code(), ErrorCode::NotFound);
    }

    #[test]
    fn one_wrong_request_keeps_the_others_out() {
        let (requests, _dir) = open();
        let added = requests.add("p", vec![draft("", "a"), draft("", "")]);
        assert_eq!(added.unwrap_err().code(), ErrorCode::InvalidArgument);
        let many = vec![draft("", "a"); MAX_REQUESTS + 1];
        assert_eq!(requests.add("p", many).unwrap_err().code(), ErrorCode::Conflict);
        assert_eq!(requests.list("p").unwrap(), []);
    }
}
