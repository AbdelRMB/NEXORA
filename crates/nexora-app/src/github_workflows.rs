//! What the workflows of a project are given and leave behind: secrets,
//! variables, environments, caches and artifacts.

use std::io::Read as _;
use std::path::Path;

use nexora_core::{AppError, ErrorCode};
use nexora_files::{Encoding, Root};
use nexora_github::{Artifact, Cache, Environment, Place, Priority, SecretName, Variable, is_workflow_file};
use nexora_secrets::Secret;

use super::GitHubService;
use crate::git::joined;

/// Largest file read as the value of a secret, as GitHub keeps.
const MAX_SECRET: u64 = 48 << 10;

/// The settings of the workflows of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoActions {
    /// The account administers the repository.
    pub admin: bool,
    /// It may push; nothing is read otherwise.
    pub can_write: bool,
    /// The repository belongs to an organization.
    pub organization: bool,
    /// The secrets of the place asked: their names only.
    pub secrets: Vec<SecretName>,
    /// The variables of the place asked.
    pub variables: Vec<Variable>,
    /// The environments of the repository.
    pub environments: Vec<Environment>,
    /// The caches of its workflows.
    pub caches: Vec<Cache>,
}

/// A change of the settings of the workflows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionsChange {
    /// A secret created or replaced: where, its name, its value.
    Secret(Place, String, Secret),
    /// A variable: where, its former name when it exists, the new one.
    Variable(Place, Option<String>, Variable),
    /// A secret (`true`) or a variable deleted.
    DeleteSetting(Place, String, bool),
    /// An environment created or changed, with the people who approve.
    Environment(Environment, Vec<String>),
    /// An environment deleted.
    DeleteEnvironment(String),
    /// A cache deleted.
    DeleteCache(u64),
}

/// The value of a secret read in the file the user chose: a text of 48 KiB
/// at most, kept as it is.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (parameter `field`: `size` or `text`),
/// `PERMISSION_DENIED`, `NOT_FOUND`.
pub fn read_secret_file(path: &Path) -> Result<Secret, AppError> {
    let failed = |e| nexora_platform::files::path_error(e, path);
    let wrong = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(failed)?
        .take(MAX_SECRET + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes.len() as u64 > MAX_SECRET {
        return Err(wrong("size"));
    }
    String::from_utf8(bytes)
        .map(Secret::new)
        .map_err(|_| wrong("text"))
}

/// Where GitHub reads the workflows.
const WORKFLOWS: &str = ".github/workflows";

/// What a new workflow starts from: it does nothing until it is changed.
const NEW_WORKFLOW: &str = r#"name: {name}

on:
  workflow_dispatch:
  push:

permissions:
  contents: read

jobs:
  build:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - name: Build
        run: echo "Replace this line with your commands"
"#;

/// What a plan without the feature answers is an empty list.
fn or_none<T>(result: Result<Vec<T>, AppError>) -> Result<Vec<T>, AppError> {
    match result {
        Err(e) if e.code() == ErrorCode::GitHubNotFound => Ok(Vec::new()),
        other => other,
    }
}

impl GitHubService {
    /// The settings of the workflows of a project; the secrets and the
    /// variables are those of `place`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_actions(&self, project_id: &str, place: &Place) -> Result<RepoActions, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let repo = c.repository(Priority::User, owner, name, false)?;
        let organization = repo.owner.kind == "Organization";
        if !repo.permissions.push {
            return Ok(RepoActions {
                organization,
                ..RepoActions::default()
            });
        }
        std::thread::scope(|s| {
            let secrets = s.spawn(|| c.action_secrets(owner, name, place));
            let variables = s.spawn(|| c.action_variables(owner, name, place));
            let environments = s.spawn(|| or_none(c.environments(owner, name)));
            let caches = or_none(c.caches(owner, name))?;
            Ok(RepoActions {
                admin: repo.permissions.admin,
                can_write: true,
                organization,
                secrets: joined(secrets)?,
                variables: joined(variables)?,
                environments: joined(environments)?,
                caches,
            })
        })
    }

    /// Changes the settings of the workflows of a project. The value of a
    /// secret goes to GitHub, sealed, and is not kept.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (parameter `field`), `GITHUB_*`.
    pub fn change_actions(&self, project_id: &str, change: &ActionsChange) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        match change {
            ActionsChange::Secret(place, secret, value) => {
                c.set_action_secret(owner, name, place, secret, value)
            }
            ActionsChange::Variable(place, was, variable) => {
                c.set_action_variable(owner, name, place, was.as_deref(), variable)
            }
            ActionsChange::DeleteSetting(place, setting, secret) => {
                c.delete_action_setting(owner, name, place, setting, *secret)
            }
            ActionsChange::Environment(env, logins) => c.save_environment(owner, name, env, logins),
            ActionsChange::DeleteEnvironment(env) => c.delete_environment(owner, name, env),
            ActionsChange::DeleteCache(id) => c.delete_cache(owner, name, *id),
        }
    }

    /// The files of the workflows of a project, on this computer.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, the `PATH_*` codes.
    pub fn workflow_files(&self, project_id: &str) -> Result<Vec<String>, AppError> {
        let root = Root::new(&self.project(project_id)?.path)?;
        if !root.path().join(WORKFLOWS).is_dir() {
            return Ok(Vec::new());
        }
        let listing = root.list(WORKFLOWS)?;
        let files = listing.entries.into_iter().map(|e| e.path);
        Ok(files.filter(|p| is_workflow_file(p)).collect())
    }

    /// Writes a new workflow, called `name`, in the folder of a project; its
    /// path. Nothing is sent to GitHub.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `PATH_EXISTS`, the `PATH_*` codes.
    pub fn new_workflow(&self, project_id: &str, name: &str) -> Result<String, AppError> {
        let name = name.trim();
        let file = name.strip_suffix(".yml").or_else(|| name.strip_suffix(".yaml"));
        let title = file.unwrap_or(name);
        let good = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.');
        if title.is_empty() || !title.chars().all(good) || title.starts_with('.') {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "name"));
        }
        let root = Root::new(&self.project(project_id)?.path)?;
        let stem = title.replace(' ', "-").to_lowercase();
        let path = root.create_at("", &format!("{WORKFLOWS}/{stem}.yml"), false)?;
        let text = NEW_WORKFLOW.replace("{name}", title);
        root.save(&path, &text, Encoding::Utf8, None)?;
        Ok(path)
    }

    /// The artifacts of a run.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn artifacts(&self, project_id: &str, run: u64, force: bool) -> Result<Vec<Artifact>, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.artifacts(&item.owner, &item.name, run, force)
    }

    /// Writes an artifact to `target`, as a ZIP archive.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (too large), `GITHUB_NOT_FOUND` (expired),
    /// `PERMISSION_DENIED`, `GITHUB_*`.
    pub fn download_artifact(&self, project_id: &str, id: u64, target: &Path) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let bytes = self.inner.client.artifact(&item.owner, &item.name, id)?;
        std::fs::write(target, bytes).map_err(|e| nexora_platform::files::path_error(e, target))
    }

    /// Deletes an artifact.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_FORBIDDEN`, `GITHUB_*`.
    pub fn delete_artifact(&self, project_id: &str, id: u64) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner.client.delete_artifact(&item.owner, &item.name, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_workflow_has_no_mistake() {
        assert_eq!(nexora_github::workflow_problems(NEW_WORKFLOW), []);
    }

    #[test]
    fn a_secret_file_is_a_short_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.pem");
        std::fs::write(&path, "line 1\nline 2\n").unwrap();
        assert_eq!(read_secret_file(&path).unwrap().reveal(), "line 1\nline 2\n");
        std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        assert!(read_secret_file(&path).is_err());
        std::fs::write(&path, vec![b'a'; 50 << 10]).unwrap();
        assert!(read_secret_file(&path).is_err());
        assert!(read_secret_file(&dir.path().join("none")).is_err());
    }
}
