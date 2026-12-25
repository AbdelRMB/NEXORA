//! The databases of the user, for the views.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::{AppError, ErrorCode, SystemClock};
use nexora_databases::{Answer, Connection, Connections, Draft, Table};
use nexora_db::Db;
use nexora_secrets::{Secret, Store as Vault};

/// The databases. Every method but [`DatabaseService::written`] blocks.
#[derive(Clone, Debug)]
pub struct DatabaseService {
    store: Connections,
    /// The query written for each one, until NEXORA is closed: it may hold
    /// a password, and is not kept further.
    written: Arc<Mutex<HashMap<String, String>>>,
}

impl DatabaseService {
    /// The databases kept in `db`, their passwords in `vault`.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>) -> Self {
        Self {
            store: Connections::new(db, vault, Arc::new(SystemClock)),
            written: Arc::default(),
        }
    }

    /// The connections, by name.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Connection>, AppError> {
        self.store.list()
    }

    /// Adds a connection (`id`: `None`) or writes one again; gives its id.
    /// Without `password`, it keeps the one it has.
    ///
    /// # Errors
    ///
    /// Those of [`Connections::add`] and [`Connections::save`].
    pub fn save(
        &self,
        id: Option<&str>,
        draft: Draft,
        password: Option<&Secret>,
    ) -> Result<String, AppError> {
        match id {
            Some(id) => self.store.save(id, draft, password).map(|()| id.to_string()),
            None => self.store.add(draft, password.unwrap_or(&Secret::new(""))),
        }
    }

    /// Whether the database of `draft` answers.
    ///
    /// # Errors
    ///
    /// Those of [`DatabaseService::save`] and [`nexora_databases::tables`].
    pub fn test(&self, id: Option<&str>, draft: Draft, password: Option<Secret>) -> Result<(), AppError> {
        let draft = draft.checked()?;
        let password = match (password, id) {
            (Some(password), _) => password,
            (None, Some(id)) => self.store.password_for(id, &draft)?,
            (None, None) => Secret::new(""),
        };
        nexora_databases::tables(&draft, &password).map(drop)
    }

    /// Forgets a connection; the database is left alone.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.store.delete(id)?;
        self.write(id, String::new());
        Ok(())
    }

    fn get(&self, id: &str) -> Result<(Draft, Secret), AppError> {
        let found = self.store.list()?.into_iter().find(|c| c.id == id);
        let draft = found.ok_or_else(|| AppError::new(ErrorCode::NotFound))?.draft;
        Ok((draft, self.store.password(id)?))
    }

    /// The tables of a database.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, vault errors, those of [`nexora_databases::tables`].
    pub fn tables(&self, id: &str) -> Result<Vec<Table>, AppError> {
        let (draft, password) = self.get(id)?;
        nexora_databases::tables(&draft, &password)
    }

    /// Runs a query the user wrote.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, vault errors, those of [`nexora_databases::run`].
    pub fn run(&self, id: &str, sql: &str) -> Result<Answer, AppError> {
        let (draft, password) = self.get(id)?;
        nexora_databases::run(&draft, &password, sql)
    }

    /// The query last written for a database.
    #[must_use]
    pub fn written(&self, id: &str) -> String {
        let written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        written.get(id).cloned().unwrap_or_default()
    }

    /// Remembers the query written for a database.
    pub fn write(&self, id: &str, sql: String) {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        if sql.is_empty() {
            written.remove(id);
        } else {
            written.insert(id.to_string(), sql);
        }
    }
}
