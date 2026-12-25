//! Another computer of the user, that shares a folder with the application.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use nexora_core::{AppError, Id, SystemClock};
use nexora_db::Db;
pub use nexora_sync::Role;
use nexora_sync::{Arrival, Item, Known, Local, Spaces};
use serde_json::{Value, json};

/// Its notes, by identifier.
#[derive(Debug, Default)]
struct Notes(RefCell<BTreeMap<String, Value>>);

impl Local for Notes {
    fn items(&self, _: &Known) -> Result<Vec<Item>, AppError> {
        let notes = self.0.borrow();
        let item = |(id, data): (&String, &Value)| Item {
            kind: "note",
            id: id.clone(),
            data: data.clone(),
            changed: 0,
            unplaced: Vec::new(),
        };
        Ok(notes.iter().map(item).collect())
    }

    fn kinds(&self) -> &'static [&'static str] {
        &["note"]
    }

    fn put(&self, _: &str, id: &str, data: &Value, _: Arrival) -> Result<Option<Item>, AppError> {
        self.0.borrow_mut().insert(id.to_string(), data.clone());
        Ok(self.items(&Known::default())?.into_iter().find(|i| i.id == id))
    }

    fn remove(&self, _: &str, id: &str) -> Result<(), AppError> {
        self.0.borrow_mut().remove(id);
        Ok(())
    }
}

/// The other computer.
#[derive(Debug)]
pub struct Computer {
    spaces: Spaces,
    space: String,
    notes: Notes,
    _dir: tempfile::TempDir,
}

impl Computer {
    /// The first computer of a space of `folder`.
    pub fn first(role: Role, folder: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("nexora.db")).unwrap();
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        let vault = Arc::new(nexora_secrets::Store::memory());
        let spaces = Spaces::new(Arc::new(db), vault, Arc::new(SystemClock));
        let space = spaces.join(role, "First", folder, None).unwrap().id;
        Self {
            spaces,
            space,
            notes: Notes::default(),
            _dir: dir,
        }
    }

    /// The key to type on the others.
    pub fn key(&self) -> String {
        self.spaces.key(&self.space).unwrap().text().reveal().to_string()
    }

    /// Writes a note.
    pub fn note(&self, title: &str, body: &str) {
        let id = Id::new().to_string();
        self.notes
            .0
            .borrow_mut()
            .insert(id, json!({ "title": title, "body": body }));
    }

    /// Reads and writes the folder.
    pub fn sync(&self) {
        self.spaces.sync(&self.space, "LAPTOP", &self.notes).unwrap();
    }

    /// The titles of its notes.
    pub fn titles(&self) -> Vec<String> {
        let notes = self.notes.0.borrow();
        notes
            .values()
            .filter_map(|n| n["title"].as_str().map(ToString::to_string))
            .collect()
    }
}
