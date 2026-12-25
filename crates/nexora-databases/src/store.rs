//! The connections kept: in the database, but for the passwords, in the
//! vault of the system.

use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::connections::{self as q, ConnectionRow};
use nexora_db::{Db, DbResultExt};
use nexora_secrets::{Secret, Store as Vault};

use crate::model::{Connection, Draft, Kind};

/// Connections at most.
pub const MAX_CONNECTIONS: usize = 200;

/// The connections of the user.
#[derive(Clone)]
pub struct Connections {
    db: Arc<Db>,
    vault: Arc<Vault>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Connections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connections").finish_non_exhaustive()
    }
}

fn reference(id: &str) -> String {
    format!("database:{id}")
}

fn row(id: String, draft: Draft, now: i64) -> ConnectionRow {
    ConnectionRow {
        id,
        name: draft.name,
        kind: draft.kind.id().to_string(),
        host: draft.host,
        port: i64::from(draft.port),
        database: draft.database,
        username: draft.user,
        tls: draft.tls,
        writable: draft.writable,
        created_at: now,
        updated_at: now,
    }
}

fn read(row: ConnectionRow) -> Option<Connection> {
    Some(Connection {
        id: row.id,
        draft: Draft {
            name: row.name,
            kind: Kind::from_id(&row.kind)?,
            host: row.host,
            port: u16::try_from(row.port).ok()?,
            database: row.database,
            user: row.username,
            tls: row.tls,
            writable: row.writable,
        },
    })
}

impl Connections {
    /// The connections of `db`, their passwords in `vault`.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>, clock: Arc<dyn Clock>) -> Self {
        Self { db, vault, clock }
    }

    /// Every connection, by name.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Connection>, AppError> {
        let rows = self.db.read(|c| q::list_connections(c).db())?;
        Ok(rows.into_iter().filter_map(read).collect())
    }

    /// Adds a connection; gives its id.
    ///
    /// # Errors
    ///
    /// Those of [`Draft::checked`], `CONFLICT` (`limit`), database and vault
    /// errors.
    pub fn add(&self, draft: Draft, password: &Secret) -> Result<String, AppError> {
        let draft = draft.checked()?;
        if self.list()?.len() >= MAX_CONNECTIONS {
            return Err(AppError::new(ErrorCode::Conflict).param("limit", MAX_CONNECTIONS.to_string()));
        }
        let id = Id::new().to_string();
        self.keep_password(&id, draft.kind, password)?;
        let row = row(id.clone(), draft, unix_millis(self.clock.now()));
        if let Err(e) = self.db.write(|tx| q::insert_connection(tx, &row).db()) {
            // No password without its connection.
            let _ = self.vault.delete(&reference(&id));
            return Err(e);
        }
        Ok(id)
    }

    /// Writes a connection again; `password`: `None` keeps the one it has.
    ///
    /// # Errors
    ///
    /// Those of [`Draft::checked`], `NOT_FOUND`, database and vault errors.
    /// Another server without a new password is `INVALID_ARGUMENT`
    /// (`password`): the one kept never goes somewhere else.
    pub fn save(&self, id: &str, draft: Draft, password: Option<&Secret>) -> Result<(), AppError> {
        let draft = draft.checked()?;
        let kind = draft.kind;
        if password.is_none() {
            self.password_for(id, &draft)?;
        }
        let row = row(id.to_string(), draft, unix_millis(self.clock.now()));
        if self.db.write(|tx| q::update_connection(tx, &row).db())? == 0 {
            return Err(AppError::new(ErrorCode::NotFound));
        }
        match password {
            Some(password) => self.keep_password(id, kind, password),
            None => Ok(()),
        }
    }

    /// The password kept for a connection, to reach what `draft` says.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (`password`) when it is another
    /// server, database and vault errors.
    pub fn password_for(&self, id: &str, draft: &Draft) -> Result<Secret, AppError> {
        let found = self.list()?.into_iter().find(|c| c.id == id);
        let before = found.ok_or_else(|| AppError::new(ErrorCode::NotFound))?.draft;
        let password = self.password(id)?;
        let same = (&before.host, before.port, before.kind) == (&draft.host, draft.port, draft.kind)
            && (draft.tls || !before.tls);
        if same || draft.kind == Kind::Sqlite || password.is_empty() {
            Ok(password)
        } else {
            Err(AppError::new(ErrorCode::InvalidArgument).param("field", "password"))
        }
    }

    fn keep_password(&self, id: &str, kind: Kind, password: &Secret) -> Result<(), AppError> {
        if password.is_empty() || kind == Kind::Sqlite {
            self.vault.delete(&reference(id))
        } else {
            self.vault.set(&reference(id), password)
        }
    }

    /// The password of a connection; empty: none.
    ///
    /// # Errors
    ///
    /// Vault errors.
    pub fn password(&self, id: &str) -> Result<Secret, AppError> {
        match self.vault.get(&reference(id)) {
            Err(e) if e.code() == ErrorCode::SecretNotFound => Ok(Secret::new("")),
            other => other,
        }
    }

    /// Forgets a connection and its password; the database is left alone.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.vault.delete(&reference(id))?;
        self.db.write(|tx| q::delete_connection(tx, id).db().map(drop))
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use nexora_core::SystemClock;

    use super::*;
    use crate::model::tests::draft;

    fn open() -> (Connections, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        let vault = Arc::new(Vault::memory());
        (Connections::new(db, vault, Arc::new(SystemClock)), dir)
    }

    #[test]
    fn a_password_is_only_in_the_vault() {
        let (all, dir) = open();
        let id = all.add(draft(Kind::Postgres), &Secret::new("hunter2!")).unwrap();
        assert_eq!(all.list().unwrap()[0].draft.name, "Shop");
        assert_eq!(all.password(&id).unwrap().reveal(), "hunter2!");
        for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
            if file.path().is_file() {
                let bytes = std::fs::read(file.path()).unwrap();
                assert!(!bytes.windows(8).any(|w| w == b"hunter2!"), "{:?}", file.path());
            }
        }
        all.delete(&id).unwrap();
        assert_eq!(all.list().unwrap(), []);
        assert!(all.password(&id).unwrap().is_empty());
        assert_eq!(all.vault.list_refs().unwrap(), Vec::<String>::new());
    }

    #[test]
    fn a_password_never_follows_to_another_server() {
        let (all, _dir) = open();
        let id = all.add(draft(Kind::MySql), &Secret::new("secret")).unwrap();
        let mut other = draft(Kind::MySql);
        other.database = "orders".into();
        all.save(&id, other.clone(), None).unwrap();
        assert_eq!(all.password(&id).unwrap().reveal(), "secret");
        other.host = "elsewhere.example".into();
        let e = all.save(&id, other.clone(), None).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument);
        assert_eq!(all.list().unwrap()[0].draft.host, "localhost");
        all.save(&id, other, Some(&Secret::new("new"))).unwrap();
        assert_eq!(all.password(&id).unwrap().reveal(), "new");
        let gone = all.save("x", draft(Kind::MySql), None).unwrap_err();
        assert_eq!(gone.code(), ErrorCode::NotFound);
    }
}
