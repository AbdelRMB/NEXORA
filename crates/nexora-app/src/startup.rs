//! What runs before the window: data folders, a pending restore, the
//! database and its migrations, the settings, discovery.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use nexora_core::events::EventName;
use nexora_core::{AppError, Bus, ErrorCode, SystemClock};
use nexora_db::Db;
use nexora_db::backups::Backups;
use nexora_discovery::Service as DiscoveryService;
use nexora_jobs::{Manager, Scheduler, Task};
use nexora_platform::instance::{Acquired, SingleInstance};
use nexora_platform::paths::{AppPaths, ENV_DATA_DIR};
use nexora_settings::{DbStore, Registry, definitions};

use crate::discovery::{Discovery, app_dirs, home_dir};
use crate::extensions::ids;

/// Identifies the application (single-instance lock, taskbar). Never
/// changes: every version uses the same identifier. A development build is
/// another application, which never wakes or blocks the installed one.
pub const APP_ID: &str = if cfg!(debug_assertions) {
    "com.nexora.app.dev"
} else {
    "com.nexora.app"
};

/// The identity of this copy for Windows: a run of the end-to-end tests has
/// its own (the value of [`ENV_E2E`]), and so have a portable copy and that
/// of the Microsoft Store, that can be open at the same time as the
/// installed one.
#[must_use]
pub fn app_id() -> String {
    match e2e() {
        Some(run) => format!("{APP_ID}.e2e.{run}"),
        None if portable().is_some() => format!("{APP_ID}.portable"),
        None if store() => format!("{APP_ID}.store"),
        None => APP_ID.to_string(),
    }
}

/// The file beside `nexora.exe` that makes the copy portable.
pub const PORTABLE_FILE: &str = "nexora.portable";
/// The folder of the data of a portable copy, beside `nexora.exe`.
pub const PORTABLE_DIR: &str = "nexora-data";

/// Where a portable copy keeps its files; `None` for the other copies.
#[must_use]
pub fn portable() -> Option<&'static Path> {
    static PORTABLE: std::sync::LazyLock<Option<PathBuf>> = std::sync::LazyLock::new(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| portable_in(exe.parent()?))
    });
    PORTABLE.as_deref()
}

/// Whether the Microsoft Store installed this copy, and updates it.
#[must_use]
pub fn store() -> bool {
    nexora_platform::package::is_packaged()
}

/// The folder where this copy keeps everything, when it is not that of the
/// installed one: beside a portable copy, or the one Windows gives to the
/// copy of the Microsoft Store.
#[must_use]
pub fn own_dir() -> Option<PathBuf> {
    if let Some(dir) = portable() {
        return Some(dir.to_path_buf());
    }
    // Without it, the usual folders: Windows keeps them apart too.
    store().then(nexora_platform::package::data_dir)?.ok()
}

fn portable_in(dir: &Path) -> Option<PathBuf> {
    dir.join(PORTABLE_FILE).is_file().then(|| dir.join(PORTABLE_DIR))
}

/// Set by the end-to-end tests to the name of their run. Development builds
/// only: the vault of Windows, the startup entry, the updates and the
/// services of the Internet are then left alone.
pub const ENV_E2E: &str = "NEXORA_E2E";
/// The simulated GitHub of an end-to-end test (`http://127.0.0.1:port`).
pub const ENV_E2E_GITHUB: &str = "NEXORA_E2E_GITHUB";
/// The simulated service asked about the dependencies in one.
pub const ENV_E2E_REGISTRY: &str = "NEXORA_E2E_REGISTRY";
/// The port of the simulated Docker engine of one.
pub const ENV_E2E_DOCKER: &str = "NEXORA_E2E_DOCKER";
/// The server that answers instead of GitLab and Bitbucket in one.
pub const ENV_E2E_FORGE: &str = "NEXORA_E2E_FORGE";
/// The simulated `kubectl` of one.
pub const ENV_E2E_KUBECTL: &str = "NEXORA_E2E_KUBECTL";
/// The file "chosen" in one, where the dialog of Windows would open.
pub const ENV_E2E_PICK: &str = "NEXORA_E2E_PICK";
/// The server of the catalogue of extensions in one, and the key that signs
/// it.
pub const ENV_E2E_CATALOGUE: &str = "NEXORA_E2E_CATALOGUE";
/// See [`ENV_E2E_CATALOGUE`].
pub const ENV_E2E_CATALOGUE_KEY: &str = "NEXORA_E2E_CATALOGUE_KEY";
/// The language of an end-to-end test, instead of that of Windows.
pub const ENV_E2E_LANGUAGE: &str = "NEXORA_E2E_LANGUAGE";
/// Set: the times of the last hour are shown as "now" (visual tests).
pub const ENV_E2E_STILL: &str = "NEXORA_E2E_STILL";
/// Set: the copy says it comes from the Microsoft Store in one.
pub const ENV_E2E_STORE: &str = "NEXORA_E2E_STORE";
/// The WSL distribution an end-to-end test sees.
pub const ENV_E2E_WSL: &str = "NEXORA_E2E_WSL";
/// An address of this computer where nothing answers.
const NOWHERE: &str = "http://127.0.0.1:1";

/// The run of the end-to-end tests this process belongs to, if any.
fn e2e() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(ENV_E2E).ok().filter(|v| !v.is_empty())
    } else {
        None
    }
}

/// Whether the screens of this run are compared with those of another one.
#[must_use]
pub fn times_are_still() -> bool {
    e2e().is_some() && std::env::var_os(ENV_E2E_STILL).is_some()
}

/// Whether the window comes to the front when it opens. That of an
/// end-to-end test stays behind: what the user types must not reach it.
#[must_use]
pub fn takes_focus() -> bool {
    e2e().is_none()
}

/// The notifications of Windows, under the name and the icon of NEXORA.
/// Tests show none.
#[must_use]
pub fn system_toasts(paths: &AppPaths) -> Option<nexora_platform::toast::Toasts> {
    if cfg!(test) || e2e().is_some() {
        return None;
    }
    if store() {
        return Some(nexora_platform::toast::Toasts::packaged());
    }
    let icon = paths.cache.join("notification.png");
    let image = include_bytes!("../resources/appicon.png");
    if !std::fs::metadata(&icon).is_ok_and(|m| m.len() == image.len() as u64) {
        let written = std::fs::create_dir_all(&paths.cache).and_then(|()| std::fs::write(&icon, image));
        if let Err(e) = written {
            tracing::warn!(error = %e, "cannot write the icon of the notifications");
        }
    }
    nexora_platform::toast::Toasts::register(&app_id(), APP_TITLE, &icon)
        .map_err(|e| tracing::warn!(error = %e, "no notifications of Windows"))
        .ok()
}

/// The service asked about the dependencies; tests never touch the real one.
pub(crate) fn registry_server() -> String {
    if cfg!(test) || e2e().is_some() {
        return std::env::var(ENV_E2E_REGISTRY)
            .ok()
            .filter(|url| on_this_computer(url))
            .unwrap_or_else(|| NOWHERE.to_string());
    }
    nexora_registry::SERVER.to_string()
}

/// The file an end-to-end test chooses.
#[must_use]
pub fn e2e_pick() -> Option<PathBuf> {
    e2e()?;
    std::env::var_os(ENV_E2E_PICK).map(PathBuf::from)
}

/// Where the Docker engine listens; tests never touch the real one.
fn docker_place() -> nexora_docker::Place {
    if cfg!(test) || e2e().is_some() {
        let port = std::env::var(ENV_E2E_DOCKER).ok().and_then(|p| p.parse().ok());
        return nexora_docker::Place::Local(port.unwrap_or(1));
    }
    nexora_docker::Place::Pipe
}

/// The server asked instead of GitLab and Bitbucket; tests never touch the
/// real ones.
fn forge_base() -> Option<String> {
    (cfg!(test) || e2e().is_some()).then(|| {
        std::env::var(ENV_E2E_FORGE)
            .ok()
            .filter(|url| on_this_computer(url))
            .unwrap_or_else(|| NOWHERE.to_string())
    })
}

/// The `kubectl` of the user; tests never run it.
fn kubectl() -> nexora_kubernetes::Kubectl {
    let program = if cfg!(test) || e2e().is_some() {
        std::env::var(ENV_E2E_KUBECTL).unwrap_or_else(|_| "no-kubectl".to_string())
    } else {
        "kubectl".to_string()
    };
    nexora_kubernetes::Kubectl::new(Arc::default(), program)
}

/// The API used instead of GitHub's during an end-to-end test. Anything but
/// this computer is refused: no token ever leaves for another server.
fn e2e_github() -> Option<String> {
    e2e()?;
    Some(
        std::env::var(ENV_E2E_GITHUB)
            .ok()
            .filter(|url| on_this_computer(url))
            .unwrap_or_else(|| NOWHERE.to_string()),
    )
}

/// The WSL distributions of this computer; a test sees the one it names.
fn wsl_distributions() -> Vec<String> {
    if cfg!(test) || e2e().is_some() {
        return std::env::var(ENV_E2E_WSL).ok().into_iter().collect();
    }
    nexora_terminal::wsl_distributions(&nexora_process::Runner::new())
}

/// Whether `url` is `http://127.0.0.1:<port>`, and nothing else.
fn on_this_computer(url: &str) -> bool {
    url.strip_prefix("http://127.0.0.1:")
        .is_some_and(|port| port.parse::<u16>().is_ok())
}

/// The title of the window: a development build says it is one.
pub const APP_TITLE: &str = if cfg!(debug_assertions) {
    "NEXORA Dev"
} else {
    "NEXORA"
};

/// Where a development build keeps its files when `NEXORA_DATA_DIR` is not
/// set: never in the folders of the installed application.
pub const DEV_DIR_NAME: &str = "NEXORA-dev";

/// The integrity check of the database failed (payload: [`DatabaseDamaged`]).
pub const DATABASE_DAMAGED: EventName = EventName::new("app.databaseDamaged");

/// Payload of [`DATABASE_DAMAGED`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatabaseDamaged {
    /// The error code (`DB_CORRUPTED`).
    pub code: ErrorCode,
}

/// The daily backup failed (payload: [`BackupFailed`]).
pub const BACKUP_FAILED: EventName = EventName::new("app.backupFailed");

/// Payload of [`BACKUP_FAILED`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupFailed {
    /// Why.
    pub code: ErrorCode,
}

/// Background jobs run at once.
const JOB_SLOTS: usize = 2;
/// How often the tasks and notes deleted long ago are removed for good.
const TRASH_CHECK: Duration = Duration::from_hours(12);
/// How often the tasks due are looked for, and the wait before the first
/// time.
const REMINDERS: Duration = Duration::from_mins(15);
const REMINDERS_FIRST: Duration = Duration::from_secs(30);
/// How often the scheduler looks at its tasks.
const SCHEDULER_TICK: Duration = Duration::from_secs(5);
/// How often the daily backup is checked, and the wait before the first check.
const BACKUP_CHECK: Duration = Duration::from_hours(1);
const BACKUP_FIRST: Duration = Duration::from_mins(5);
/// How often the integrity of the database is checked, and the wait before
/// the first check (none after a restore).
const INTEGRITY_CHECK: Duration = Duration::from_hours(24);
const INTEGRITY_FIRST: Duration = Duration::from_mins(2);

/// How often what expired is removed from the database, and the wait before
/// the first time.
const MAINTENANCE: Duration = Duration::from_hours(24);
const MAINTENANCE_FIRST: Duration = Duration::from_mins(10);

/// How often the space left on the disk is looked at, and the wait before
/// the first time.
const SPACE_CHECK: Duration = Duration::from_mins(10);
const SPACE_FIRST: Duration = Duration::from_mins(1);

/// The services shared by the interface.
#[derive(Clone, Debug)]
pub struct Services {
    /// Data folders.
    pub paths: AppPaths,
    /// Event bus.
    pub bus: Bus,
    /// Database.
    pub db: Arc<Db>,
    /// Settings.
    pub settings: Arc<Registry>,
    /// Background jobs.
    pub jobs: Manager,
    /// Periodic work.
    pub scheduler: Arc<Scheduler>,
    /// A backup was restored at this start.
    pub restored: bool,
    /// Discovery of the projects of the computer.
    pub discovery: Arc<Discovery>,
    /// The synchronization with other computers.
    pub sync: crate::sync::Sync,
    /// The actions on projects.
    pub projects: crate::projects::Projects,
    /// Tasks.
    pub tasks: crate::tasks::Tasks,
    /// Notes.
    pub notes: crate::notes::Notes,
    /// The files of the projects, read-only.
    pub files: crate::files::Files,
    /// The language servers of the projects.
    pub code_help: crate::code_help::CodeHelp,
    /// The HTTP requests of the projects.
    pub requests: crate::requests::RequestService,
    /// The extensions the user added.
    pub plugins: crate::plugins::Plugins,
    /// The extensions that can be installed.
    pub catalogue: crate::catalogue::Catalogue,
    /// The databases of the user.
    pub databases: crate::databases::DatabaseService,
    /// The Docker engine of this computer.
    pub docker: nexora_docker::Docker,
    /// GitLab and Bitbucket.
    pub forges: crate::forges::ForgeService,
    /// The clusters of the user, through their `kubectl`.
    pub kubectl: nexora_kubernetes::Kubectl,
    /// The snippets.
    pub snippets: crate::snippets::Snippets,
    /// Tools of the computer, versions and variables of projects.
    pub environments: crate::environments::EnvService,
    /// Workspaces: groups of projects with their layout.
    pub workspaces: crate::workspaces::WorkspaceService,
    /// The notification centre.
    pub notifications: crate::notifications::Center,
    /// The full text index (tasks and notes in the palette).
    pub search: nexora_search::Index,
    /// Git.
    pub git: crate::git::GitService,
    /// GitHub.
    pub github: crate::github::GitHubService,
    /// Terminals.
    pub terminals: Arc<nexora_terminal::Manager>,
    /// Profiles, saved commands and their runs.
    pub terminal: crate::terminals::TerminalService,
    /// Writes commit messages, with the Gemini key of the user.
    pub assistant: crate::assistant::Assistant,
    /// Sizes, clean-up, reset and diagnostics.
    pub storage: crate::storage::Storage,
    /// The modules that can be turned off.
    pub extensions: crate::extensions::Extensions,
    /// The statistics.
    pub stats: crate::stats::Stats,
    /// Automatic updates.
    pub updates: crate::updates::UpdateService,
}

/// Prepares the services: folders, pending restore, database (migrated,
/// with a backup before any migration), settings.
///
/// # Errors
///
/// Errors of the database (`DB_*`) and of the folders.
#[allow(
    clippy::too_many_lines,
    reason = "every service, in the order they need each other"
)]
pub fn start(paths: AppPaths) -> Result<Services, AppError> {
    paths.ensure()?;
    if crate::storage::apply_pending_reset(&paths)? {
        tracing::info!("application reset");
    }
    let now = SystemTime::now();
    let db_file = paths.database_file();
    let restored = match nexora_db::backups::apply_pending_restore(&db_file, &paths.backups, now) {
        Ok(Some(name)) => {
            tracing::info!(backup = %name, "backup restored");
            true
        }
        Ok(None) => false,
        // A bad request is dropped: the current database stays.
        Err(e) => {
            tracing::warn!(error = %e, "restore request ignored");
            false
        }
    };
    let db = Arc::new(Db::open(&db_file)?);
    let migration = nexora_db::migrate::migrate(&db, &paths.backups, now)?;
    if migration.from != migration.to {
        tracing::info!(from = migration.from, to = migration.to, "database migrated");
    }
    let server = crate::github::chosen_server(&db);
    if !server.is_public() {
        tracing::info!("another GitHub server than github.com is used");
    }
    nexora_core::github_host::choose(server);
    let bus = Bus::default();
    let settings = Registry::new(
        definitions::all(),
        Box::new(DbStore::new(db.clone())),
        Some(bus.clone()),
        Arc::new(SystemClock),
    )?;
    settings.load()?;
    if e2e().is_some()
        && let Ok(language) = std::env::var(ENV_E2E_LANGUAGE)
    {
        settings.set(&[(definitions::LANGUAGE, serde_json::json!(language))])?;
    }
    let settings = Arc::new(settings);
    let extensions = crate::extensions::Extensions::new(db.clone(), bus.clone())?;
    let jobs = Manager::new(bus.clone(), Arc::new(SystemClock), JOB_SLOTS);
    let discovery = Arc::new(Discovery::new(
        Arc::new(DiscoveryService::new(nexora_discovery::Config {
            cache: Some(paths.cache.join("scan")),
            wsl: Box::new(wsl_distributions),
            ..nexora_discovery::Config::new(
                db.clone(),
                bus.clone(),
                Arc::new(SystemClock),
                home_dir(),
                app_dirs(&paths),
            )
        })),
        jobs.clone(),
        settings.clone(),
        bus.clone(),
    ));
    let projects =
        crate::projects::Projects::new(db.clone(), discovery.clone(), settings.clone(), bus.clone());
    let store = Arc::new(vault());
    let forges = crate::forges::ForgeService::new(
        db.clone(),
        nexora_forges::Forges::new(db.clone(), store.clone(), Arc::new(SystemClock), forge_base()),
    );
    let databases = crate::databases::DatabaseService::new(db.clone(), store.clone());
    // Tests never touch Google: the fake server of the registry answers.
    let server = (cfg!(test) || e2e().is_some()).then(registry_server);
    let assistant = crate::assistant::Assistant::new(store.clone(), server);
    let folders = crate::folders::Folders::load(&paths.data);
    let git = crate::git::GitService::new(crate::git::Deps {
        folders: folders.clone(),
        db: db.clone(),
        bus: bus.clone(),
        settings: settings.clone(),
        jobs: jobs.clone(),
        projects: projects.repository().clone(),
        discovery: discovery.service().clone(),
        assistant: assistant.clone(),
        discarded: paths.data.join("discarded"),
    });
    let github = crate::github::GitHubService::new(crate::github::Deps {
        db: db.clone(),
        bus: bus.clone(),
        settings: settings.clone(),
        jobs: jobs.clone(),
        store: store.clone(),
        git: git.clone(),
        discovery: discovery.service().clone(),
        api_url: e2e_github(),
        extensions: extensions.clone(),
        wikis: paths.cache.join("wikis"),
    });
    let environments =
        crate::environments::EnvService::new(db.clone(), store.clone(), projects.clone(), bus.clone());
    let terminals = Arc::new({
        let environments = environments.clone();
        terminal_manager(&settings, &bus, &paths)
            .with_project_env(move |project| environments.for_project(project))
    });
    let terminal = crate::terminals::TerminalService::new(
        Arc::new(nexora_terminal::store::Store::new(
            db.clone(),
            Arc::new(SystemClock),
        )),
        terminals.clone(),
        projects.repository().clone(),
    );
    terminal.follow(&bus);
    let updates = updates_service(&paths, &db, &bus, &settings, &jobs);
    let tasks = crate::tasks::Tasks::new(db.clone(), projects.clone(), bus.clone());
    let workspaces = crate::workspaces::WorkspaceService::new(
        db.clone(),
        projects.clone(),
        bus.clone(),
        paths.data.clone(),
    );
    let files = crate::files::Files::new(
        db.clone(),
        projects.clone(),
        folders.clone(),
        git.clone(),
        bus.clone(),
    );
    let plugins = crate::plugins::Plugins::new(crate::plugins::Deps {
        db: db.clone(),
        bus: bus.clone(),
        extensions: extensions.clone(),
        projects: projects.clone(),
        files: files.clone(),
        git: git.clone(),
    })?;
    let sync = crate::sync::Sync::new(crate::sync::Deps {
        db: db.clone(),
        store: store.clone(),
        settings: settings.clone(),
        projects: projects.clone(),
        workspaces: workspaces.clone(),
        bus: bus.clone(),
    });
    Ok(Services {
        sync,
        plugins,
        catalogue: catalogue(),
        stats: crate::stats::Stats::new(crate::stats::Deps {
            db: db.clone(),
            bus: bus.clone(),
            settings: settings.clone(),
            projects: projects.clone(),
            workspaces: workspaces.clone(),
            git: git.clone(),
            github: github.clone(),
            tasks: tasks.clone(),
            terminals: terminals.clone(),
            extensions: extensions.clone(),
        }),
        extensions,
        storage: crate::storage::Storage::new(
            db.clone(),
            paths.clone(),
            settings.clone(),
            store,
            projects.repository().clone(),
        ),
        tasks,
        notes: crate::notes::Notes::new(db.clone(), projects.clone(), bus.clone()),
        files,
        code_help: crate::code_help::CodeHelp::new(
            Arc::new(nexora_process::Runner::new()),
            settings.clone(),
            projects.clone(),
            folders,
            bus.clone(),
        ),
        snippets: crate::snippets::Snippets::new(db.clone(), projects.clone(), bus.clone()),
        databases,
        forges,
        docker: nexora_docker::Docker::new(docker_place()),
        kubectl: kubectl(),
        requests: crate::requests::RequestService::new(
            db.clone(),
            environments.clone(),
            projects.clone(),
            bus.clone(),
        ),
        environments,
        workspaces,
        notifications: crate::notifications::Center::new(db.clone(), bus.clone()),
        search: nexora_search::Index::new(db.clone()),
        assistant,
        updates,
        terminals,
        terminal,
        git,
        github,
        paths,
        jobs,
        discovery,
        projects,
        scheduler: Arc::new(Scheduler::new(Arc::new(SystemClock))),
        bus,
        db,
        settings,
        restored,
    })
}

/// Deletes everything NEXORA keeps for the user ([`crate::links::ERASE`]);
/// the code the process ends with: 0 done, 1 something is left, 2 NEXORA is
/// running. The folders are the usual ones: `NEXORA_DATA_DIR`, that could
/// point anywhere, only counts in end-to-end tests.
#[must_use]
pub fn erase() -> i32 {
    let _instance = match SingleInstance::acquire(&app_id()) {
        Ok(Acquired::First(instance)) => instance,
        Ok(Acquired::AlreadyRunning) => return 2,
        Err(_) => return 1,
    };
    let known = |key: &str| match own_dir() {
        Some(dir) if key == ENV_DATA_DIR => Some(dir.display().to_string()),
        _ if key == ENV_DATA_DIR && e2e().is_none() => None,
        _ => std::env::var(key).ok(),
    };
    AppPaths::resolve(known)
        .and_then(|paths| crate::storage::erase(&paths, &vault()))
        .map_or(1, |()| 0)
}

/// The vault of the machine; tests never touch it.
fn vault() -> nexora_secrets::Store {
    if cfg!(test) || e2e().is_some() {
        nexora_secrets::Store::memory()
    } else if portable().is_some() {
        // Its accounts are not those of the installed application.
        nexora_secrets::Store::system_for(&format!("{}-portable", nexora_secrets::SERVICE_NAME))
    } else if store() {
        nexora_secrets::Store::system_for(&format!("{}-store", nexora_secrets::SERVICE_NAME))
    } else {
        nexora_secrets::Store::system()
    }
}

/// The extensions that can be installed; tests never ask the real server.
fn catalogue() -> crate::catalogue::Catalogue {
    use nexora_updates::manifest::PublicKey;
    if cfg!(test) || e2e().is_some() {
        let url = std::env::var(ENV_E2E_CATALOGUE).ok();
        let url = url.filter(|url| on_this_computer(url));
        let key = std::env::var(ENV_E2E_CATALOGUE_KEY).ok();
        let key = key.and_then(|key| PublicKey::from_hex(&key).ok());
        // The same key signs both in a test.
        return crate::catalogue::Catalogue::new(url.as_deref(), key, key);
    }
    crate::catalogue::Catalogue::new(
        nexora_updates::server_url(),
        nexora_updates::public_key(),
        nexora_updates::extensions_key(),
    )
}

/// The updates of this build and this copy.
fn updates_service(
    paths: &AppPaths,
    db: &Arc<Db>,
    bus: &Bus,
    settings: &Arc<Registry>,
    jobs: &Manager,
) -> crate::updates::UpdateService {
    crate::updates::UpdateService::new(crate::updates::Deps {
        bus: bus.clone(),
        settings: settings.clone(),
        jobs: jobs.clone(),
        backups: Backups::new(db.clone(), paths.backups.clone(), Arc::new(SystemClock)),
        dir: paths.cache.join("updates"),
        url: nexora_updates::server_url()
            .filter(|_| e2e().is_none())
            .map(str::to_string),
        key: nexora_updates::public_key(),
        // Tests never look at the copy that runs them.
        scope: if cfg!(test) {
            None
        } else {
            crate::updates::current_scope()
        },
        store: store() || (e2e().is_some() && std::env::var_os(ENV_E2E_STORE).is_some()),
    })
}

/// The terminal sessions, reading the settings at each use.
fn terminal_manager(settings: &Arc<Registry>, bus: &Bus, paths: &AppPaths) -> nexora_terminal::Manager {
    use nexora_settings::definitions as keys;
    let runner = Arc::new(nexora_process::Runner::new());
    let detector = nexora_terminal::Detector::new(nexora_terminal::System::real(runner));
    let (custom, default_shell, limits) = (settings.clone(), settings.clone(), settings.clone());
    let (integration, scripts) = (settings.clone(), paths.data.join("shell"));
    let count = |s: &Registry, key: &str| usize::try_from(s.int(key)).unwrap_or(1);
    nexora_terminal::Manager::new(detector, bus.clone(), Arc::new(SystemClock))
        .with_custom(move || nexora_terminal::CustomShell {
            path: custom.string(keys::TERMINAL_CUSTOM_SHELL_PATH),
            args: custom.string(keys::TERMINAL_CUSTOM_SHELL_ARGS),
        })
        .with_integration(move || {
            integration.bool(keys::TERMINAL_INTEGRATION).then(|| {
                if let Err(e) = nexora_terminal::integration::write_scripts(&scripts) {
                    tracing::warn!(error = %e, "cannot write the shell scripts");
                }
                scripts.clone()
            })
        })
        .with_default_shell(move || default_shell.string(keys::TERMINAL_DEFAULT_SHELL))
        .with_limits(move || nexora_terminal::Limits {
            sessions: count(&limits, keys::TERMINAL_MAX_SESSIONS),
            scrollback_mb: count(&limits, keys::TERMINAL_SCROLLBACK),
        })
        .with_home(|| Some(home_dir()).filter(|h| !h.is_empty()).map(PathBuf::from))
}

impl Services {
    /// The backups of the database.
    #[must_use]
    pub fn backups(&self) -> Backups {
        Backups::new(self.db.clone(), self.paths.backups.clone(), Arc::new(SystemClock))
    }

    /// Keeps the startup entry of Windows in step with
    /// `general.startWithSystem`: written again at each start (an update
    /// reinstalls the application), changed with the setting.
    fn follow_autostart(&self) {
        let apply = |enabled: bool| {
            if store() {
                // Windows answers later.
                std::thread::spawn(move || {
                    if let Err(e) = nexora_platform::package::set_autostart(enabled) {
                        tracing::warn!(error = %e, "cannot change the startup task");
                    }
                });
                return;
            }
            let exe = match std::env::current_exe() {
                Ok(exe) => exe,
                Err(e) => {
                    tracing::warn!(error = %e, "cannot find the executable for the startup entry");
                    return;
                }
            };
            if let Err(e) = nexora_platform::autostart::set(enabled, &exe) {
                tracing::warn!(error = %e, "cannot change the startup entry");
            }
        };
        if self.settings.bool(definitions::START_WITH_SYSTEM) {
            apply(true);
        }
        let settings = Arc::downgrade(&self.settings);
        self.settings.on_change(move |keys| {
            if keys.iter().any(|k| k == definitions::START_WITH_SYSTEM)
                && let Some(settings) = settings.upgrade()
            {
                apply(settings.bool(definitions::START_WITH_SYSTEM));
            }
        });
    }

    /// Starts the periodic work: the daily backup, the integrity check of
    /// the database (which publishes [`DATABASE_DAMAGED`] on failure), and
    /// discovery (a scan at startup, then its periodic work).
    pub fn start_background(&self) {
        if e2e().is_none() && portable().is_none() {
            self.follow_autostart();
        }
        crate::notifications::start(
            &self.bus,
            self.db.clone(),
            self.projects.repository().clone(),
            self.terminals.clone(),
            self.settings.clone(),
        );
        self.watch_storage();
        let (db, bus) = (self.db.clone(), self.bus.clone());
        self.scheduler.add(
            Task::new(
                "db.integrity",
                || INTEGRITY_CHECK,
                move |_| {
                    let checked = nexora_db::backups::integrity_check(&db);
                    if let Err(e) = &checked {
                        tracing::error!(error = %e, "database damaged");
                        bus.publish(DATABASE_DAMAGED, DatabaseDamaged { code: e.code() });
                    }
                    checked
                },
            )
            .first_delay(if self.restored {
                Duration::ZERO
            } else {
                INTEGRITY_FIRST
            }),
        );
        let (tasks, extensions) = (self.tasks.clone(), self.extensions.clone());
        self.scheduler.add(
            Task::new(
                "tasks.reminders",
                || REMINDERS,
                move |_| extensions.run(ids::TASKS, || tasks.remind()),
            )
            .first_delay(REMINDERS_FIRST),
        );
        let tasks = self.tasks.clone();
        self.scheduler.add(Task::new(
            "tasks.trash",
            || TRASH_CHECK,
            move |_| tasks.purge().map(|_| ()),
        ));
        let notes = self.notes.clone();
        self.scheduler.add(Task::new(
            "notes.trash",
            || TRASH_CHECK,
            move |_| notes.purge().map(|_| ()),
        ));
        self.start_discovery();
        self.git.start_background(&self.scheduler);
        self.github.start_background(&self.scheduler);
        self.updates.schedule(&self.scheduler);
        self.sync.schedule(&self.scheduler);
        self.stats.start_background(&self.scheduler);
        // The tools of the computer: read again a while after the start,
        // when the cache is older than a day or PATH changed.
        let (environments, extensions) = (self.environments.clone(), self.extensions.clone());
        self.scheduler.add(
            Task::new(
                "environments.refresh",
                || Duration::from_hours(1),
                move |_| {
                    extensions.run(ids::ENVIRONMENTS, || match environments.cached()? {
                        Some(_) => Ok(()),
                        None => environments.refresh().map(drop),
                    })
                },
            )
            .first_delay(Duration::from_secs(90)),
        );
        self.scheduler.start(SCHEDULER_TICK);
    }

    /// The daily backup, the cleaning of the database and the space left on
    /// its disk.
    fn watch_storage(&self) {
        let this = self.clone();
        let settings = self.settings.clone();
        let failed = AtomicBool::new(false);
        self.scheduler.add(
            Task::new(
                "db.backup",
                || BACKUP_CHECK,
                move |_| {
                    let made = this.daily_backup();
                    // Tried again every hour, announced once.
                    let failed = failed.swap(made.is_err(), Ordering::Relaxed);
                    if let (Err(e), false) = (&made, failed) {
                        this.bus.publish(BACKUP_FAILED, BackupFailed { code: e.code() });
                    }
                    made
                },
            )
            .first_delay(BACKUP_FIRST)
            .ready(move || settings.bool(definitions::BACKUP_DAILY)),
        );
        let storage = self.storage.clone();
        self.scheduler.add(
            Task::new(
                "db.maintenance",
                || MAINTENANCE,
                move |_| storage.maintain(nexora_core::clock::unix_millis(SystemTime::now())),
            )
            .first_delay(MAINTENANCE_FIRST),
        );
        let storage = self.storage.clone();
        let bus = self.bus.clone();
        self.scheduler.add(
            Task::new(
                "storage.space",
                || SPACE_CHECK,
                move |_| {
                    storage.check_space(&bus);
                    Ok(())
                },
            )
            .first_delay(SPACE_FIRST),
        );
    }

    /// Closes the scans interrupted by the previous session, starts a scan
    /// of the computer and the periodic work of discovery.
    fn start_discovery(&self) {
        let service = self.discovery.service();
        if let Err(e) = service.close_interrupted() {
            tracing::warn!(error = %e, "cannot close interrupted scans");
        }
        let scanning = match self.discovery.start_quick() {
            Ok(_) => true,
            Err(e) => {
                tracing::warn!(error = %e, "cannot start the startup scan");
                false
            }
        };
        self.discovery.start_background(&self.scheduler, scanning);
    }

    /// Stops the periodic work and the jobs (at the end of the application).
    pub fn stop_background(&self) {
        self.terminals.close_all();
        self.scheduler.stop();
        self.discovery.stop_background();
        self.git.stop_background();
        self.github.stop_background();
        if let Err(e) = self.jobs.shutdown(Duration::from_secs(5)) {
            tracing::warn!(error = %e, "jobs still running at exit");
        }
    }

    /// Makes the daily backup when it is due and enabled, keeping the
    /// number of daily backups the settings ask for.
    ///
    /// # Errors
    ///
    /// Those of the backup (`DB_*`, `DISK_FULL`).
    pub fn daily_backup(&self) -> Result<(), AppError> {
        if !self.settings.bool(definitions::BACKUP_DAILY) {
            return Ok(());
        }
        let keep = usize::try_from(self.settings.int(definitions::BACKUP_KEEP)).unwrap_or(1);
        if self.backups().daily_if_due(keep)? {
            tracing::info!("daily backup made");
        }
        Ok(())
    }
}

/// Longest wait for the instance being replaced to end (`--after-pid`).
const AFTER_PID_WAIT: Duration = Duration::from_secs(30);

/// When the process started, as early as `main` can tell.
static STARTED: OnceLock<Instant> = OnceLock::new();

/// Marks the start of the process; called first in `main`.
pub fn mark_started() {
    let _ = STARTED.set(Instant::now());
}

/// The time since [`mark_started`] (zero when it was not called).
#[must_use]
pub fn since_start() -> Duration {
    STARTED.get().map_or(Duration::ZERO, Instant::elapsed)
}

/// When started with `--after-pid <pid>` (a restart, to restore a backup),
/// waits for that process to end so the database and the single-instance
/// lock are free.
pub fn wait_for_previous_instance(args: &[String]) {
    let Some(pid) = args
        .windows(2)
        .find(|w| w[0] == "--after-pid")
        .and_then(|w| w[1].parse::<u32>().ok())
    else {
        return;
    };
    let start = Instant::now();
    while nexora_platform::procs::is_alive(pid) && start.elapsed() < AFTER_PID_WAIT {
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_beside_the_program_makes_it_portable() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(portable_in(dir.path()), None);
        std::fs::write(dir.path().join(PORTABLE_FILE), "").unwrap();
        assert_eq!(portable_in(dir.path()), Some(dir.path().join("nexora-data")));
    }

    #[test]
    fn an_end_to_end_test_only_reaches_this_computer() {
        assert!(on_this_computer("http://127.0.0.1:4321"));
        for wrong in [
            "https://api.github.com",
            "http://127.0.0.1:80@evil.example",
            "http://127.0.0.1:80/x",
            "http://127.0.0.1.evil.example:80",
            "http://127.0.0.1:",
        ] {
            assert!(!on_this_computer(wrong), "{wrong}");
        }
    }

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
