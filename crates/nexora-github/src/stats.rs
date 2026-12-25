//! The statistics of a repository and its packages.

use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde_json::Value;

use crate::client::{Client, Priority};
use crate::pulls::bad;
use crate::repos::{repo_path, valid_name};
use crate::time_millis;
use crate::wire::form_value;

/// The kinds of packages: GitHub lists one at a time.
const PACKAGE_KINDS: [&str; 6] = ["container", "npm", "nuget", "maven", "rubygems", "docker"];

/// The visits of the last two weeks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    /// How many.
    pub total: u64,
    /// By how many different people.
    pub unique: u64,
    /// Each day with some: Unix milliseconds, and how many.
    pub days: Vec<(i64, u64)>,
}

/// A package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    /// `container`, `npm`, `nuget`…
    pub kind: String,
    /// Its name.
    pub name: String,
    /// How many versions it has.
    pub versions: u64,
    /// Last change, Unix milliseconds.
    pub at: i64,
    /// Anyone can read it.
    pub public: bool,
    /// Page on GitHub.
    pub url: String,
}

/// A version of a package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackageVersion {
    /// Its number.
    pub id: i64,
    /// Its name: a version, or the hash of an image.
    pub name: String,
    /// The tags of an image.
    pub tags: Vec<String>,
    /// Created at, Unix milliseconds.
    pub at: i64,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn traffic(v: &Value, list: &str) -> Traffic {
    Traffic {
        total: v["count"].as_u64().unwrap_or_default(),
        unique: v["uniques"].as_u64().unwrap_or_default(),
        days: v[list]
            .as_array()
            .into_iter()
            .flatten()
            .map(|d| {
                (
                    d["timestamp"].as_str().map_or_default(time_millis),
                    d["count"].as_u64().unwrap_or_default(),
                )
            })
            .collect(),
    }
}

fn owner_path(owner: &str, organization: bool) -> Result<String, AppError> {
    valid_name(owner)?;
    let of = if organization { "orgs" } else { "users" };
    Ok(format!("/{of}/{owner}/packages"))
}

/// The path of a package: its name may hold a `/`.
fn package_path(owner: &str, organization: bool, kind: &str, name: &str) -> Result<String, AppError> {
    if !PACKAGE_KINDS.contains(&kind) || name.is_empty() || name.len() > 255 || matches!(name, "." | "..") {
        return Err(bad("package"));
    }
    Ok(format!(
        "{}/{kind}/{}",
        owner_path(owner, organization)?,
        form_value(name)
    ))
}

impl Client {
    fn now_of(&self, path: &str) -> Result<Value, AppError> {
        self.get(Priority::User, path, Duration::ZERO, true)
            .map(|(v, _)| v)
    }

    /// The commits of each of the last 52 weeks, the oldest first; none
    /// while GitHub counts them.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn weekly_commits(&self, owner: &str, name: &str) -> Result<Option<Vec<u64>>, AppError> {
        let path = format!("{}/stats/participation", repo_path(owner, name)?);
        let (body, _) = self.get_raw(Priority::User, &path, Duration::ZERO, true)?;
        // Without a body, or with an empty one, while it counts.
        let v: Value = serde_json::from_slice(&body).unwrap_or_default();
        Ok(v["all"]
            .as_array()
            .map(|weeks| weeks.iter().map(|w| w.as_u64().unwrap_or_default()).collect()))
    }

    /// The visits of the page of a repository: those who may push only.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn traffic_views(&self, owner: &str, name: &str) -> Result<Traffic, AppError> {
        let path = format!("{}/traffic/views", repo_path(owner, name)?);
        Ok(traffic(&self.now_of(&path)?, "views"))
    }

    /// The clones of a repository: those who may push only.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn traffic_clones(&self, owner: &str, name: &str) -> Result<Traffic, AppError> {
        let path = format!("{}/traffic/clones", repo_path(owner, name)?);
        Ok(traffic(&self.now_of(&path)?, "clones"))
    }

    /// The packages made from a repository (scope `read:packages`), the
    /// last changed first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn packages(&self, owner: &str, name: &str, organization: bool) -> Result<Vec<Package>, AppError> {
        repo_path(owner, name)?;
        let base = owner_path(owner, organization)?;
        let full = format!("{owner}/{name}");
        let mut out = Vec::new();
        for kind in PACKAGE_KINDS {
            let path = format!("{base}?package_type={kind}");
            let answer = self.get_pages::<Value>(Priority::User, &path, Duration::ZERO, true, 3);
            let list = match answer {
                Ok((list, _)) => list,
                // GitHub does not serve this kind any more.
                Err(e) if e.code() == ErrorCode::GitHubValidation => continue,
                Err(e) => return Err(e),
            };
            let of_this = |v: &&Value| {
                v["repository"]["full_name"]
                    .as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&full))
            };
            out.extend(list.iter().filter(of_this).map(|v| Package {
                kind: kind.to_string(),
                name: text(&v["name"]),
                versions: v["version_count"].as_u64().unwrap_or_default(),
                at: v["updated_at"].as_str().map_or_default(time_millis),
                public: v["visibility"] == "public",
                url: text(&v["html_url"]),
            }));
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.at));
        Ok(out)
    }

    /// The versions of a package (100 at most), the last first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn package_versions(
        &self,
        owner: &str,
        organization: bool,
        kind: &str,
        name: &str,
    ) -> Result<Vec<PackageVersion>, AppError> {
        let path = format!("{}/versions", package_path(owner, organization, kind, name)?);
        let (list, _): (Vec<Value>, _) = self.get_pages(Priority::User, &path, Duration::ZERO, true, 1)?;
        Ok(list
            .iter()
            .map(|v| PackageVersion {
                id: v["id"].as_i64().unwrap_or_default(),
                name: text(&v["name"]),
                tags: v["metadata"]["container"]["tags"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(text)
                    .collect(),
                at: v["created_at"].as_str().map_or_default(time_millis),
            })
            .collect())
    }

    /// Deletes a version of a package (scope `delete:packages`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn delete_package_version(
        &self,
        owner: &str,
        organization: bool,
        kind: &str,
        name: &str,
        id: i64,
    ) -> Result<(), AppError> {
        let path = format!("{}/versions/{id}", package_path(owner, organization, kind, name)?);
        self.write::<Value>("DELETE", &path, None).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_package_stays_one_part_of_the_path() {
        let path = package_path("octo", false, "container", "app/web").unwrap();
        assert_eq!(path, "/users/octo/packages/container/app%2Fweb");
        assert!(package_path("octo", true, "other", "a").is_err());
        assert!(package_path("octo", true, "npm", "..").is_err());
    }
}
