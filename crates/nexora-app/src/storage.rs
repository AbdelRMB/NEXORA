//! What NEXORA keeps on the computer: sizes, clean-up of what expired,
//! compacting, the secrets of the application, the reset, and the
//! diagnostic file. Projects on the disk are never touched.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nexora_core::{AppError, Bus, ErrorCode, EventName};
use nexora_db::{Db, DbResultExt, queries as q};
use nexora_platform::paths::AppPaths;
use nexora_secrets::Store;
use nexora_settings::Registry;

/// The disk of the data is nearly full; payload `()`.
pub const DISK_LOW: EventName = EventName::new("storage.diskLow");

/// Less space left than this on the disk of the data is announced, in bytes.
const LOW_SPACE: u64 = 1024 * 1024 * 1024;
/// It is announced again only once this much was free in between.
const ENOUGH_SPACE: u64 = 2 * LOW_SPACE;

/// Largest cache of the answers of GitHub; the oldest go first.
const GITHUB_CACHE_MAX: i64 = 64 * 1024 * 1024;
/// How long the scans of the computer are remembered, in milliseconds.
const RUNS_KEPT: i64 = 90 * 86_400_000;
/// The file that asks the next start to reset the application.
const RESET_MARKER: &str = "reset.request";
/// What the marker of a reset holds when the backups go too.
const WITH_BACKUPS: &str = "backups";
/// The most of the last log file kept in the diagnostic, in bytes.
const LOG_KEPT: usize = 512 * 1024;

/// Bytes used on the disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// The database, with its journal.
    pub database: u64,
    /// The answers of GitHub kept in the database.
    pub github_cache: u64,
    /// The backups.
    pub backups: u64,
    /// The logs.
    pub logs: u64,
}

/// The storage of the application.
#[derive(Clone, Debug)]
pub struct Storage {
    db: Arc<Db>,
    paths: AppPaths,
    settings: Arc<Registry>,
    vault: Arc<Store>,
    projects: Arc<nexora_projects::Repository>,
    /// The lack of space was announced.
    low: Arc<AtomicBool>,
}

impl Storage {
    /// The storage in `paths`.
    #[must_use]
    pub fn new(
        db: Arc<Db>,
        paths: AppPaths,
        settings: Arc<Registry>,
        vault: Arc<Store>,
        projects: Arc<nexora_projects::Repository>,
    ) -> Self {
        Self {
            db,
            paths,
            settings,
            vault,
            projects,
            low: Arc::default(),
        }
    }

    /// The bytes used.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn usage(&self) -> Result<Usage, AppError> {
        let file = self.paths.database_file();
        let github = self.db.read(|c| q::github::github_cache_size(c).db())?;
        Ok(Usage {
            database: ["", "-wal", "-shm"]
                .iter()
                .map(|suffix| size_of_file(&with_suffix(&file, suffix)))
                .sum(),
            github_cache: u64::try_from(github).unwrap_or(0),
            backups: size_of_folder(&self.paths.backups),
            logs: size_of_folder(&self.paths.logs),
        })
    }

    /// Gives the free pages of the database back to the disk; the bytes
    /// freed.
    ///
    /// # Errors
    ///
    /// Database errors (`DB_*`), for instance when the disk is full.
    pub fn compact(&self) -> Result<u64, AppError> {
        let before = self.usage()?.database;
        self.db.with_writer(|conn| {
            conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
                .db()
        })?;
        Ok(before.saturating_sub(self.usage()?.database))
    }

    /// Removes what expired (activity, old scans, oldest answers of GitHub
    /// above the limit) and lets SQLite update its statistics.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn maintain(&self, now: i64) -> Result<(), AppError> {
        let activity = self.projects.purge_activity()?;
        let (runs, cache) = self.db.write(|tx| {
            Ok((
                q::discovery::purge_runs(tx, now - RUNS_KEPT).db()?,
                q::github::trim_github_cache(tx, GITHUB_CACHE_MAX).db()?,
            ))
        })?;
        self.db
            .with_writer(|conn| conn.execute_batch("PRAGMA optimize;").db())?;
        tracing::debug!(activity, runs, cache, "database maintained");
        Ok(())
    }

    /// Publishes [`DISK_LOW`] when little space is left on the disk of the
    /// data, once until there is enough again.
    pub fn check_space(&self, bus: &Bus) {
        if let Some(free) = nexora_platform::system::free_space(&self.paths.data)
            && self.is_low(free)
        {
            tracing::warn!(free, "little space left on the disk of the data");
            bus.publish(DISK_LOW, ());
        }
    }

    /// Whether to announce that `free` bytes are left.
    fn is_low(&self, free: u64) -> bool {
        if free >= ENOUGH_SPACE {
            self.low.store(false, Ordering::Relaxed);
        }
        free < LOW_SPACE && !self.low.swap(true, Ordering::Relaxed)
    }

    /// Forgets every answer of GitHub; they are asked again when needed.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn clear_github_cache(&self) -> Result<(), AppError> {
        self.db.write(|tx| q::github::clear_github_cache(tx).db())
    }

    /// Deletes every secret of the application from the vault of the
    /// system; how many.
    ///
    /// # Errors
    ///
    /// `SECRET_STORE_UNAVAILABLE`: those already deleted stay deleted.
    pub fn forget_secrets(&self) -> Result<usize, AppError> {
        let refs = self.vault.list_refs()?;
        for reference in &refs {
            self.vault.delete(reference)?;
        }
        tracing::info!(count = refs.len(), "secrets deleted");
        Ok(refs.len())
    }

    /// Deletes the secrets, and asks the next start to delete the database,
    /// the settings and the saved views ([`apply_pending_reset`]).
    ///
    /// # Errors
    ///
    /// `SECRET_STORE_UNAVAILABLE`, `INTERNAL`: nothing else is deleted.
    pub fn request_reset(&self, backups: bool) -> Result<(), AppError> {
        self.forget_secrets()?;
        let marker = self.paths.data.join(RESET_MARKER);
        std::fs::write(marker, if backups { WITH_BACKUPS } else { "" }).map_err(AppError::internal)
    }

    /// Writes a text file to join to the report of a problem: versions,
    /// changed settings, last scans, sizes and last lines of the log.
    /// Secrets are masked and the folder of the user is written `~`.
    ///
    /// # Errors
    ///
    /// Database errors, `INTERNAL` if the file cannot be written.
    pub fn write_diagnostic(&self, file: &Path) -> Result<(), AppError> {
        let text = self.diagnostic()?;
        std::fs::write(file, text).map_err(AppError::internal)
    }

    fn diagnostic(&self) -> Result<String, AppError> {
        let usage = self.usage()?;
        let settings: BTreeMap<&str, serde_json::Value> = self
            .settings
            .schema()
            .filter(|d| self.settings.is_modified(d.key))
            .filter_map(|d| Some((d.key, self.settings.value(d.key)?.to_json())))
            .collect();
        let runs = self.db.read(|c| q::discovery::list_runs(c, 5).db())?;
        let schema = self.db.with_writer(nexora_db::migrate::current_version)?;
        let mut out = String::new();
        let _ = writeln!(out, "NEXORA {}", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(out, "system: {} {}", std::env::consts::OS, std::env::consts::ARCH);
        let _ = writeln!(out, "schema: {schema}");
        let _ = writeln!(
            out,
            "sizes: database {}, GitHub cache {}, backups {}, logs {}",
            usage.database, usage.github_cache, usage.backups, usage.logs
        );
        let _ = writeln!(out, "\n== Changed settings ==");
        for (key, value) in settings {
            let _ = writeln!(out, "{key} = {value}");
        }
        let _ = writeln!(out, "\n== Last scans ==");
        for r in runs {
            let _ = writeln!(
                out,
                "{} {}: {} ms, {} folders, {} skipped, {} denied, {} projects{}",
                r.mode,
                r.status,
                r.finished_at.map_or(0, |end| end - r.started_at),
                r.dirs_visited,
                r.dirs_pruned,
                r.access_denied,
                r.projects_found,
                r.error_code.map_or_default(|c| format!(", {c}"))
            );
        }
        let _ = writeln!(out, "\n== Log ==");
        out.push_str(&last_log(&self.paths.logs));
        Ok(without_home(
            &nexora_secrets::redact(&out),
            &crate::discovery::home_dir(),
        ))
    }
}

/// Deletes the database, the settings and the saved views when the
/// previous run asked for it, before anything is opened. The changes
/// discarded in Git stay, and the backups unless they were asked too.
/// Whether something was reset.
///
/// # Errors
///
/// `INTERNAL` when a file cannot be deleted: the start stops there, and the
/// next one tries again.
pub fn apply_pending_reset(paths: &AppPaths) -> Result<bool, AppError> {
    let marker = paths.data.join(RESET_MARKER);
    let asked = match std::fs::read_to_string(&marker) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(AppError::internal(e)),
    };
    // Only the files NEXORA writes, one by one: never a whole folder that
    // NEXORA_DATA_DIR could point to.
    let database = paths.database_file();
    let mut files: Vec<PathBuf> = ["", "-wal", "-shm"]
        .iter()
        .map(|suffix| with_suffix(&database, suffix))
        .collect();
    files.extend(children(&paths.data).filter(|p| p.extension().is_some_and(|e| e == "json")));
    if asked == WITH_BACKUPS {
        files.extend(children(&paths.backups).filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(nexora_db::backups::valid_backup_name)
        }));
    }
    for file in files {
        gone(std::fs::remove_file(file))?;
    }
    gone(std::fs::remove_dir_all(
        paths.data.join(crate::views::files::session::DIR),
    ))?;
    gone(std::fs::remove_file(marker))?;
    Ok(true)
}

/// Deletes the secrets, then the folders of NEXORA: database, settings,
/// backups, changes discarded in Git, logs and cache. For the uninstaller.
/// What can go goes, even when something else cannot.
///
/// # Errors
///
/// `SECRET_STORE_UNAVAILABLE` or `INTERNAL`: something is left.
pub fn erase(paths: &AppPaths, vault: &Store) -> Result<(), AppError> {
    let mut result = vault
        .list_refs()
        .and_then(|refs| refs.iter().try_for_each(|r| vault.delete(r)));
    for dir in [&paths.data, &paths.backups, &paths.logs, &paths.cache] {
        // Never follows a link found inside.
        result = result.and(gone(std::fs::remove_dir_all(dir)));
        // The folder above, when nothing else is in it.
        if let Some(parent) = dir.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }
    result
}

fn gone(result: std::io::Result<()>) -> Result<(), AppError> {
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(AppError::new(ErrorCode::Internal).with_cause(e))
        }
        _ => Ok(()),
    }
}

/// The files directly in `dir`; none when it cannot be read.
fn children(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
}

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn size_of_file(file: &Path) -> u64 {
    std::fs::metadata(file).map_or(0, |m| m.len())
}

fn size_of_folder(dir: &Path) -> u64 {
    children(dir).map(|f| size_of_file(&f)).sum()
}

/// The end of the newest log file, from the start of a line.
fn last_log(dir: &Path) -> String {
    let Some(newest) = children(dir)
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .max()
    else {
        return String::new();
    };
    let bytes = std::fs::read(newest).unwrap_or_default();
    let from = bytes.len().saturating_sub(LOG_KEPT);
    let end = String::from_utf8_lossy(&bytes[from..]).into_owned();
    if from == 0 {
        return end;
    }
    end.split_once('\n')
        .map_or(String::new(), |(_, rest)| rest.into())
}

/// `text` with the folder of the user written `~`, also as JSON writes it
/// (`\\`) and whatever its case.
fn without_home(text: &str, home: &str) -> String {
    if home.len() < 4 {
        return text.to_string();
    }
    let forms = [
        home.replace('\\', "\\\\"),
        home.to_string(),
        home.replace('\\', "/"),
    ];
    forms.iter().fold(text.to_string(), |text, form| {
        regex::RegexBuilder::new(&regex::escape(form))
            .case_insensitive(true)
            .build()
            .map_or(text.clone(), |r| r.replace_all(&text, "~").into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(root: &Path) -> AppPaths {
        let getenv = |key: &str| (key == "NEXORA_DATA_DIR").then(|| root.display().to_string());
        AppPaths::resolve(getenv).unwrap()
    }

    #[test]
    fn erasing_leaves_nothing_but_what_is_not_nexora() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("NEXORA").display().to_string();
        let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| dir.clone())).unwrap();
        paths.ensure().unwrap();
        std::fs::write(paths.database_file(), "x").unwrap();
        std::fs::create_dir_all(paths.data.join("discarded").join("a")).unwrap();
        let kept = root.path().join("project");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("a.txt"), "mine").unwrap();
        nexora_platform::junction::create(&kept, &paths.cache.join("link")).unwrap();
        let vault = Store::memory();
        vault.set("github:1", &nexora_secrets::Secret::new("s")).unwrap();
        erase(&paths, &vault).unwrap();
        assert!(!Path::new(&dir).exists());
        assert_eq!(vault.list_refs().unwrap(), Vec::<String>::new());
        assert_eq!(std::fs::read_to_string(kept.join("a.txt")).unwrap(), "mine");
        // Nothing left to erase is not an error.
        erase(&paths, &vault).unwrap();
        // A file of the user beside the folders keeps the folder above.
        paths.ensure().unwrap();
        std::fs::write(Path::new(&dir).join("mine.txt"), "x").unwrap();
        erase(&paths, &vault).unwrap();
        assert_eq!(children(Path::new(&dir)).count(), 1);
    }

    #[test]
    fn little_space_left_is_told_once_until_there_is_enough() {
        let dir = tempfile::tempdir().unwrap();
        let services = crate::startup::start(paths(dir.path())).unwrap();
        let storage = &services.storage;
        assert!(!storage.is_low(LOW_SPACE));
        assert!(storage.is_low(LOW_SPACE - 1));
        assert!(!storage.is_low(LOW_SPACE - 1), "told already");
        assert!(!storage.is_low(LOW_SPACE + 1));
        assert!(!storage.is_low(10), "still not enough in between");
        assert!(!storage.is_low(ENOUGH_SPACE));
        assert!(storage.is_low(10));
        assert!(nexora_platform::system::free_space(dir.path()).is_some_and(|free| free > 0));
    }

    #[test]
    fn a_reset_only_deletes_the_files_of_nexora() {
        // The database of the first folder stays open in this process: its
        // reset is asked there, and applied to a second one.
        let first = tempfile::tempdir().unwrap();
        let services = crate::startup::start(paths(first.path())).unwrap();
        services.storage.request_reset(false).unwrap();
        let marker = std::fs::read_to_string(services.paths.data.join(RESET_MARKER)).unwrap();
        services.storage.request_reset(true).unwrap();
        let with_backups = std::fs::read_to_string(services.paths.data.join(RESET_MARKER)).unwrap();

        let second = tempfile::tempdir().unwrap();
        let p = paths(second.path());
        p.ensure().unwrap();
        let backup = p.backups.join("nexora-manual-20260301-080000.db");
        let kept = [p.data.join("mine.txt"), p.data.join("discarded/a.patch")];
        let removed = [p.database_file(), p.data.join("notes-view.json")];
        std::fs::create_dir_all(p.data.join("discarded")).unwrap();
        std::fs::create_dir_all(p.data.join("files-sessions/a")).unwrap();
        for file in kept.iter().chain(&removed).chain([&backup]) {
            std::fs::write(file, "x").unwrap();
        }
        assert!(!apply_pending_reset(&p).unwrap(), "not asked");
        assert!(removed[0].exists());
        std::fs::write(p.data.join(RESET_MARKER), marker).unwrap();
        assert!(apply_pending_reset(&p).unwrap());
        assert!(!apply_pending_reset(&p).unwrap(), "once");
        assert!(kept.iter().all(|f| f.exists()) && backup.exists());
        assert!(!removed.iter().any(|f| f.exists()));
        assert!(!p.data.join("files-sessions").exists());
        std::fs::write(p.data.join(RESET_MARKER), with_backups).unwrap();
        assert!(apply_pending_reset(&p).unwrap());
        assert!(!backup.exists());
    }

    #[test]
    fn the_diagnostic_hides_the_user_and_the_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let services = crate::startup::start(paths(dir.path())).unwrap();
        let token = format!("ghp_{}", "a".repeat(36));
        std::fs::write(
            services.paths.logs.join("nexora.2026-01-01.log"),
            format!("{{\"token\":\"{token}\"}}\n"),
        )
        .unwrap();
        services
            .settings
            .set(&[("appearance.theme", serde_json::json!("light"))])
            .unwrap();
        let file = dir.path().join("report.txt");
        services.storage.write_diagnostic(&file).unwrap();
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("appearance.theme = \"light\""), "{text}");
        assert!(text.contains("{\"token\"") && !text.contains(&token), "{text}");
        assert_eq!(
            without_home(r"C:\Users\me\a c:\\users\\me\\b C:/Users/me/c", r"C:\Users\me"),
            r"~\a ~\\b ~/c"
        );
    }

    #[test]
    fn maintenance_trims_the_cache_and_compacts() {
        let dir = tempfile::tempdir().unwrap();
        let services = crate::startup::start(paths(dir.path())).unwrap();
        let put = |key: &str, at: i64| {
            let row = q::github::PutGitHubCacheParams {
                key: key.into(),
                body: vec![1; 400_000],
                fetched_at: at,
                expires_at: i64::MAX,
                ..Default::default()
            };
            services
                .db
                .write(|tx| q::github::put_github_cache(tx, &row).db())
                .unwrap();
        };
        put("1 GET /repos/octo/demo/issues", 1);
        put("1 GET /repos/Octo/Demo", 2);
        put("1 GET /repos/octo/demo2", 3);
        let size = || services.storage.usage().unwrap().github_cache;
        assert_eq!(size(), 1_200_000);
        services.storage.maintain(0).unwrap();
        assert_eq!(size(), 1_200_000, "under the limit");
        services
            .db
            .write(|tx| q::github::trim_github_cache(tx, 900_000).db())
            .unwrap();
        assert_eq!(size(), 800_000, "the oldest goes");
        services
            .db
            .write(|tx| q::github::clear_github_cache_of(tx, "octo/demo").db())
            .unwrap();
        assert_eq!(size(), 400_000, "only this repository");
        services.storage.clear_github_cache().unwrap();
        services.storage.compact().unwrap();
        assert_eq!(size(), 0);
    }
}
