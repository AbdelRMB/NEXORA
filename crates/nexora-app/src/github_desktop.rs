//! What GitHub Desktop does with GitHub: clone, create and publish a
//! repository, fork it, sync a fork, follow a renamed repository.

use nexora_core::clock::{civil_from_days, unix_millis};
use nexora_core::{AppError, ErrorCode, Id};
use nexora_git::PushOptions;
use nexora_github::{NewRepository, Priority, valid_name};
use std::path::{Path, PathBuf};

use super::{GitHubService, REPOSITORIES_CHANGED, Repo, RepositoriesChanged};

/// Longest description GitHub accepts.
const MAX_DESCRIPTION: usize = 350;

/// A repository to create on this computer, and maybe on GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateRequest {
    /// The folder that receives it.
    pub parent: String,
    /// Its name (also the folder's).
    pub name: String,
    /// One line.
    pub description: String,
    /// Adds a README.
    pub readme: bool,
    /// A `.gitignore` template of GitHub (empty: none).
    pub gitignore: String,
    /// A licence of GitHub (key; empty: none).
    pub license: String,
    /// Publishes it on GitHub.
    pub publish: bool,
    /// Organisation (empty: the account).
    pub org: String,
    /// Private on GitHub.
    pub private: bool,
}

/// A local repository to publish on GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishRequest {
    /// Its name on GitHub.
    pub name: String,
    /// One line.
    pub description: String,
    /// Organisation (empty: the account).
    pub org: String,
    /// Private.
    pub private: bool,
}

/// The URL of `full_name` in the form of an existing URL (SSH or HTTPS).
pub(crate) fn same_form(existing: &str, full_name: &str) -> String {
    if existing.starts_with("git@") || existing.to_ascii_lowercase().starts_with("ssh://") {
        format!("git@github.com:{full_name}.git")
    } else {
        format!("https://github.com/{full_name}.git")
    }
}

/// A licence template with its year and holder filled in.
pub(crate) fn fill_license(body: &str, year: i64, holder: &str) -> String {
    let year = year.to_string();
    body.replace("[year]", &year)
        .replace("[yyyy]", &year)
        .replace("[fullname]", holder)
        .replace("[name of copyright owner]", holder)
}

/// The first files of a new repository, before the templates of GitHub.
pub(crate) fn readme(name: &str, description: &str) -> String {
    if description.is_empty() {
        format!("# {name}\n")
    } else {
        format!("# {name}\n\n{description}\n")
    }
}

fn check_description(description: &str) -> Result<(), AppError> {
    if description.len() > MAX_DESCRIPTION || description.contains(['\r', '\n']) {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "description"));
    }
    Ok(())
}

impl GitHubService {
    fn ready(&self) -> Result<(), AppError> {
        if self.connected() {
            Ok(())
        } else {
            Err(AppError::new(ErrorCode::GitHubNotConnected))
        }
    }

    fn announce(&self, project_id: &str) {
        self.inner.bus.publish(
            REPOSITORIES_CHANGED,
            RepositoriesChanged {
                project_ids: vec![project_id.to_string()],
            },
        );
    }

    /// The folder of the repositories, proposed for a clone.
    #[must_use]
    pub fn repositories_folder(&self) -> PathBuf {
        crate::projects::repositories_folder(&self.inner.settings)
    }

    /// Creates the folder of the repositories the first time it is used;
    /// any other folder must exist.
    fn ensure_folder(&self, parent: &str) -> Result<(), AppError> {
        let folder = self.repositories_folder();
        if Path::new(parent) != folder {
            return Ok(());
        }
        std::fs::create_dir_all(&folder).map_err(|e| nexora_platform::files::path_error(e, &folder))
    }

    /// Clones a repository into `parent/name`, adds it to the projects and
    /// returns the project's ID.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`, `GIT_*`, `CANCELLED`.
    pub fn clone_repository(&self, url: &str, parent: &str, name: &str) -> Result<String, AppError> {
        self.ensure_folder(parent)?;
        let dir = self.inner.git.clone_repository(url, parent, name)?;
        self.inner.discovery.add_project(&dir)
    }

    /// Creates a local repository (README, `.gitignore` and licence from
    /// GitHub's templates), commits them, adds it to the projects and
    /// publishes it when asked. Returns the project's ID.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT`,
    /// `GITHUB_*`, `GIT_*`.
    pub fn create_repository(&self, req: &CreateRequest) -> Result<String, AppError> {
        valid_name(&req.name)?;
        check_description(&req.description)?;
        let files = self.templates(req)?;
        self.ensure_folder(&req.parent)?;
        let dir = self.inner.git.init(&req.parent, &req.name)?;
        for (file, content) in &files {
            let path = Path::new(&dir).join(file);
            std::fs::write(&path, content).map_err(|e| {
                AppError::new(ErrorCode::PathAccessDenied)
                    .param("path", path.to_string_lossy())
                    .with_cause(e)
            })?;
        }
        let id = self.inner.discovery.add_project(&dir)?;
        if !files.is_empty() {
            self.inner.git.stage_all(&id)?;
            self.inner.git.commit(&id, "Initial commit", false)?;
        }
        if req.publish {
            self.publish(
                &id,
                &PublishRequest {
                    name: req.name.clone(),
                    description: req.description.clone(),
                    org: req.org.clone(),
                    private: req.private,
                },
            )?;
        }
        Ok(id)
    }

    fn templates(&self, req: &CreateRequest) -> Result<Vec<(&'static str, String)>, AppError> {
        let mut files = Vec::new();
        if req.readme {
            files.push(("README.md", readme(&req.name, &req.description)));
        }
        if req.gitignore.is_empty() && req.license.is_empty() {
            return Ok(files);
        }
        self.ready()?;
        let client = &self.inner.client;
        if !req.gitignore.is_empty() {
            files.push((".gitignore", client.gitignore_template(&req.gitignore)?));
        }
        if !req.license.is_empty() {
            let body = client.license_template(&req.license)?;
            let holder = self
                .inner
                .auth
                .account()?
                .map_or_else(String::new, |a| if a.name.is_empty() { a.login } else { a.name });
            let days = unix_millis(self.inner.clock.now()).div_euclid(86_400_000);
            let (year, _, _) = civil_from_days(days);
            files.push(("LICENSE", fill_license(&body, year, &holder)));
        }
        Ok(files)
    }

    /// Creates the repository on GitHub, adds it as `origin` and pushes the
    /// current branch to it.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, `CONFLICT` (an `origin` exists), `GITHUB_*`,
    /// `GIT_*`.
    pub fn publish(&self, project_id: &str, req: &PublishRequest) -> Result<(), AppError> {
        Id::parse(project_id)?;
        valid_name(&req.name)?;
        check_description(&req.description)?;
        self.ready()?;
        let git = &self.inner.git;
        if git.remotes(project_id)?.iter().any(|r| r.name == "origin") {
            return Err(AppError::new(ErrorCode::Conflict).param("remote", "origin"));
        }
        let repo = self.inner.client.create_repository(&NewRepository {
            org: req.org.clone(),
            name: req.name.clone(),
            description: req.description.clone(),
            private: req.private,
        })?;
        git.add_remote(project_id, "origin", &repo.clone_url)?;
        if !git.status(project_id)?.head.unborn {
            git.push(
                project_id,
                PushOptions {
                    set_upstream: true,
                    remote: "origin".into(),
                    ..PushOptions::default()
                },
            )?;
        }
        self.announce(project_id);
        Ok(())
    }

    /// Forks the repository of a project on GitHub, then makes the fork
    /// `origin` and the original `upstream`, as GitHub Desktop does.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, `NOT_FOUND`, `GITHUB_*`, `GIT_*`.
    pub fn fork(&self, project_id: &str, org: &str) -> Result<(), AppError> {
        self.ready()?;
        let item = self.project(project_id)?;
        let fork = self.inner.client.fork(&item.owner, &item.name, org)?;
        let git = &self.inner.git;
        if item.remote == "origin" {
            git.rename_remote(project_id, "origin", "upstream")?;
        }
        git.add_remote(
            project_id,
            "origin",
            &same_form(&item.remote_url, &fork.full_name),
        )?;
        self.announce(project_id);
        Ok(())
    }

    /// Brings the commits of the parent repository into the default branch
    /// of the fork, on GitHub.
    ///
    /// # Errors
    ///
    /// `GITHUB_NOT_CONNECTED`, `NOT_FOUND`, `CONFLICT` (not a fork),
    /// `GITHUB_*`.
    pub fn sync_fork(&self, project_id: &str) -> Result<Repo, AppError> {
        self.ready()?;
        let item = self.project(project_id)?;
        if !item.fork || item.default_branch.is_empty() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        self.inner
            .client
            .merge_upstream(&item.owner, &item.name, &item.default_branch)?;
        self.refresh_one(Priority::User, &item, true)?;
        self.announce(project_id);
        self.project(project_id)
    }

    /// Points the remote of a renamed or transferred repository to its new
    /// name (`git remote set-url`), after the user confirmed it.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `CONFLICT` (not renamed), `GIT_*`.
    pub fn update_remote_url(&self, project_id: &str) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        if item.renamed_to.is_empty() {
            return Err(AppError::new(ErrorCode::Conflict));
        }
        let url = same_form(&item.remote_url, &item.renamed_to);
        self.inner.git.set_remote_url(project_id, &item.remote, &url)?;
        self.announce(project_id);
        Ok(())
    }
}
