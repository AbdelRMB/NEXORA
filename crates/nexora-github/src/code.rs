//! The code of a repository read on GitHub: branches and tags, files of a
//! commit, their content, history and blame, and what its home page shows.

use std::collections::BTreeMap;
use std::time::Duration;

use nexora_core::AppError;
use serde::Deserialize;
use serde_json::json;

use crate::client::{Client, Priority, TTL_LIST, TTL_REPOSITORY};
use crate::pulls::{PullCommit, bad, time_millis};
use crate::repos::{is_sha, repo_path};
use crate::wire;

/// Largest file read from GitHub: its limit for the content of a file.
pub const MAX_FILE: u64 = 100 << 20;
/// The files of a commit never change.
const TTL_COMMIT: Duration = Duration::from_hours(24 * 30);
/// Sends the content itself rather than JSON.
const RAW: &str = "application/vnd.github.raw+json";

/// A branch or a tag, and its commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitRef {
    /// Its name.
    pub name: String,
    /// Its commit.
    pub sha: String,
}

/// What an entry of a tree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// A file.
    File,
    /// A folder.
    Folder,
    /// A symbolic link.
    Link,
    /// A submodule.
    Submodule,
}

/// A file or a folder of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    /// Its path from the root, `/` between folders.
    pub path: String,
    /// What it is.
    pub kind: EntryKind,
    /// The hash of its content.
    pub sha: String,
    /// Bytes (files).
    pub size: u64,
    /// A program (files).
    pub executable: bool,
}

/// Every file of a commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileTree {
    /// Its files and folders, by path.
    pub entries: Vec<TreeEntry>,
    /// GitHub gave only a part of them: the repository is too large.
    pub truncated: bool,
}

/// Lines last changed by the same commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlameRange {
    /// First line, from 1.
    pub start: u32,
    /// Last line, included.
    pub end: u32,
    /// The commit.
    pub sha: String,
    /// First line of its message.
    pub title: String,
    /// Its author.
    pub author: String,
    /// When it was written, Unix milliseconds.
    pub at: i64,
}

/// Someone who committed to a repository.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Contributor {
    /// Login; empty for someone without account.
    #[serde(default)]
    pub login: String,
    /// Commits.
    #[serde(default)]
    pub contributions: u64,
}

/// The README of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Readme {
    /// Its path.
    pub path: String,
    /// Its text.
    pub text: String,
}

/// A path of the repository that can be put in a request.
pub(crate) fn valid_path(path: &str) -> Result<&str, AppError> {
    let ok = !path.is_empty()
        && path.len() <= 4096
        && !path.chars().any(char::is_control)
        && path.split('/').all(|s| !s.is_empty() && s != "." && s != "..");
    if ok { Ok(path) } else { Err(bad("path")) }
}

pub(crate) fn valid_sha(sha: &str) -> Result<&str, AppError> {
    if is_sha(sha) { Ok(sha) } else { Err(bad("sha")) }
}

impl Client {
    fn refs(&self, path: &str, force: bool) -> Result<Vec<GitRef>, AppError> {
        #[derive(Deserialize, Default)]
        struct Commit {
            #[serde(default)]
            sha: String,
        }
        #[derive(Deserialize)]
        struct Ref {
            #[serde(default)]
            name: String,
            #[serde(default)]
            commit: Commit,
        }
        let (list, _) = self.get_pages::<Ref>(Priority::View, path, TTL_LIST, force, crate::MAX_PAGES)?;
        Ok(list
            .into_iter()
            .filter(|r| !r.name.is_empty() && is_sha(&r.commit.sha))
            .map(|r| GitRef {
                name: r.name,
                sha: r.commit.sha,
            })
            .collect())
    }

    /// The branches of a repository (1 000 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn branch_refs(&self, owner: &str, name: &str, force: bool) -> Result<Vec<GitRef>, AppError> {
        self.refs(&format!("{}/branches", repo_path(owner, name)?), force)
    }

    /// The tags of a repository (1 000 at most).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn tag_refs(&self, owner: &str, name: &str, force: bool) -> Result<Vec<GitRef>, AppError> {
        self.refs(&format!("{}/tags", repo_path(owner, name)?), force)
    }

    /// Every file of the commit `sha`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn file_tree(&self, owner: &str, name: &str, sha: &str) -> Result<FileTree, AppError> {
        #[derive(Deserialize)]
        struct Entry {
            #[serde(default)]
            path: String,
            #[serde(default)]
            mode: String,
            #[serde(default, rename = "type")]
            kind: String,
            #[serde(default)]
            sha: String,
            #[serde(default)]
            size: u64,
        }
        #[derive(Deserialize)]
        struct Tree {
            #[serde(default)]
            tree: Vec<Entry>,
            #[serde(default)]
            truncated: bool,
        }
        let path = format!(
            "{}/git/trees/{}?recursive=1",
            repo_path(owner, name)?,
            valid_sha(sha)?
        );
        let (tree, _): (Tree, _) = self.get(Priority::View, &path, TTL_COMMIT, false)?;
        Ok(FileTree {
            entries: tree
                .tree
                .into_iter()
                .filter(|e| valid_path(&e.path).is_ok())
                .map(|e| TreeEntry {
                    kind: match (e.kind.as_str(), e.mode.as_str()) {
                        ("tree", _) => EntryKind::Folder,
                        ("commit", _) => EntryKind::Submodule,
                        (_, "120000") => EntryKind::Link,
                        _ => EntryKind::File,
                    },
                    executable: e.mode == "100755",
                    path: e.path,
                    sha: e.sha,
                    size: e.size,
                })
                .collect(),
            truncated: tree.truncated,
        })
    }

    /// The content of a file by its hash, at most `limit` bytes, and
    /// whether some are missing. Never cached.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn file_content(
        &self,
        owner: &str,
        name: &str,
        blob: &str,
        limit: u64,
    ) -> Result<(Vec<u8>, bool), AppError> {
        let path = format!("{}/git/blobs/{}", repo_path(owner, name)?, valid_sha(blob)?);
        self.download_as(Priority::User, &path, limit.min(MAX_FILE), Some(RAW))
    }

    /// The last commits up to `sha`, of the file or folder `path` when
    /// given (100 at most), most recent first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn commits(
        &self,
        owner: &str,
        name: &str,
        sha: &str,
        path: Option<&str>,
    ) -> Result<Vec<PullCommit>, AppError> {
        let mut url = format!(
            "{}/commits?per_page=100&sha={}",
            repo_path(owner, name)?,
            valid_sha(sha)?
        );
        if let Some(path) = path {
            url.push_str("&path=");
            url.push_str(&wire::form_value(valid_path(path)?));
        }
        self.get(Priority::View, &url, TTL_REPOSITORY, false)
            .map(|(list, _)| list)
    }

    /// Who last changed each line of `path` in the commit `sha`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn blame(&self, owner: &str, name: &str, sha: &str, path: &str) -> Result<Vec<BlameRange>, AppError> {
        repo_path(owner, name)?;
        let data = self.graphql(
            "query($owner: String!, $name: String!, $sha: GitObjectID!, $path: String!) { \
             repository(owner: $owner, name: $name) { object(oid: $sha) { ... on Commit { \
             blame(path: $path) { ranges { startingLine endingLine commit { oid messageHeadline \
             authoredDate author { name user { login } } } } } } } } }",
            &json!({ "owner": owner, "name": name, "sha": valid_sha(sha)?, "path": valid_path(path)? }),
        )?;
        let line = |v: &serde_json::Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        let mut out: Vec<BlameRange> = data["repository"]["object"]["blame"]["ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let commit = &r["commit"];
                let login = text(&commit["author"]["user"]["login"]);
                Some(BlameRange {
                    start: line(&r["startingLine"])?,
                    end: line(&r["endingLine"])?,
                    sha: text(&commit["oid"]),
                    title: text(&commit["messageHeadline"]),
                    author: if login.is_empty() {
                        text(&commit["author"]["name"])
                    } else {
                        login
                    },
                    at: time_millis(commit["authoredDate"].as_str().unwrap_or_default()),
                })
            })
            .filter(|r| r.start > 0 && r.start <= r.end)
            .collect();
        out.sort_by_key(|r| r.start);
        Ok(out)
    }

    /// The README of a repository in the commit `sha`, or in the default
    /// branch without one; none when it has none, or when it is not text.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn readme(&self, owner: &str, name: &str, sha: &str) -> Result<Option<Readme>, AppError> {
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            path: String,
            #[serde(default)]
            content: String,
        }
        let mut path = format!("{}/readme", repo_path(owner, name)?);
        // What a commit holds never changes; a branch does.
        let mut ttl = TTL_REPOSITORY;
        if !sha.is_empty() {
            path = format!("{path}?ref={}", valid_sha(sha)?);
            ttl = TTL_COMMIT;
        }
        let file: File = match self.get(Priority::View, &path, ttl, false) {
            Ok((file, _)) => file,
            Err(e) if e.code() == nexora_core::ErrorCode::GitHubNotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(wire::base64(&file.content)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| Readme {
                path: file.path,
                text: text.trim_start_matches('\u{feff}').to_string(),
            }))
    }

    /// The languages of a repository and their bytes, largest first.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn languages(&self, owner: &str, name: &str, force: bool) -> Result<Vec<(String, u64)>, AppError> {
        let path = format!("{}/languages", repo_path(owner, name)?);
        let (map, _): (BTreeMap<String, u64>, _) = self.get(Priority::View, &path, TTL_REPOSITORY, force)?;
        let mut list: Vec<(String, u64)> = map.into_iter().filter(|(_, bytes)| *bytes > 0).collect();
        list.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
        Ok(list)
    }

    /// Those who committed the most (30 at most). None for an empty
    /// repository.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn contributors(&self, owner: &str, name: &str, force: bool) -> Result<Vec<Contributor>, AppError> {
        let path = format!("{}/contributors?per_page=30", repo_path(owner, name)?);
        let (body, _) = self.get_raw(Priority::View, &path, TTL_REPOSITORY, force)?;
        // An empty repository answers 204, without a body.
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(Vec::new());
        }
        serde_json::from_slice(&body)
            .map_err(|e| AppError::new(nexora_core::ErrorCode::GitHubUnavailable).with_cause(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_path_inside_the_repository_is_sent() {
        for ok in [
            "a",
            "src/main.rs",
            "dossier été/fichier 1.txt",
            ".github/x",
            "a..b",
        ] {
            assert!(valid_path(ok).is_ok(), "{ok}");
        }
        for wrong in ["", "/a", "a/", "a//b", "../a", "a/../b", "./a", "a\nb"] {
            assert!(valid_path(wrong).is_err(), "{wrong}");
        }
    }
}
