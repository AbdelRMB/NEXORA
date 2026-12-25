//! The environments for the views: the tools found on the computer (from
//! the cache, or read again), what a project expects, and the variables of
//! projects. Every change is told ([`ENVIRONMENTS_CHANGED`]).

use std::path::Path;
use std::sync::Arc;

use nexora_core::{AppError, Bus, EventName, SystemClock};
use nexora_db::Db;
use nexora_environments::envvars::{Parsed, PathEntry, SystemVar, parse_dotenv, path_entries, system_vars};
use nexora_environments::{
    Detected, Environments as Store, Expected, Fit, Manager, Profile, Var, detect_all, expected, fit,
    managers,
};
use nexora_process::Runner;
use nexora_secrets::{Secret, Store as Vault};

use crate::projects::Projects;

/// The environments changed (tools read again, a variable written).
pub const ENVIRONMENTS_CHANGED: EventName = EventName::new("environments.changed");

/// A version a project expects, and how the installed tool compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// What the project asks.
    pub expected: Expected,
    /// The installed version, if any.
    pub installed: Option<String>,
    /// How they compare.
    pub fit: Fit,
}

/// The environments.
#[derive(Clone)]
pub struct EnvService {
    store: Store,
    projects: Projects,
    runner: Arc<Runner>,
    bus: Bus,
}

impl std::fmt::Debug for EnvService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvService").finish_non_exhaustive()
    }
}

fn path_var() -> String {
    std::env::var("PATH").unwrap_or_default()
}

/// How the installed tools meet what a project expects.
#[must_use]
pub fn checks(expected: Vec<Expected>, tools: &[Detected]) -> Vec<Check> {
    expected
        .into_iter()
        .map(|e| {
            let installed = tools
                .iter()
                .find(|t| t.id == e.tool)
                .and_then(|t| t.version.clone());
            let known = nexora_environments::catalog::tool(&e.tool).is_some();
            let fit = if known || installed.is_some() {
                fit(&e.constraint, installed.as_deref())
            } else {
                Fit::Unknown
            };
            Check {
                expected: e,
                installed,
                fit,
            }
        })
        .collect()
}

impl EnvService {
    /// The environments of `db`, secrets in `vault`.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>, projects: Projects, bus: Bus) -> Self {
        Self {
            store: Store::new(db, vault, Arc::new(SystemClock)),
            projects,
            runner: Arc::new(Runner::new()),
            bus,
        }
    }

    /// The tools of the cache, if fresh (a day, same `PATH`).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn cached(&self) -> Result<Option<Vec<Detected>>, AppError> {
        self.store.cached_tools(&path_var())
    }

    /// Reads every tool again (slow: runs their version commands) and
    /// keeps them.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn refresh(&self) -> Result<Vec<Detected>, AppError> {
        let path = path_var();
        self.runner.reset_cache();
        let now = nexora_core::clock::unix_millis(std::time::SystemTime::now());
        let tools = detect_all(&self.runner, &path, now);
        self.store.keep_tools(&tools, &path)?;
        self.bus.publish(ENVIRONMENTS_CHANGED, ());
        Ok(tools)
    }

    /// Keeps `tools` as if they had just been read (tests, imports).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep(&self, tools: &[Detected]) -> Result<(), AppError> {
        self.store.keep_tools(tools, &path_var())?;
        self.bus.publish(ENVIRONMENTS_CHANGED, ());
        Ok(())
    }

    /// The tools: from the cache when fresh, read again otherwise.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn tools(&self) -> Result<Vec<Detected>, AppError> {
        match self.cached()? {
            Some(tools) => Ok(tools),
            None => self.refresh(),
        }
    }

    /// The folders of `PATH`, problems marked.
    #[must_use]
    pub fn path_entries(&self) -> Vec<PathEntry> {
        path_entries(&path_var())
    }

    /// The variables of the system but `PATH`, secrets hidden.
    #[must_use]
    pub fn system_vars(&self) -> Vec<SystemVar> {
        system_vars(
            std::env::vars_os()
                .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())),
        )
    }

    /// The version managers found, and the versions they hold.
    #[must_use]
    pub fn managers(&self) -> Vec<Manager> {
        managers(|name| std::env::var(name).ok())
    }

    fn root(&self, project: &str) -> Result<std::path::PathBuf, AppError> {
        nexora_core::Id::parse(project)?;
        Ok(self.projects.repository().get(project)?.path.into())
    }

    /// What a project expects and how the tools meet it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` for an unknown project, database errors.
    pub fn checks(&self, project: &str, tools: &[Detected]) -> Result<Vec<Check>, AppError> {
        Ok(checks(expected(&self.root(project)?), tools))
    }

    fn changed<T>(&self, result: Result<T, AppError>) -> Result<T, AppError> {
        if result.is_ok() {
            self.bus.publish(ENVIRONMENTS_CHANGED, ());
        }
        result
    }

    /// The profiles of a project, the default first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn profiles(&self, project: &str) -> Result<Vec<Profile>, AppError> {
        self.store.profiles(project)
    }

    /// Adds a profile.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn add_profile(&self, project: &str, name: &str) -> Result<String, AppError> {
        self.changed(self.store.add_profile(project, name))
    }

    /// Makes a profile the default.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn set_default(&self, project: &str, profile: &str) -> Result<(), AppError> {
        self.changed(self.store.set_default(project, profile))
    }

    /// Removes a profile that is not the default.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database and vault errors.
    pub fn delete_profile(&self, project: &str, profile: &str) -> Result<(), AppError> {
        self.changed(self.store.delete_profile(project, profile))
    }

    /// The variables of a profile, secrets without value.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn vars(&self, profile: &str) -> Result<Vec<Var>, AppError> {
        self.store.vars(profile)
    }

    /// Every variable of a profile with its value, for a request the user
    /// sends. Never logged.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn resolved(&self, profile: &str) -> Result<Vec<(String, Secret)>, AppError> {
        self.store.resolved(profile)
    }

    /// Writes a variable.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database and vault errors.
    pub fn set_var(&self, profile: &str, key: &str, value: &str, secret: bool) -> Result<(), AppError> {
        self.changed(self.store.set_var(profile, key, value, secret))
    }

    /// Removes a variable.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn delete_var(&self, profile: &str, key: &str) -> Result<(), AppError> {
        self.changed(self.store.delete_var(profile, key))
    }

    /// The value of a variable, a secret's from the vault.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database and vault errors.
    pub fn reveal(&self, profile: &str, key: &str) -> Result<Secret, AppError> {
        self.store.reveal(profile, key)
    }

    /// The variables of a `.env` file of the project (read only), keys that
    /// look secret marked.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, the `PATH_*` codes.
    pub fn read_dotenv(&self, project: &str, name: &str) -> Result<Vec<Parsed>, AppError> {
        let root = self.root(project)?;
        let file = nexora_files::Root::new(&root.to_string_lossy())?.resolve(name)?;
        let text = std::fs::read_to_string(&file)
            .map_err(|_| AppError::new(nexora_core::ErrorCode::NotFound).param("path", name))?;
        Ok(parse_dotenv(&text))
    }

    /// The `.env` files at the top of a project.
    #[must_use]
    pub fn dotenv_files(&self, project: &str) -> Vec<String> {
        let Ok(root) = self.root(project) else {
            return Vec::new();
        };
        let mut names: Vec<String> = std::fs::read_dir(&root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n == ".env" || n.starts_with(".env."))
            .collect();
        names.sort();
        names
    }

    /// Adds variables read from a `.env` file.
    ///
    /// # Errors
    ///
    /// The errors of [`EnvService::set_var`].
    pub fn import(&self, profile: &str, vars: &[(Parsed, bool)]) -> Result<usize, AppError> {
        self.changed(self.store.import(profile, vars))
    }

    /// The variables to give a terminal or a command of a project: those
    /// of its default profile. Empty when there are none or on error.
    #[must_use]
    pub fn for_project(&self, project: &str) -> Vec<(String, String)> {
        match self.store.resolved_default(project) {
            Ok(vars) => vars
                .into_iter()
                .map(|(k, v)| (k, v.reveal().to_string()))
                .collect(),
            Err(e) => {
                tracing::warn!(code = %e.code(), "project variables unavailable");
                Vec::new()
            }
        }
    }
}

/// Whether `path` names a `.env` file.
#[must_use]
pub fn is_dotenv(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == ".env" || n.starts_with(".env."))
}
