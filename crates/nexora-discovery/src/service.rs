//! The discovery service: known volumes, exclusions, chosen folders and
//! scans (see `scan.rs`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, Clock, ErrorCode, Id, pathguard};
use nexora_db::queries::discovery as q;
use nexora_db::queries::models::{DiscoveryRoot, DiscoveryRun};
use nexora_db::{Db, DbResultExt};
use nexora_platform::system::{self, Volume, VolumeKind};

use crate::exclusions::{Environment, Matcher, Rule, RuleKind, RuleSource, default_rules};
use crate::plan::VolumeState;
use crate::scan::RunState;
use crate::wsl;

/// Replaces the scan plan by these folders (separated by the system list
/// separator) in development builds.
pub const ENV_ROOTS: &str = "NEXORA_DISCOVERY_ROOTS";

/// Lists the volumes of the computer.
pub type VolumesFn = dyn Fn() -> Result<Vec<Volume>, AppError> + Send + Sync;
/// Names the WSL distributions.
pub type WslFn = dyn Fn() -> Vec<String> + Send + Sync;
/// Moves a folder to the Recycle Bin.
pub type TrashFn = dyn Fn(&Path) -> Result<(), AppError> + Send + Sync;
/// The drive type of a volume: `Some(true)` for an SSD, `None` if unknown.
pub type SsdFn = dyn Fn(&Path) -> Option<bool> + Send + Sync;

/// The dependencies of the service.
pub struct Config {
    /// Database.
    pub db: Arc<Db>,
    /// Event bus.
    pub bus: Bus,
    /// Time.
    pub clock: Arc<dyn Clock>,
    /// User profile, scanned first.
    pub home: String,
    /// NEXORA's own folders, never scanned.
    pub app_dirs: Vec<String>,
    /// Where the scans keep the folders that need not be listed again;
    /// `None`: they list everything.
    pub cache: Option<PathBuf>,
    /// The volumes; `nexora_platform::system::volumes` by default.
    pub volumes: Box<VolumesFn>,
    /// The WSL distributions, asked once; none by default.
    pub wsl: Box<WslFn>,
    /// The drive type; `nexora_platform::system::is_ssd` by default.
    pub is_ssd: Box<SsdFn>,
    /// Moves a folder to the Recycle Bin; `nexora_platform::shell::move_to_trash`
    /// by default.
    pub trash: Box<TrashFn>,
    /// The folders of [`ENV_ROOTS`], read in development builds only.
    pub dev_roots: Option<String>,
}

impl Config {
    /// The configuration of this computer.
    #[must_use]
    pub fn new(db: Arc<Db>, bus: Bus, clock: Arc<dyn Clock>, home: String, app_dirs: Vec<String>) -> Self {
        Self {
            db,
            bus,
            clock,
            home,
            app_dirs,
            cache: None,
            volumes: Box::new(system::volumes),
            wsl: Box::new(Vec::new),
            is_ssd: Box::new(system::is_ssd),
            trash: Box::new(nexora_platform::shell::move_to_trash),
            dev_roots: nexora_platform::env::DEV_BUILD
                .then(|| std::env::var(ENV_ROOTS).ok())
                .flatten()
                .filter(|v| !v.is_empty()),
        }
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("home", &self.home)
            .finish_non_exhaustive()
    }
}

/// A rule as listed to the user: built-in rules can be switched off, rules
/// of the user removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclusion {
    /// The rule.
    pub rule: Rule,
    /// Applied to scans.
    pub enabled: bool,
}

/// Scans the computer and keeps the discovered projects.
#[derive(Debug)]
pub struct Service {
    pub(crate) cfg: Config,
    pub(crate) current: Mutex<Option<Arc<RunState>>>,
    pub(crate) running: AtomicBool,
    /// The WSL distributions: `wsl.exe` takes its time.
    wsl: OnceLock<Vec<String>>,
}

/// The stored serial of a volume.
fn volume_serial(v: &Volume) -> String {
    if v.serial == 0 {
        format!("mount:{}", v.root.display())
    } else {
        format!("{:08X}", v.serial)
    }
}

fn volume_kind(text: &str) -> VolumeKind {
    match text {
        "fixed" => VolumeKind::Fixed,
        "removable" => VolumeKind::Removable,
        "network" => VolumeKind::Network,
        "ram" => VolumeKind::Ram,
        "optical" => VolumeKind::Optical,
        _ => VolumeKind::Unknown,
    }
}

fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound)
}

impl Service {
    /// The service.
    #[must_use]
    pub fn new(cfg: Config) -> Self {
        Self {
            cfg,
            current: Mutex::new(None),
            running: AtomicBool::new(false),
            wsl: OnceLock::new(),
        }
    }

    pub(crate) fn now(&self) -> i64 {
        unix_millis(self.cfg.clock.now())
    }

    /// Marks the scans left running by a previous session (the application
    /// was closed or killed during a scan) as cancelled.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn close_interrupted(&self) -> Result<(), AppError> {
        let now = self.now();
        self.cfg
            .db
            .write(|tx| q::close_interrupted_runs(tx, Some(now)).db())
    }

    /// The volumes of the computer, the new ones recorded, followed by the
    /// ones known but absent now (unplugged drives). New fixed volumes are
    /// included in scans; other kinds are not.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the volumes cannot be listed; database errors.
    pub fn volumes(&self) -> Result<Vec<VolumeState>, AppError> {
        let distributions = self.wsl.get_or_init(|| (self.cfg.wsl)());
        let volumes: Vec<Volume> = (self.cfg.volumes)()?
            .into_iter()
            .filter(|v| v.ready)
            .chain(distributions.iter().map(|d| wsl::volume(d)))
            .collect();
        let ssd: Vec<Option<bool>> = volumes.iter().map(|v| (self.cfg.is_ssd)(&v.root)).collect();
        let now = self.now();
        let mut present = HashSet::new();
        let mut out = self.cfg.db.write(|tx| {
            let mut out = Vec::new();
            for (v, ssd) in volumes.iter().zip(&ssd) {
                let serial = volume_serial(v);
                present.insert(serial.clone());
                let row = q::upsert_volume(
                    tx,
                    &q::UpsertVolumeParams {
                        id: Id::new().to_string(),
                        serial,
                        mount_path: v.root.display().to_string(),
                        label: (!v.label.is_empty()).then(|| v.label.clone()),
                        kind: v.kind.as_str().to_string(),
                        filesystem: (!v.file_system.is_empty()).then(|| v.file_system.clone()),
                        is_ssd: ssd.map(i64::from),
                        included: i64::from(v.kind == VolumeKind::Fixed),
                        last_seen_at: now,
                    },
                )
                .db()?;
                out.push(VolumeState {
                    id: row.id,
                    volume: v.clone(),
                    ssd: *ssd,
                    included: row.included == 1,
                    present: true,
                    last_scanned_at: row.last_scanned_at.unwrap_or_default(),
                });
            }
            Ok(out)
        })?;
        let known = self.cfg.db.read(|conn| q::list_volumes(conn).db())?;
        out.extend(
            known
                .into_iter()
                .filter(|k| !present.contains(&k.serial))
                .map(|k| VolumeState {
                    id: k.id,
                    volume: Volume {
                        root: PathBuf::from(k.mount_path),
                        kind: volume_kind(&k.kind),
                        file_system: k.filesystem.unwrap_or_default(),
                        label: k.label.unwrap_or_default(),
                        serial: 0,
                        total: 0,
                        free: 0,
                        ready: false,
                    },
                    ssd: k.is_ssd.map(|s| s == 1),
                    included: k.included == 1,
                    present: false,
                    last_scanned_at: k.last_scanned_at.unwrap_or_default(),
                }),
        );
        Ok(out)
    }

    /// Includes or excludes a volume from full scans.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn set_volume_included(&self, id: &str, included: bool) -> Result<(), AppError> {
        let rows = self.cfg.db.write(|tx| {
            q::set_volume_included(
                tx,
                &q::SetVolumeIncludedParams {
                    included: i64::from(included),
                    id: id.to_string(),
                },
            )
            .db()
        })?;
        if rows == 0 { Err(not_found()) } else { Ok(()) }
    }

    fn default_rules(&self, volumes: &[VolumeState]) -> Vec<Rule> {
        let roots = volumes
            .iter()
            .map(|v| v.volume.root.display().to_string())
            .collect();
        default_rules(&Environment::current(roots, self.cfg.app_dirs.clone()))
    }

    /// The built-in exclusions (with their state) followed by the user's.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::volumes`]; database errors.
    pub fn exclusions(&self) -> Result<Vec<Exclusion>, AppError> {
        let volumes = self.volumes()?;
        let rows = self.cfg.db.read(|conn| q::list_exclusions(conn).db())?;
        let disabled: HashSet<(String, String)> = rows
            .iter()
            .filter(|r| r.is_default == 1 && r.enabled == 0)
            .map(|r| (r.kind.clone(), r.pattern.clone()))
            .collect();
        let mut out: Vec<Exclusion> = self
            .default_rules(&volumes)
            .into_iter()
            .map(|rule| Exclusion {
                enabled: !disabled.contains(&(rule.kind.as_str().to_string(), rule.pattern.clone())),
                rule,
            })
            .collect();
        out.extend(
            rows.into_iter()
                .filter(|r| r.is_default == 0)
                .filter_map(user_rule),
        );
        Ok(out)
    }

    /// The exclusions applied to scans: the enabled built-in rules followed
    /// by the user's.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn rules(&self, volumes: &[VolumeState]) -> Result<Vec<Rule>, AppError> {
        let rows = self.cfg.db.read(|conn| q::list_exclusions(conn).db())?;
        let disabled: HashSet<(String, String)> = rows
            .iter()
            .filter(|r| r.is_default == 1 && r.enabled == 0)
            .map(|r| (r.kind.clone(), r.pattern.clone()))
            .collect();
        let mut rules: Vec<Rule> = self
            .default_rules(volumes)
            .into_iter()
            .filter(|r| !disabled.contains(&(r.kind.as_str().to_string(), r.pattern.clone())))
            .collect();
        rules.extend(
            rows.into_iter()
                .filter(|r| r.is_default == 0)
                .filter_map(user_rule)
                .filter(|e| e.enabled)
                .map(|e| e.rule),
        );
        Ok(rules)
    }

    /// Adds a rule of the user (path, name or glob, optionally limited to a
    /// folder) and returns its id. Projects already found are kept.
    ///
    /// # Errors
    ///
    /// The errors of [`Rule::validate`]; database errors.
    pub fn add_exclusion(&self, rule: Rule) -> Result<String, AppError> {
        let rule = rule.validate()?;
        let id = Id::new().to_string();
        let scope_key = if rule.scope.is_empty() {
            String::new()
        } else {
            pathguard::key(Path::new(&rule.scope))
        };
        let now = self.now();
        self.cfg.db.write(|tx| {
            q::insert_exclusion(
                tx,
                &q::InsertExclusionParams {
                    id: id.clone(),
                    kind: rule.kind.as_str().to_string(),
                    pattern: rule.pattern.clone(),
                    scope_path: (!rule.scope.is_empty()).then(|| rule.scope.clone()),
                    scope_key,
                    created_at: now,
                },
            )
            .db()
        })?;
        Ok(id)
    }

    /// Deletes a rule of the user.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn remove_exclusion(&self, id: &str) -> Result<(), AppError> {
        let rows = self.cfg.db.write(|tx| q::delete_exclusion(tx, id).db())?;
        if rows == 0 {
            Err(not_found().param("exclusion", id))
        } else {
            Ok(())
        }
    }

    /// Switches a built-in rule on or off.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` for an unknown rule; database errors.
    pub fn set_default_exclusion(
        &self,
        kind: RuleKind,
        pattern: &str,
        enabled: bool,
    ) -> Result<(), AppError> {
        let volumes = self.volumes()?;
        if !self
            .default_rules(&volumes)
            .iter()
            .any(|r| r.kind == kind && r.pattern == pattern)
        {
            return Err(not_found().param("exclusion", pattern));
        }
        let now = self.now();
        self.cfg.db.write(|tx| {
            if enabled {
                q::delete_default_exclusion(
                    tx,
                    &q::DeleteDefaultExclusionParams {
                        kind: kind.as_str().to_string(),
                        pattern: pattern.to_string(),
                    },
                )
                .db()
            } else {
                q::set_default_exclusion(
                    tx,
                    &q::SetDefaultExclusionParams {
                        id: Id::new().to_string(),
                        kind: kind.as_str().to_string(),
                        pattern: pattern.to_string(),
                        created_at: now,
                    },
                )
                .db()
            }
        })
    }

    /// The rule that would skip a folder, if any.
    ///
    /// # Errors
    ///
    /// The errors of `pathguard::clean` and of [`Self::volumes`].
    pub fn test_exclusion(&self, path: &str) -> Result<Option<Rule>, AppError> {
        let clean = pathguard::clean(path)?;
        let volumes = self.volumes()?;
        let rules = self.rules(&volumes)?;
        Ok(Matcher::new(&rules)
            .explain(&clean.display().to_string())
            .cloned())
    }

    /// Excludes a folder from the next scans. Projects already found inside
    /// it are kept.
    ///
    /// # Errors
    ///
    /// As [`Self::add_exclusion`].
    pub fn exclude_path(&self, path: &str) -> Result<(), AppError> {
        self.add_exclusion(Rule::new(RuleKind::Path, path, RuleSource::User))
            .map(|_| ())
    }

    /// Removes a project from the catalogue and records its path so that
    /// later scans do not import it again.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn ignore_project(&self, id: &str) -> Result<(), AppError> {
        let now = self.now();
        self.cfg.db.write(|tx| {
            let p = q::get_project_path(tx, id).db()?;
            q::insert_ignored_path(
                tx,
                &q::InsertIgnoredPathParams {
                    path_key: p.path_key,
                    path: p.path,
                    reason: "removed_by_user".into(),
                    created_at: now,
                },
            )
            .db()?;
            q::delete_project(tx, id).db()
        })
    }

    /// The folders of the "selected folders" mode.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn roots(&self) -> Result<Vec<DiscoveryRoot>, AppError> {
        self.cfg.db.read(|conn| q::list_roots(conn).db())
    }

    /// Adds an existing folder to the "selected folders" mode.
    ///
    /// # Errors
    ///
    /// `PATH_NOT_FOUND`; the errors of `pathguard::clean`; database errors.
    pub fn add_root(&self, path: &str) -> Result<(), AppError> {
        let clean = pathguard::clean(path)?;
        if !std::fs::metadata(&clean).is_ok_and(|m| m.is_dir()) {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", clean.display().to_string()));
        }
        let now = self.now();
        self.cfg.db.write(|tx| {
            q::insert_root(
                tx,
                &q::InsertRootParams {
                    id: Id::new().to_string(),
                    path: clean.display().to_string(),
                    path_key: pathguard::key(&clean),
                    created_at: now,
                },
            )
            .db()
        })
    }

    /// Removes a folder of the "selected folders" mode.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`; database errors.
    pub fn remove_root(&self, id: &str) -> Result<(), AppError> {
        let rows = self.cfg.db.write(|tx| q::delete_root(tx, id).db())?;
        if rows == 0 { Err(not_found()) } else { Ok(()) }
    }

    /// The latest scans, newest first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn runs(&self, limit: i64) -> Result<Vec<DiscoveryRun>, AppError> {
        self.cfg.db.read(|conn| q::list_runs(conn, limit).db())
    }
}

/// A stored rule of the user; `None` for an unknown kind.
fn user_rule(row: q::ListExclusionsRow) -> Option<Exclusion> {
    Some(Exclusion {
        rule: Rule {
            id: row.id,
            kind: RuleKind::parse(&row.kind)?,
            pattern: row.pattern,
            source: RuleSource::User,
            scope: row.scope_path.unwrap_or_default(),
        },
        enabled: row.enabled == 1,
    })
}
