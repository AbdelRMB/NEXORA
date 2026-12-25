//! The extensions the user added: their files and their data, in the
//! database.

use std::sync::Arc;
use std::time::SystemTime;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, ErrorCode};
use nexora_db::queries::plugin_packages as q;
use nexora_db::{Db, DbResultExt};

use crate::package::Package;

/// Most extensions added.
const MAX_INSTALLED: usize = 50;
/// Most names an extension keeps something under.
const MAX_KEYS: i64 = 1_000;
/// Longest name.
const MAX_KEY: usize = 100;
/// Most data an extension keeps.
pub const MAX_STORED: i64 = 5 * 1024 * 1024;

/// The files and the data of the extensions added.
#[derive(Clone, Debug)]
pub struct Installed {
    db: Arc<Db>,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

impl Installed {
    /// Those of `db`.
    #[must_use]
    pub const fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    /// The extensions added, checked again. One that no longer passes is
    /// logged and left out.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn packages(&self) -> Result<Vec<Package>, AppError> {
        let files = self.db.read(|c| q::list_plugin_packages(c).db())?;
        Ok(files
            .into_iter()
            .filter_map(|(id, file)| match Package::open(&file) {
                Ok(p) if p.manifest.id == id => Some(p),
                Ok(_) => {
                    tracing::error!(extension = id, "file of another extension");
                    None
                }
                Err(e) => {
                    tracing::error!(extension = id, error = %e, "file of an extension refused");
                    None
                }
            })
            .collect())
    }

    /// Keeps the file of `package`, in place of the former version.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`extensions`): too many of them; database errors.
    pub fn save(&self, package: &Package, file: &[u8]) -> Result<(), AppError> {
        let id = &package.manifest.id;
        let now = unix_millis(SystemTime::now());
        self.db.write(|tx| {
            let ids = q::list_plugin_package_ids(tx).db()?;
            if ids.len() >= MAX_INSTALLED && !ids.contains(id) {
                return Err(invalid("extensions"));
            }
            q::set_plugin_package(tx, id, file, now).db()
        })
    }

    /// Forgets an extension: its file, its data, its state, its permissions
    /// and its journal.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn remove(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| {
            q::delete_plugin_package(tx, id).db()?;
            q::clear_plugin_storage(tx, id).db()?;
            q::delete_plugin_configuration(tx, id).db()?;
            q::delete_plugin_events(tx, id).db()
        })
    }

    /// The names an extension keeps something under.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keys(&self, id: &str) -> Result<Vec<String>, AppError> {
        self.db.read(|c| q::list_plugin_keys(c, id).db())
    }

    /// What an extension keeps under `key`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn get(&self, id: &str, key: &str) -> Result<Option<String>, AppError> {
        self.db.read(|c| q::get_plugin_value(c, id, key).db())
    }

    /// Keeps `value` under `key`, or forgets it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`key`, `value`: past the space it has), database
    /// errors.
    pub fn set(&self, id: &str, key: &str, value: Option<&str>) -> Result<(), AppError> {
        if key.is_empty() || key.len() > MAX_KEY {
            return Err(invalid("key"));
        }
        self.db.write(|tx| {
            q::delete_plugin_value(tx, id, key).db()?;
            let Some(value) = value else { return Ok(()) };
            let (count, size) = q::plugin_storage_size(tx, id).db()?;
            let added = i64::try_from(key.len() + value.len()).unwrap_or(i64::MAX);
            if count >= MAX_KEYS || size.saturating_add(added) > MAX_STORED {
                return Err(invalid("value"));
            }
            q::set_plugin_value(tx, id, key, value).db()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::tests::{echo, key, manifest};

    fn installed() -> (tempfile::TempDir, Installed) {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("t.db")).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        (dir, Installed::new(db))
    }

    const ID: &str = "com.example.hello";

    #[test]
    fn a_file_is_kept_until_it_is_removed() {
        let (_dir, store) = installed();
        let file = Package::build(&manifest().to_string(), &echo(), &key(1)).unwrap();
        let package = Package::open(&file).unwrap();
        store.save(&package, &file).unwrap();
        store.save(&package, &file).unwrap();
        store.set(ID, "a", Some("1")).unwrap();
        assert_eq!(store.packages().unwrap().len(), 1);
        store.remove(ID).unwrap();
        assert_eq!(store.packages().unwrap().len(), 0);
        assert_eq!(store.get(ID, "a").unwrap(), None);
    }

    /// A file changed in the database is not run.
    #[test]
    fn a_damaged_file_is_left_out() {
        let (_dir, store) = installed();
        let mut file = Package::build(&manifest().to_string(), &echo(), &key(1)).unwrap();
        let package = Package::open(&file).unwrap();
        file[20] ^= 1;
        store.save(&package, &file).unwrap();
        assert_eq!(store.packages().unwrap().len(), 0);
    }

    #[test]
    fn each_extension_keeps_its_own_data_within_its_space() {
        let (_dir, store) = installed();
        store.set(ID, "a", Some("1")).unwrap();
        store.set(ID, "a", Some("2")).unwrap();
        store.set("com.example.other", "a", Some("3")).unwrap();
        assert_eq!(store.get(ID, "a").unwrap().as_deref(), Some("2"));
        assert_eq!(store.keys(ID).unwrap(), ["a"]);
        store.set(ID, "a", None).unwrap();
        assert_eq!(store.get(ID, "a").unwrap(), None);
        assert_eq!(store.get("com.example.other", "a").unwrap().as_deref(), Some("3"));

        let half = "x".repeat(3 * 1024 * 1024);
        store.set(ID, "a", Some(&half)).unwrap();
        assert!(store.set(ID, "b", Some(&half)).is_err());
        store.set(ID, "a", Some(&half)).unwrap();
        assert!(store.set(ID, "", Some("x")).is_err());
        assert!(store.set(ID, &"k".repeat(101), Some("x")).is_err());
    }
}
