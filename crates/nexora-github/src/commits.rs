//! Files changed directly on GitHub: one commit, on a branch or on a new
//! one, without a clone.

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Client;
use crate::code::{valid_path, valid_sha};
use crate::pulls::{MAX_BODY, bad, valid_branch, valid_title};
use crate::repos::{is_sha, repo_path};
use crate::wire;

/// A file changed by a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileChange {
    /// Created, or replaced.
    Write {
        /// Its path.
        path: String,
        /// Its whole content.
        content: Vec<u8>,
        /// A program.
        executable: bool,
    },
    /// Put elsewhere, its content unchanged.
    Move {
        /// Its path until now.
        from: String,
        /// Its new path.
        to: String,
        /// The hash of its content.
        blob: String,
        /// A program.
        executable: bool,
    },
    /// Removed.
    Delete {
        /// Its path.
        path: String,
    },
}

/// A commit to write on GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileCommit {
    /// The branch the files were read on.
    pub branch: String,
    /// The commit they were read in: the parent of the new one.
    pub parent: String,
    /// The branch to create for the commit; `None`: it goes on `branch`.
    pub new_branch: Option<String>,
    /// The first line of its message.
    pub title: String,
    /// The rest of its message, may be empty.
    pub body: String,
    /// What it changes.
    pub changes: Vec<FileChange>,
}

impl FileCommit {
    /// The branch the commit ends on.
    #[must_use]
    pub fn target(&self) -> &str {
        self.new_branch.as_deref().unwrap_or(&self.branch)
    }

    /// Checks the fields before anything is sent.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`).
    pub fn validate(&self) -> Result<(), AppError> {
        valid_sha(&self.parent)?;
        if !valid_branch(&self.branch) {
            return Err(bad("branch"));
        }
        if let Some(new) = &self.new_branch
            && (!valid_branch(new) || *new == self.branch)
        {
            return Err(bad("newBranch"));
        }
        if !valid_title(&self.title) {
            return Err(bad("title"));
        }
        if self.body.chars().count() > MAX_BODY {
            return Err(bad("body"));
        }
        if self.changes.is_empty() {
            return Err(bad("changes"));
        }
        for change in &self.changes {
            match change {
                FileChange::Write { path, .. } | FileChange::Delete { path } => {
                    valid_path(path)?;
                }
                FileChange::Move { from, to, blob, .. } => {
                    valid_path(from)?;
                    valid_path(to)?;
                    valid_sha(blob)?;
                }
            }
        }
        Ok(())
    }
}

/// An entry of the new tree; without a hash, the file is removed.
fn entry(path: &str, executable: bool, sha: Option<&str>) -> Value {
    let mode = if executable { "100755" } else { "100644" };
    json!({ "path": path, "mode": mode, "type": "blob", "sha": sha })
}

impl Client {
    /// Creates an object of the repository and gives its hash.
    fn create_object(&self, path: &str, body: &Value) -> Result<String, AppError> {
        #[derive(Deserialize)]
        struct Created {
            #[serde(default)]
            sha: String,
        }
        self.write::<Created>("POST", path, Some(body))?
            .map(|c| c.sha)
            .filter(|sha| is_sha(sha))
            .ok_or_else(|| AppError::new(ErrorCode::GitHubUnavailable))
    }

    /// Writes one commit with every change, then moves the branch to it, or
    /// creates the new branch on it: nothing is visible before that last
    /// step. A branch that moved since the files were read is left alone.
    /// Gives the hash of the commit.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`), `CONFLICT` (the branch
    /// moved), `GITHUB_VALIDATION` (protected, name taken…), `GITHUB_*`.
    pub fn commit_files(&self, owner: &str, name: &str, commit: &FileCommit) -> Result<String, AppError> {
        #[derive(Deserialize, Default)]
        struct Tree {
            #[serde(default)]
            sha: String,
        }
        #[derive(Deserialize)]
        struct Parent {
            #[serde(default)]
            tree: Tree,
        }
        commit.validate()?;
        let git = format!("{}/git", repo_path(owner, name)?);
        let (parent, _): (Parent, _) = self.get(
            crate::client::Priority::User,
            &format!("{git}/commits/{}", commit.parent),
            crate::client::TTL_REPOSITORY,
            false,
        )?;
        let mut entries = Vec::new();
        for change in &commit.changes {
            match change {
                FileChange::Write {
                    path,
                    content,
                    executable,
                } => {
                    let blob = self.create_object(
                        &format!("{git}/blobs"),
                        &json!({ "content": wire::to_base64(content), "encoding": "base64" }),
                    )?;
                    entries.push(entry(path, *executable, Some(&blob)));
                }
                FileChange::Move {
                    from,
                    to,
                    blob,
                    executable,
                } => {
                    entries.push(entry(from, *executable, None));
                    entries.push(entry(to, *executable, Some(blob)));
                }
                FileChange::Delete { path } => entries.push(entry(path, false, None)),
            }
        }
        let tree = self.create_object(
            &format!("{git}/trees"),
            &json!({ "base_tree": valid_sha(&parent.tree.sha)?, "tree": entries }),
        )?;
        let (title, body) = (commit.title.trim(), commit.body.trim());
        let message = if body.is_empty() {
            title.to_string()
        } else {
            format!("{title}\n\n{body}")
        };
        let sha = self.create_object(
            &format!("{git}/commits"),
            &json!({ "message": message, "tree": tree, "parents": [commit.parent] }),
        )?;
        if let Some(new) = &commit.new_branch {
            let body = json!({ "ref": format!("refs/heads/{new}"), "sha": sha });
            self.write::<Value>("POST", &format!("{git}/refs"), Some(&body))?;
        } else {
            let segments: Vec<String> = commit.branch.split('/').map(wire::path_segment).collect();
            let path = format!("{git}/refs/heads/{}", segments.join("/"));
            self.write::<Value>("PATCH", &path, Some(&json!({ "sha": sha, "force": false })))
                .map_err(|e| {
                    let moved = e.code() == ErrorCode::GitHubValidation
                        && e.params()
                            .get("message")
                            .is_some_and(|m| m.to_lowercase().contains("fast forward"));
                    if moved {
                        AppError::new(ErrorCode::Conflict).with_cause(e)
                    } else {
                        e
                    }
                })?;
        }
        Ok(sha)
    }
}
