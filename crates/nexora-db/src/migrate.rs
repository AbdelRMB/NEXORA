//! Migrations: numbered SQL files (`NNNNN_name.sql`) and a table that records
//! the ones applied.
//!
//! The files of `migrations/` are never modified once released: a change
//! of schema is a new numbered file.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use nexora_core::clock::utc_stamp;
use nexora_core::{AppError, ErrorCode};
use rusqlite::{Connection, TransactionBehavior, params};

use crate::{Db, err};

/// The table of the migrations applied. Every installed database has it under
/// this name: renaming it would make them unreadable by earlier versions.
pub(crate) const VERSION_TABLE: &str = "goose_db_version";

macro_rules! migration {
    ($file:literal) => {
        ($file, include_str!(concat!("../migrations/", $file)))
    };
}

/// The migrations of this binary, in order.
pub const MIGRATIONS: &[(&str, &str)] = &[
    migration!("00001_init.sql"),
    migration!("00002_core_schema.sql"),
    migration!("00003_discovery.sql"),
    migration!("00004_git_status.sql"),
    migration!("00005_exclusion_scope.sql"),
    migration!("00006_detected_language.sql"),
    migration!("00007_project_modules.sql"),
    migration!("00008_project_notes.sql"),
    migration!("00009_git_last_commit.sql"),
    migration!("00010_github.sql"),
    migration!("00011_terminal.sql"),
    migration!("00012_notifications.sql"),
    migration!("00013_github_ci.sql"),
    migration!("00014_tasks.sql"),
    migration!("00015_task_reminders.sql"),
    migration!("00016_notes.sql"),
    migration!("00017_project_notes.sql"),
    migration!("00018_snippets.sql"),
    migration!("00019_file_favorites.sql"),
    migration!("00020_environments.sql"),
    migration!("00021_workspaces.sql"),
    migration!("00022_search_index.sql"),
    migration!("00023_notification_center.sql"),
    migration!("00024_project_moves.sql"),
    migration!("00025_task_links.sql"),
    migration!("00026_github_accounts.sql"),
    migration!("00027_statistics.sql"),
    migration!("00028_plugins.sql"),
    migration!("00029_requests.sql"),
    migration!("00030_databases.sql"),
    migration!("00031_plugin_packages.sql"),
    migration!("00032_forges.sql"),
    migration!("00033_sync.sql"),
    migration!("00034_extension_notifications.sql"),
];

/// A parsed migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migration {
    /// The number at the start of the file name.
    pub version: i64,
    /// The statements of the `-- +migrate Up` section.
    pub up: String,
    /// `-- +migrate NO TRANSACTION`: run outside a transaction.
    pub no_transaction: bool,
}

/// Reads a migration file: the `Up` section up to `-- +migrate Down`.
///
/// # Errors
///
/// `DB_MIGRATION_FAILED` for a name without version or a file without `Up`.
pub fn parse(file: &str, text: &str) -> Result<Migration, AppError> {
    let failed = || AppError::new(ErrorCode::DbMigrationFailed).param("migration", file);
    let digits: String = file.chars().take_while(char::is_ascii_digit).collect();
    let version = digits.parse::<i64>().map_err(|_| failed())?;
    if version < 1
        || !Path::new(file)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
        || file.as_bytes().get(digits.len()) != Some(&b'_')
    {
        return Err(failed());
    }
    let mut up = String::new();
    let mut section = None;
    let mut no_transaction = false;
    for line in text.lines() {
        let annotation = line.trim().strip_prefix("-- +migrate ").map(str::trim);
        match annotation {
            Some("Up") => section = Some(true),
            Some("Down") => section = Some(false),
            Some("NO TRANSACTION") => no_transaction = true,
            // StatementBegin/End only group statements for a reader: the
            // whole section runs as one batch here.
            Some("StatementBegin" | "StatementEnd") | None => {
                if section == Some(true) {
                    up.push_str(line);
                    up.push('\n');
                }
            }
            Some(_) => return Err(failed()),
        }
    }
    if section.is_none() {
        return Err(failed());
    }
    Ok(Migration {
        version,
        up,
        no_transaction,
    })
}

/// The migrations of this binary, parsed.
///
/// # Errors
///
/// Errors of [`parse`].
pub fn migrations() -> Result<Vec<Migration>, AppError> {
    MIGRATIONS.iter().map(|(file, text)| parse(file, text)).collect()
}

/// What [`migrate`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationResult {
    /// Schema version before.
    pub from: i64,
    /// Schema version after.
    pub to: i64,
    /// Backup taken before migrating, if one was needed.
    pub backup: Option<PathBuf>,
}

fn failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> AppError {
    AppError::new(ErrorCode::DbMigrationFailed).with_cause(e)
}

/// Records a version.
fn record_version() -> String {
    format!("INSERT INTO {VERSION_TABLE} (version_id, is_applied) VALUES (?, ?)")
}

/// Creates the version table, with version 0, in one transaction.
fn ensure_version_table(conn: &mut Connection) -> Result<(), AppError> {
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [VERSION_TABLE],
            |r| r.get(0),
        )
        .map_err(err)?;
    if exists {
        return Ok(());
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    tx.execute_batch(&format!(
        "CREATE TABLE {VERSION_TABLE} (
		id INTEGER PRIMARY KEY AUTOINCREMENT,
		version_id INTEGER NOT NULL,
		is_applied INTEGER NOT NULL,
		tstamp TIMESTAMP DEFAULT (datetime('now'))
	)"
    ))
    .map_err(failed)?;
    tx.execute(&record_version(), params![0, true]).map_err(failed)?;
    tx.commit().map_err(err)
}

/// The schema version: the highest version recorded.
///
/// # Errors
///
/// Database errors.
pub fn current_version(conn: &mut Connection) -> Result<i64, AppError> {
    ensure_version_table(conn)?;
    conn.query_row(&format!("SELECT MAX(version_id) FROM {VERSION_TABLE}"), [], |r| {
        r.get::<_, Option<i64>>(0)
    })
    .map(Option::unwrap_or_default)
    .map_err(err)
}

/// Applies the pending migrations, each in its own transaction with its
/// version row.
///
/// Before changing an existing database it copies it to `backup_dir`
/// (`nexora-v<version>-<time>.db`). It refuses, without changing anything, a
/// database created by a newer version of the application.
///
/// # Errors
///
/// `DB_NEWER_THAN_APP` (parameters `version`, `supported`),
/// `DB_MIGRATION_FAILED`, `DB_BACKUP_FAILED`, and database errors.
pub fn migrate(db: &Db, backup_dir: &Path, now: SystemTime) -> Result<MigrationResult, AppError> {
    let all = migrations()?;
    let latest = all.iter().map(|m| m.version).max().unwrap_or_default();
    db.with_writer(|conn| {
        let current = current_version(conn)?;
        let mut result = MigrationResult {
            from: current,
            to: current,
            backup: None,
        };
        if current > latest {
            return Err(AppError::new(ErrorCode::DbNewerThanApp)
                .param("version", current.to_string())
                .param("supported", latest.to_string()));
        }
        if current == latest {
            return Ok(result);
        }
        if current > 0 {
            let dest = backup_dir.join(format!("nexora-v{current}-{}.db", utc_stamp(now)));
            vacuum_into(conn, &dest)?;
            result.backup = Some(dest);
        }
        for m in all.iter().filter(|m| m.version > current) {
            tracing::info!(version = m.version, "applying migration");
            let record = &record_version();
            if m.no_transaction {
                conn.execute_batch(&m.up).map_err(failed)?;
                conn.execute(record, params![m.version, true]).map_err(failed)?;
            } else {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(err)?;
                tx.execute_batch(&m.up).map_err(failed)?;
                tx.execute(record, params![m.version, true]).map_err(failed)?;
                tx.commit().map_err(failed)?;
            }
            result.to = m.version;
        }
        // A migration may change what the index reads: it is rebuilt whole.
        if result.to >= SEARCH_INDEX_VERSION {
            rebuild_search_index(conn)?;
        }
        Ok(result)
    })
}

/// The version that creates `search_index`.
pub const SEARCH_INDEX_VERSION: i64 = 22;

/// Rebuilds the full text index from the projects, tasks, notes and
/// snippets, in one transaction.
///
/// # Errors
///
/// `DB_MIGRATION_FAILED` when SQLite fails.
pub fn rebuild_search_index(conn: &mut Connection) -> Result<(), AppError> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    tx.execute_batch(include_str!("search_rebuild.sql"))
        .map_err(failed)?;
    tx.commit().map_err(failed)
}

/// Writes a consistent copy of the database to `dest`, which must not exist.
pub(crate) fn vacuum_into(conn: &Connection, dest: &Path) -> Result<(), AppError> {
    let backup_failed =
        |e: Box<dyn std::error::Error + Send + Sync>| AppError::new(ErrorCode::DbBackupFailed).with_cause(e);
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| backup_failed(e.into()))?;
    }
    let dest = dest
        .to_str()
        .ok_or_else(|| AppError::new(ErrorCode::DbBackupFailed))?;
    conn.execute("VACUUM INTO ?1", [dest])
        .map_err(|e| backup_failed(e.into()))?;
    Ok(())
}
