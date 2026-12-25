//! The security, the statistics and the packages of a repository.

use nexora_core::AppError;
use nexora_github::{
    Advisory, Alert, AlertKind, Contributor, Package, PackageVersion, Priority, Traffic, hidden,
};

use super::GitHubService;

/// How often, and how long apart, GitHub is asked for what it counts.
const COUNTS: usize = 4;
const COUNT_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The security of a repository. A list is absent when it is off, or not
/// allowed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoSecurity {
    /// The open alerts, by kind.
    pub alerts: Vec<(AlertKind, Option<Vec<Alert>>)>,
    /// The advisories.
    pub advisories: Vec<Advisory>,
}

/// An alert closed: its kind, its number and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseAlert(pub AlertKind, pub u64, pub String);

/// The statistics of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoStats {
    /// The commits of the last 52 weeks; none when GitHub still counts.
    pub weeks: Option<Vec<u64>>,
    /// Those who committed the most.
    pub contributors: Vec<Contributor>,
    /// The visits, for those who may push.
    pub views: Option<Traffic>,
    /// The clones, for those who may push.
    pub clones: Option<Traffic>,
}

/// The packages of a repository, or the versions of one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoPackages {
    /// The connection may read packages (scope `read:packages`).
    pub can_read: bool,
    /// It may delete them (scope `delete:packages`).
    pub can_delete: bool,
    /// The packages, when none is chosen.
    pub packages: Vec<Package>,
    /// The versions of the one chosen.
    pub versions: Vec<PackageVersion>,
}

/// A version to delete: the kind and the name of its package, its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteVersion(pub String, pub String, pub i64);

/// Nothing when it is off, or not allowed.
fn seen<T>(answer: Result<T, AppError>) -> Result<Option<T>, AppError> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(e) if hidden(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

impl GitHubService {
    /// The security of the repository of a project.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_security(&self, project_id: &str) -> Result<RepoSecurity, AppError> {
        let item = self.project(project_id)?;
        let client = &self.inner.client;
        let alerts = AlertKind::ALL
            .into_iter()
            .map(|kind| Ok((kind, seen(client.alerts(&item.owner, &item.name, kind))?)))
            .collect::<Result<_, AppError>>()?;
        Ok(RepoSecurity {
            alerts,
            advisories: seen(client.advisories(&item.owner, &item.name))?.unwrap_or_default(),
        })
    }

    /// Closes an alert.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn close_alert(&self, project_id: &str, alert: &CloseAlert) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        self.inner
            .client
            .close_alert(&item.owner, &item.name, alert.0, alert.1, &alert.2)
    }

    /// The statistics of the repository of a project. GitHub counts them
    /// when asked: they are waited for a few seconds.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_stats(&self, project_id: &str) -> Result<RepoStats, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, client) = (&item.owner, &item.name, &self.inner.client);
        let mut weeks = None;
        for i in 0..COUNTS {
            if i > 0 {
                std::thread::sleep(COUNT_WAIT);
            }
            weeks = client.weekly_commits(owner, name)?;
            if weeks.is_some() {
                break;
            }
        }
        Ok(RepoStats {
            weeks,
            contributors: client.contributors(owner, name, false)?,
            views: seen(client.traffic_views(owner, name))?,
            clones: seen(client.traffic_clones(owner, name))?,
        })
    }

    /// The packages of the repository of a project, or the versions of
    /// `chosen` (its kind and its name).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn repo_packages(
        &self,
        project_id: &str,
        chosen: Option<&(String, String)>,
    ) -> Result<RepoPackages, AppError> {
        let scopes = self.inner.auth.account()?.map_or_default(|a| a.scopes);
        let has = |any: &[&str]| scopes.is_empty() || scopes.iter().any(|s| any.contains(&s.as_str()));
        let mut out = RepoPackages {
            can_read: has(&["read:packages", "write:packages", "delete:packages"]),
            can_delete: has(&["delete:packages"]),
            ..RepoPackages::default()
        };
        if !out.can_read {
            return Ok(out);
        }
        let item = self.project(project_id)?;
        let organization = self.is_organization(&item.owner, &item.name)?;
        let client = &self.inner.client;
        if let Some((kind, name)) = chosen {
            out.versions = client.package_versions(&item.owner, organization, kind, name)?;
        } else {
            out.packages = client.packages(&item.owner, &item.name, organization)?;
        }
        Ok(out)
    }

    /// Deletes a version of a package.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_package_version(&self, project_id: &str, version: &DeleteVersion) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let organization = self.is_organization(&item.owner, &item.name)?;
        let DeleteVersion(kind, name, id) = version;
        self.inner
            .client
            .delete_package_version(&item.owner, organization, kind, name, *id)
    }

    fn is_organization(&self, owner: &str, name: &str) -> Result<bool, AppError> {
        let repo = self.inner.client.repository(Priority::User, owner, name, false)?;
        Ok(repo.owner.kind == "Organization")
    }
}
