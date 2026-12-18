//! Copies of the database: daily in rotation, manual, before a migration,
//! and the restore of a backup at the next start.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

use nexora_core::clock::{parse_utc_stamp, unix_millis, utc_stamp};
use nexora_core::{AppError, Clock, ErrorCode};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::migrate::vacuum_into;
use crate::{Db, err};

/// Why a backup was made; part of the file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupKind {
    /// The daily backup.
    Daily,
    /// Asked by the user.
    Manual,
    /// Before an upgrade of the schema (`nexora-v<version>-…`).
    Migration,
    /// The database replaced by a restore.
    BeforeRestore,
    /// Before an automatic update of the application.
    BeforeUpdate,
}

impl BackupKind {
    fn name(self) -> &'static str {
        match self {
            BackupKind::Daily => "daily",
            BackupKind::Manual => "manual",
            BackupKind::Migration => "migration",
            BackupKind::BeforeRestore => "beforeRestore",
            BackupKind::BeforeUpdate => "beforeUpdate",
        }
    }
}

/// One backup of the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    /// File name.
    pub name: String,
    /// Why it was made.
    pub kind: BackupKind,
    /// Unix milliseconds.
    pub created_at: i64,
    /// Bytes.
    pub size: u64,
}

/// The files of the backups folder: the kinds above and the migration
/// backups `nexora-v<version>-<time>.db`.
static BACKUP_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^nexora-(daily|manual|beforeRestore|beforeUpdate|v\d+)-(\d{8}-\d{6})\.db$").ok()
});

/// Whether `name` is the name of a backup file (and nothing else: no
/// folder, no other file).
#[must_use]
pub fn valid_backup_name(name: &str) -> bool {
    parse_backup_name(name).is_some()
}

fn parse_backup_name(name: &str) -> Option<(BackupKind, SystemTime)> {
    let caps = BACKUP_NAME.as_ref()?.captures(name)?;
    let at = parse_utc_stamp(&caps[2])?;
    let kind = match &caps[1] {
        "daily" => BackupKind::Daily,
        "manual" => BackupKind::Manual,
        "beforeRestore" => BackupKind::BeforeRestore,
        "beforeUpdate" => BackupKind::BeforeUpdate,
        _ => BackupKind::Migration,
    };
    Some((kind, at))
}

fn failed(e: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> AppError {
    AppError::new(ErrorCode::DbBackupFailed).with_cause(e)
}

/// A day, in milliseconds.
const DAY_MILLIS: i64 = 86_400_000;

/// Manages the copies of a database in a folder.
#[derive(Debug)]
pub struct Backups {
    db: Arc<Db>,
    dir: PathBuf,
    clock: Arc<dyn Clock>,
}

impl Backups {
    /// The manager of the backups of `db` in `dir`.
    #[must_use]
    pub fn new(db: Arc<Db>, dir: PathBuf, clock: Arc<dyn Clock>) -> Self {
        Self { db, dir, clock }
    }

    /// The folder of the backups.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The backups, newest first.
    ///
    /// # Errors
    ///
    /// `DB_BACKUP_FAILED` if the folder cannot be read.
    pub fn list(&self) -> Result<Vec<BackupFile>, AppError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(failed(e)),
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some((kind, at)) = parse_backup_name(&name) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            out.push(BackupFile {
                name,
                kind,
                created_at: unix_millis(at),
                size: meta.len(),
            });
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.name.cmp(&a.name)));
        Ok(out)
    }

    /// Writes a backup of `kind` and returns it.
    ///
    /// # Errors
    ///
    /// `DB_BACKUP_FAILED`, also when a backup of the same kind exists for
    /// this second.
    pub fn create(&self, kind: BackupKind) -> Result<BackupFile, AppError> {
        let now = self.clock.now();
        let stamp = utc_stamp(now);
        let name = format!("nexora-{}-{stamp}.db", kind.name());
        let dest = self.dir.join(&name);
        if dest.exists() {
            return Err(failed("a backup of this second exists"));
        }
        self.db.with_writer(|conn| vacuum_into(conn, &dest))?;
        let size = std::fs::metadata(&dest).map_err(failed)?.len();
        let created_at = parse_utc_stamp(&stamp).map_or(0, unix_millis);
        Ok(BackupFile {
            name,
            kind,
            created_at,
            size,
        })
    }

    /// Keeps the `keep` newest backups of `kind` and deletes the others.
    ///
    /// # Errors
    ///
    /// `DB_BACKUP_FAILED`.
    pub fn rotate(&self, kind: BackupKind, keep: usize) -> Result<(), AppError> {
        for file in self.list()?.iter().filter(|f| f.kind == kind).skip(keep) {
            match std::fs::remove_file(self.dir.join(&file.name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes the daily backup when the last one is more than a day old (or
    /// missing), then keeps the `keep` newest. Reports whether a backup was
    /// made.
    ///
    /// # Errors
    ///
    /// `DB_BACKUP_FAILED`.
    pub fn daily_if_due(&self, keep: usize) -> Result<bool, AppError> {
        let now = unix_millis(self.clock.now());
        if self
            .list()?
            .iter()
            .any(|f| f.kind == BackupKind::Daily && now - f.created_at < DAY_MILLIS)
        {
            return Ok(false);
        }
        self.create(BackupKind::Daily)?;
        self.rotate(BackupKind::Daily, keep)?;
        Ok(true)
    }

    /// Asks the next start of the application to replace the database (in
    /// `data_dir`) by the backup `name`, which must exist.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (not a backup name), `NOT_FOUND`,
    /// `DB_BACKUP_FAILED`.
    pub fn schedule_restore(&self, data_dir: &Path, name: &str) -> Result<(), AppError> {
        if !valid_backup_name(name) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "name"));
        }
        if !self.dir.join(name).is_file() {
            return Err(AppError::new(ErrorCode::NotFound).param("backup", name));
        }
        let data = serde_json::to_vec(&PendingRestore {
            backup: name.to_string(),
        })
        .map_err(AppError::internal)?;
        std::fs::write(data_dir.join(RESTORE_MARKER), data).map_err(failed)
    }
}

/// The file, next to the database, that asks the next start to restore a
/// backup.
const RESTORE_MARKER: &str = "restore.json";

#[derive(Serialize, Deserialize)]
struct PendingRestore {
    backup: String,
}

/// Replaces the database file `db_file` by the backup asked by
/// [`Backups::schedule_restore`], before the database is opened. The current
/// database (and its WAL files) is kept in `backup_dir` as a
/// `beforeRestore` backup. Returns the restored backup, or `None` when none
/// was asked. The request is dropped whatever happens.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (not a backup name), `NOT_FOUND`, `DB_BACKUP_FAILED`.
pub fn apply_pending_restore(
    db_file: &Path,
    backup_dir: &Path,
    now: SystemTime,
) -> Result<Option<String>, AppError> {
    let marker = db_file.parent().unwrap_or(Path::new(".")).join(RESTORE_MARKER);
    let data = match std::fs::read(&marker) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e)),
    };
    // Asked once, whatever happens.
    let _ = std::fs::remove_file(&marker);
    let name = serde_json::from_slice::<PendingRestore>(&data).map_or_else(|_| String::new(), |r| r.backup);
    if !valid_backup_name(&name) {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "backup"));
    }
    let src = backup_dir.join(&name);
    if !src.is_file() {
        return Err(AppError::new(ErrorCode::NotFound).param("backup", name));
    }
    if db_file.exists() {
        std::fs::create_dir_all(backup_dir).map_err(failed)?;
        let kept = backup_dir.join(format!(
            "nexora-{}-{}.db",
            BackupKind::BeforeRestore.name(),
            utc_stamp(now)
        ));
        std::fs::rename(db_file, &kept).map_err(failed)?;
        for suffix in ["-wal", "-shm"] {
            let mut from = db_file.as_os_str().to_owned();
            from.push(suffix);
            let mut to = kept.as_os_str().to_owned();
            to.push(suffix);
            if Path::new(&from).exists() {
                let _ = std::fs::rename(&from, &to);
            }
        }
    }
    // Never over an existing file.
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(db_file)
        .map_err(failed)?;
    let mut input = std::fs::File::open(&src).map_err(failed)?;
    std::io::copy(&mut input, &mut out).map_err(failed)?;
    out.sync_all().map_err(failed)?;
    Ok(Some(name))
}

/// Runs `PRAGMA integrity_check`.
///
/// # Errors
///
/// `DB_CORRUPTED` with the first problems as cause.
pub fn integrity_check(db: &Db) -> Result<(), AppError> {
    db.read(|conn| {
        let corrupted =
            |e: Box<dyn std::error::Error + Send + Sync>| AppError::new(ErrorCode::DbCorrupted).with_cause(e);
        let mut stmt = conn.prepare("PRAGMA integrity_check(20)").map_err(err)?;
        let lines: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .and_then(Iterator::collect)
            .map_err(|e| corrupted(e.into()))?;
        let problems: Vec<String> = lines.into_iter().filter(|l| l != "ok").collect();
        if problems.is_empty() {
            Ok(())
        } else {
            Err(corrupted(problems.join("; ").into()))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DbResultExt;
    use crate::migrate::migrate;
    use nexora_core::FakeClock;
    use std::time::Duration;

    fn start() -> SystemTime {
        parse_utc_stamp("20260301-080000").unwrap()
    }

    fn open(file: &Path) -> Arc<Db> {
        let db = Db::open(file).unwrap();
        migrate(&db, &file.with_extension("migrations"), start()).unwrap();
        Arc::new(db)
    }

    #[test]
    fn daily_manual_list_and_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FakeClock::new(start()));
        let backups = Backups::new(
            open(&dir.path().join("nexora.db")),
            dir.path().join("backups"),
            clock.clone(),
        );
        // One daily backup per day, the 3 newest kept.
        for _ in 0..5 {
            assert!(backups.daily_if_due(3).unwrap());
            assert!(
                !backups.daily_if_due(3).unwrap(),
                "two daily backups the same day"
            );
            clock.advance(Duration::from_hours(25));
        }
        let manual = backups.create(BackupKind::Manual).unwrap();
        assert_eq!(
            backups.create(BackupKind::Manual).unwrap_err().code(),
            ErrorCode::DbBackupFailed,
            "same second"
        );
        std::fs::write(backups.dir().join("notes.txt"), "x").unwrap();
        let list = backups.list().unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list[0], manual);
        assert!(manual.size > 0);
        assert!(list[1..].iter().all(|f| f.kind == BackupKind::Daily));
        assert!(valid_backup_name(&manual.name) && valid_backup_name("nexora-v3-20260301-080000.db"));
        assert_eq!(
            parse_backup_name("nexora-beforeUpdate-20261218-120000.db").map(|(k, _)| k),
            Some(BackupKind::BeforeUpdate)
        );
        for bad in [
            "../nexora.db",
            "notes.txt",
            "nexora-daily-20261301-000000.db",
            "nexora-other-20260301-080000.db",
        ] {
            assert!(!valid_backup_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_restore_replaces_the_database_at_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let (data, backup_dir) = (dir.path().join("data"), dir.path().join("backups"));
        std::fs::create_dir_all(&data).unwrap();
        let file = data.join("nexora.db");
        let clock = Arc::new(FakeClock::new(start()));
        let db = open(&file);
        let backups = Backups::new(db.clone(), backup_dir.clone(), clock.clone());
        let mark = |db: &Db, value: &str| {
            db.write(|tx| {
                tx.execute(
                    "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('mark', ?1)",
                    [value],
                )
                .db()
            })
            .unwrap();
        };
        mark(&db, "before");
        let backup = backups.create(BackupKind::Manual).unwrap();
        mark(&db, "after");
        let e = backups
            .schedule_restore(&data, "nexora-manual-20000101-000000.db")
            .unwrap_err();
        assert_eq!(e.code(), ErrorCode::NotFound);
        assert_eq!(
            backups.schedule_restore(&data, "../x.db").unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        backups.schedule_restore(&data, &backup.name).unwrap();
        drop((backups, db));

        clock.advance(Duration::from_secs(60));
        let restored = apply_pending_restore(&file, &backup_dir, clock.now()).unwrap();
        assert_eq!(restored.as_deref(), Some(backup.name.as_str()));
        let db = Arc::new(Db::open(&file).unwrap());
        let value: String = db
            .read(|c| {
                c.query_row("SELECT value FROM app_meta WHERE key = 'mark'", [], |r| r.get(0))
                    .db()
            })
            .unwrap();
        assert_eq!(value, "before");
        integrity_check(&db).unwrap();
        // The replaced database is kept, and the request is applied once.
        let list = Backups::new(db, backup_dir.clone(), clock.clone())
            .list()
            .unwrap();
        assert!(
            list.iter().any(|f| f.kind == BackupKind::BeforeRestore),
            "{list:?}"
        );
        assert_eq!(
            apply_pending_restore(&file, &backup_dir, clock.now()).unwrap(),
            None
        );
    }

    #[test]
    fn a_bad_restore_request_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nexora.db");
        std::fs::write(
            dir.path().join(RESTORE_MARKER),
            r#"{"backup":"..\\..\\secret.db"}"#,
        )
        .unwrap();
        let e = apply_pending_restore(&file, &dir.path().join("backups"), start()).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument);
        assert!(!dir.path().join(RESTORE_MARKER).exists());
    }

    #[test]
    fn integrity_check_finds_damage() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nexora.db");
        {
            let db = open(&file);
            db.write(|tx| {
                for i in 0..2000 {
                    tx.execute(
                        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)",
                        (format!("k{i}"), "x".repeat(200)),
                    )
                    .db()?;
                }
                Ok(())
            })
            .unwrap();
            db.with_writer(|c| c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").db())
                .unwrap();
        }
        // Damage pages in the middle of the file.
        let mut bytes = std::fs::read(&file).unwrap();
        let middle = bytes.len() / 2;
        for b in &mut bytes[middle..middle + 8192] {
            *b = 0x5A;
        }
        std::fs::write(&file, bytes).unwrap();
        let result = Db::open(&file).and_then(|db| integrity_check(&db));
        assert_eq!(result.unwrap_err().code(), ErrorCode::DbCorrupted);
    }
}
