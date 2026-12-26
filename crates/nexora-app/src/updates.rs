//! Automatic updates (ADR-0013): checks the server of the build at start
//! and every day, downloads a newer version in the background, then
//! installs it when the user asks, after a backup of the database.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nexora_core::events::EventName;
use nexora_core::{AppError, Bus, ErrorCode};
use nexora_db::backups::{BackupKind, Backups};
use nexora_i18n::Msg;
use nexora_jobs::{Manager, Scheduler, Spec, Task};
use nexora_settings::{Registry, definitions};
use nexora_updates::install::{self, Pending, Scope};
use nexora_updates::manifest::{self, Channel, PublicKey, Release};
use nexora_updates::server::{self, Server};

/// The state of the updates changed; payload `()`.
pub const STATE_CHANGED: EventName = EventName::new("updates.stateChanged");

/// A newer version is ready to install (payload: [`UpdateReady`]).
pub const UPDATE_READY: EventName = EventName::new("updates.ready");

/// Payload of [`UPDATE_READY`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateReady {
    /// The version.
    pub version: String,
}

/// The version of this build.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Wait after the start before the first check.
const FIRST_CHECK: Duration = Duration::from_secs(30);
/// Time between two automatic checks.
const CHECK_INTERVAL: Duration = Duration::from_hours(24);

/// Why this copy never updates itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Off {
    /// The build has no update server or no key.
    NotConfigured,
    /// Not an installed copy (development build, copied file).
    NotInstalled,
    /// The Microsoft Store updates this copy.
    Store,
}

/// Where the update stands.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateState {
    /// Updates are off for this copy.
    Off(Off),
    /// Not checked since the start.
    Idle,
    /// Reading the manifest.
    Checking,
    /// The newest version is installed.
    UpToDate,
    /// A newer version is being downloaded.
    Downloading {
        /// The version.
        release: Arc<Release>,
        /// Bytes received.
        done: u64,
        /// Bytes in all.
        total: u64,
    },
    /// A newer version is downloaded and checked, ready to install.
    Ready {
        /// The version.
        release: Arc<Release>,
        /// The checked installer.
        installer: PathBuf,
    },
    /// The last check or download failed.
    Failed(Msg),
}

/// The state and what it depends on.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateStatus {
    /// Where the update stands.
    pub state: UpdateState,
    /// Last successful check, Unix milliseconds.
    pub checked_at: Option<i64>,
    /// How this copy is installed.
    pub scope: Option<Scope>,
}

impl UpdateStatus {
    /// The release found, while it downloads or is ready.
    #[must_use]
    pub fn release(&self) -> Option<&Release> {
        match &self.state {
            UpdateState::Downloading { release, .. } | UpdateState::Ready { release, .. } => Some(release),
            _ => None,
        }
    }
}

/// What the service needs.
#[derive(Debug)]
pub struct Deps {
    /// Event bus.
    pub bus: Bus,
    /// Settings.
    pub settings: Arc<Registry>,
    /// Background jobs.
    pub jobs: Manager,
    /// Backups of the database.
    pub backups: Backups,
    /// Downloaded installers and the update in progress.
    pub dir: PathBuf,
    /// Update server (`None`: not configured).
    pub url: Option<String>,
    /// Signing key (`None`: not configured).
    pub key: Option<PublicKey>,
    /// How this copy is installed (`None`: not installed).
    pub scope: Option<Scope>,
    /// Whether the Microsoft Store installed this copy.
    pub store: bool,
}

struct Inner {
    bus: Bus,
    settings: Arc<Registry>,
    jobs: Manager,
    backups: Backups,
    dir: PathBuf,
    server: Option<Server>,
    key: Option<PublicKey>,
    status: Mutex<UpdateStatus>,
}

/// The updates of the application. Cheap to clone.
#[derive(Clone)]
pub struct UpdateService {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for UpdateService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateService").finish_non_exhaustive()
    }
}

/// How the running executable is installed.
#[must_use]
pub fn current_scope() -> Option<Scope> {
    let exe = std::env::current_exe().ok()?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    install::scope_of(&exe, local.as_deref())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl UpdateService {
    /// The service; off when the build or the copy cannot update itself.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        let server = deps.url.as_deref().and_then(|url| Server::new(url).ok());
        let state = if deps.store {
            UpdateState::Off(Off::Store)
        } else if server.is_none() || deps.key.is_none() {
            UpdateState::Off(Off::NotConfigured)
        } else if deps.scope.is_none() {
            UpdateState::Off(Off::NotInstalled)
        } else {
            UpdateState::Idle
        };
        Self {
            inner: Arc::new(Inner {
                bus: deps.bus,
                settings: deps.settings,
                jobs: deps.jobs,
                backups: deps.backups,
                dir: deps.dir,
                server,
                key: deps.key,
                status: Mutex::new(UpdateStatus {
                    state,
                    checked_at: None,
                    scope: deps.scope,
                }),
            }),
        }
    }

    /// The current state.
    #[must_use]
    pub fn status(&self) -> UpdateStatus {
        self.inner
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, change: impl FnOnce(&mut UpdateStatus)) {
        {
            let mut status = self.inner.status.lock().unwrap_or_else(PoisonError::into_inner);
            change(&mut status);
        }
        self.inner.bus.publish(STATE_CHANGED, ());
    }

    fn is_off(&self) -> bool {
        matches!(self.status().state, UpdateState::Off(_))
    }

    /// Checks at `FIRST_CHECK` after the start, then every day, while
    /// `updates.autoCheck` is on.
    pub fn schedule(&self, scheduler: &Scheduler) {
        if self.is_off() {
            return;
        }
        let (this, settings) = (self.clone(), self.inner.settings.clone());
        scheduler.add(
            Task::new(
                "updates.check",
                move || {
                    if settings.bool(definitions::UPDATES_AUTO_CHECK) {
                        CHECK_INTERVAL
                    } else {
                        Duration::ZERO
                    }
                },
                move |_| this.check().map(|_| ()),
            )
            .first_delay(FIRST_CHECK),
        );
    }

    /// Looks for a newer version in the background and downloads it.
    ///
    /// # Errors
    ///
    /// `UNSUPPORTED_PLATFORM` when updates are off; the errors of
    /// submitting the job (`CONFLICT` while a check runs).
    pub fn check(&self) -> Result<nexora_core::Id, AppError> {
        if self.is_off() {
            return Err(AppError::new(ErrorCode::UnsupportedPlatform));
        }
        let this = self.clone();
        self.inner
            .jobs
            .submit(Spec::new("updates.check", "updates", 0, move |job| {
                let result = this.run_check(
                    &|done, total| {
                        job.progress(
                            i64::try_from(done).unwrap_or(0),
                            i64::try_from(total).unwrap_or(0),
                            "download",
                            "",
                        );
                    },
                    &|| job.is_cancelled(),
                );
                if let Err(e) = &result {
                    if e.code() != ErrorCode::Cancelled {
                        tracing::warn!(error = %e, "update check failed");
                    }
                    let msg = Msg::error(e);
                    this.set(|s| s.state = UpdateState::Failed(msg));
                }
                result
            }))
    }

    fn run_check(&self, progress: &dyn Fn(u64, u64), cancelled: &dyn Fn() -> bool) -> Result<(), AppError> {
        let (Some(server), Some(key)) = (&self.inner.server, &self.inner.key) else {
            return Err(AppError::new(ErrorCode::UnsupportedPlatform));
        };
        let Some(scope) = self.status().scope else {
            return Err(AppError::new(ErrorCode::UnsupportedPlatform));
        };
        // Checked again every day: a version is announced once.
        let known = match self.status().state {
            UpdateState::Ready { release, .. } => Some(release.version.clone()),
            _ => None,
        };
        if known.is_none() {
            self.set(|s| s.state = UpdateState::Checking);
        }
        let channel = Channel::from_setting(&self.inner.settings.string(definitions::UPDATES_CHANNEL));
        let checked = now_ms();
        // No manifest on this channel: nothing published there yet.
        let release = match server.manifest(channel)? {
            Some(bytes) => Some(manifest::open(&bytes, key)?),
            None => None,
        };
        let Some(release) = release.filter(|r| nexora_updates::is_newer(&r.version, CURRENT)) else {
            install::clean(&self.inner.dir, None);
            self.set(|s| {
                s.state = UpdateState::UpToDate;
                s.checked_at = Some(checked);
            });
            return Ok(());
        };
        let release = Arc::new(release);
        let installer = scope.installer(&release.installers).clone();
        let total = installer.size;
        self.set(|s| {
            s.state = UpdateState::Downloading {
                release: release.clone(),
                done: 0,
                total,
            };
            s.checked_at = Some(checked);
        });
        let mut last = 0u64;
        let path = server.download(
            &installer,
            &self.inner.dir,
            &mut |done, total| {
                progress(done, total);
                // An event per percent at most.
                if done == total || done.saturating_sub(last) >= total / 100 {
                    last = done;
                    let release = release.clone();
                    self.set(|s| s.state = UpdateState::Downloading { release, done, total });
                }
            },
            cancelled,
        )?;
        install::clean(&self.inner.dir, Some(&path));
        tracing::info!(version = %release.version, "update ready");
        let version = release.version.clone();
        self.set(|s| {
            s.state = UpdateState::Ready {
                release,
                installer: path,
            };
        });
        if known.as_ref() != Some(&version) {
            self.inner.bus.publish(UPDATE_READY, UpdateReady { version });
        }
        Ok(())
    }

    /// Installs the ready update: backs up the database, notes the
    /// expected version, starts the installer. The caller then closes the
    /// application, which the installer waits for and starts again.
    ///
    /// # Errors
    ///
    /// `CONFLICT` when no update is ready, `UPDATE_INVALID` when the
    /// installer changed on the disk, the errors of the backup and of
    /// starting the installer (`CANCELLED` when the elevation is refused).
    pub fn install(&self) -> Result<(), AppError> {
        let UpdateState::Ready { release, installer } = self.status().state else {
            return Err(AppError::new(ErrorCode::Conflict));
        };
        let Some(scope) = self.status().scope else {
            return Err(AppError::new(ErrorCode::UnsupportedPlatform));
        };
        // Checked again: the file may have changed since the download.
        if !server::matches(&installer, scope.installer(&release.installers))? {
            let _ = std::fs::remove_file(&installer);
            self.set(|s| s.state = UpdateState::Idle);
            return Err(AppError::new(ErrorCode::UpdateInvalid).param("reason", "sha256"));
        }
        self.inner.backups.create(BackupKind::BeforeUpdate)?;
        Pending {
            version: release.version.clone(),
            from: CURRENT.to_string(),
        }
        .save(&self.inner.dir)?;
        let switches = install::installer_args();
        let switches: Vec<&str> = switches.iter().map(String::as_str).collect();
        if let Err(e) = nexora_process::Runner::new().launch_installer(&installer, &switches) {
            let _ = Pending::take(&self.inner.dir);
            return Err(e);
        }
        tracing::info!(version = %release.version, "update started");
        Ok(())
    }

    /// The outcome of the update started before this run, if any:
    /// `Ok(version)` when this run is that version, `Err` otherwise.
    #[must_use]
    pub fn finished_update(&self) -> Option<Result<String, AppError>> {
        let pending = Pending::take(&self.inner.dir)?;
        install::clean(&self.inner.dir, None);
        Some(outcome(&pending, CURRENT))
    }

    /// Folder of the downloaded installers.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.inner.dir
    }
}

/// Whether the update recorded in `pending` reached `current`.
fn outcome(pending: &Pending, current: &str) -> Result<String, AppError> {
    if pending.version == current {
        tracing::info!(from = %pending.from, to = %current, "updated");
        Ok(pending.version.clone())
    } else {
        tracing::warn!(expected = %pending.version, running = %current, "update did not install");
        Err(AppError::new(ErrorCode::UpdateInstallFailed).param("version", pending.version.clone()))
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
