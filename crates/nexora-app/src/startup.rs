//! What runs before the window: data folders, a pending restore, the
//! database and its migrations, the settings.

use std::sync::Arc;
use std::time::SystemTime;

use nexora_core::{AppError, Bus, SystemClock};
use nexora_db::Db;
use nexora_platform::paths::AppPaths;
use nexora_settings::{DbStore, Registry, definitions};

/// Identifies the application (single-instance lock). Never changes: the
/// Go version uses the same identifier.
pub const APP_ID: &str = "com.nexora.app";

/// The services shared by the interface.
#[derive(Debug)]
pub struct Services {
    /// Data folders.
    pub paths: AppPaths,
    /// Event bus.
    pub bus: Bus,
    /// Database.
    pub db: Arc<Db>,
    /// Settings.
    pub settings: Arc<Registry>,
}

/// Prepares the services: folders, pending restore, database (migrated,
/// with a backup before any migration), settings.
///
/// # Errors
///
/// Errors of the database (`DB_*`) and of the folders.
pub fn start(paths: AppPaths) -> Result<Services, AppError> {
    paths.ensure()?;
    let now = SystemTime::now();
    let db_file = paths.database_file();
    match nexora_db::backups::apply_pending_restore(&db_file, &paths.backups, now) {
        Ok(Some(name)) => tracing::info!(backup = %name, "backup restored"),
        Ok(None) => {}
        // A bad request is dropped: the current database stays.
        Err(e) => tracing::warn!(error = %e, "restore request ignored"),
    }
    let db = Arc::new(Db::open(&db_file)?);
    let migration = nexora_db::migrate::migrate(&db, &paths.backups, now)?;
    if migration.from != migration.to {
        tracing::info!(from = migration.from, to = migration.to, "database migrated");
    }
    let bus = Bus::default();
    let settings = Registry::new(
        definitions::all(),
        Box::new(DbStore::new(db.clone())),
        Some(bus.clone()),
        Arc::new(SystemClock),
    )?;
    settings.load()?;
    Ok(Services {
        paths,
        bus,
        db,
        settings: Arc::new(settings),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_an_empty_folder_and_again_on_the_same_data() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let getenv = |key: &str| (key == "NEXORA_DATA_DIR").then(|| root.clone());
        let services = start(AppPaths::resolve(getenv).unwrap()).unwrap();
        services
            .settings
            .set(&[(definitions::THEME, serde_json::json!("light"))])
            .unwrap();
        drop(services);
        let again = start(AppPaths::resolve(getenv).unwrap()).unwrap();
        assert_eq!(again.settings.string(definitions::THEME), "light");
    }
}
