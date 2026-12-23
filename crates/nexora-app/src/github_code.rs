//! The code of a project's repository as it is on GitHub: branches and
//! tags, files, content, history, blame, and the home page.

use std::path::Path;

use nexora_core::{AppError, ErrorCode};
use nexora_files::Content;
use nexora_github::{
    BlameRange, Contributor, EntryKind, FileChange, FileCommit, FileTree, GitRef, MAX_FILE, NewPull,
    Priority, PullCommit, Readme, Release, Repository,
};

use super::{GitHubService, joined};

/// The branches and tags of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoRefs {
    /// The branch shown first.
    pub default: String,
    /// The branches, the default one first.
    pub branches: Vec<GitRef>,
    /// The tags.
    pub tags: Vec<GitRef>,
    /// The account may commit to the repository.
    pub can_write: bool,
}

/// A commit written on GitHub.
#[derive(Clone, Debug)]
pub struct CodeCommit {
    /// Its branch.
    pub branch: String,
    /// Its hash.
    pub sha: String,
    /// The pull request asked for, or why it could not be opened: the
    /// commit is there in both cases.
    pub pull: Option<Result<u64, String>>,
}

/// Whether the new file `path` can be put in `tree`: neither on another
/// file, nor on a folder, nor below a file. The path freed by a move does
/// not count.
fn is_free(tree: &FileTree, path: &str, freed: Option<&str>) -> bool {
    !tree
        .entries
        .iter()
        .filter(|e| Some(e.path.as_str()) != freed)
        .any(|e| {
            e.path == path
                || (e.kind != EntryKind::Folder
                    && path
                        .strip_prefix(e.path.as_str())
                        .is_some_and(|rest| rest.starts_with('/')))
        })
}

/// What the home page of a repository shows.
#[derive(Clone, Debug, Default)]
pub struct RepoHome {
    /// What GitHub says of it.
    pub repo: Repository,
    /// Its README at the commit shown.
    pub readme: Option<Readme>,
    /// Its languages and their bytes, largest first.
    pub languages: Vec<(String, u64)>,
    /// Its releases, newest first.
    pub releases: Vec<Release>,
    /// Those who committed the most.
    pub contributors: Vec<Contributor>,
}

/// Whether a file is a picture by its name: more of it is then read.
fn is_picture(name: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map_or_default(|(_, ext)| ext.to_lowercase());
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"
    )
}

/// The default branch first, the others in the order given.
fn default_first(branches: &mut [GitRef], default: &str) {
    if let Some(i) = branches.iter().position(|b| b.name == default) {
        branches[..=i].rotate_right(1);
    }
}

impl GitHubService {
    /// The branches and tags of a project's repository on GitHub.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND` (not a GitHub repository), `GITHUB_*`.
    pub fn code_refs(&self, project_id: &str, force: bool) -> Result<RepoRefs, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        std::thread::scope(|s| {
            let branches = s.spawn(|| c.branch_refs(owner, name, force));
            let tags = s.spawn(|| c.tag_refs(owner, name, force).unwrap_or_default());
            let repo = c.repository(Priority::View, owner, name, force)?;
            let can_write = repo.permissions.push && !repo.archived;
            let default = repo.default_branch.unwrap_or_default();
            let mut branches = joined(branches)?;
            default_first(&mut branches, &default);
            Ok(RepoRefs {
                default,
                branches,
                tags: joined(tags),
                can_write,
            })
        })
    }

    /// The home page of a project's repository, with its README in the
    /// commit `sha`. What cannot be read besides the repository itself is
    /// left empty rather than failing the whole.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `GITHUB_*`.
    pub fn code_home(&self, project_id: &str, sha: &str, force: bool) -> Result<RepoHome, AppError> {
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        std::thread::scope(|s| {
            let readme = s.spawn(|| c.readme(owner, name, sha).unwrap_or_default());
            let languages = s.spawn(|| c.languages(owner, name, force).unwrap_or_default());
            let releases = s.spawn(|| c.releases(owner, name, force).unwrap_or_default());
            let contributors = s.spawn(|| c.contributors(owner, name, force).unwrap_or_default());
            Ok(RepoHome {
                repo: c.repository(Priority::View, owner, name, force)?,
                readme: joined(readme),
                languages: joined(languages),
                releases: joined(releases),
                contributors: joined(contributors),
            })
        })
    }

    /// Every file of the commit `sha`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn code_tree(&self, project_id: &str, sha: &str) -> Result<FileTree, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.file_tree(&item.owner, &item.name, sha)
    }

    /// What the file `path` holds, by the hash of its content.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn code_file(&self, project_id: &str, blob: &str, path: &str) -> Result<Content, AppError> {
        let item = self.project(project_id)?;
        let limit = if is_picture(path) {
            nexora_files::MAX_IMAGE
        } else {
            nexora_files::MAX_TEXT
        };
        // One more byte tells whether there is more.
        let (bytes, _) = self
            .inner
            .client
            .file_content(&item.owner, &item.name, blob, limit + 1)?;
        let whole = bytes.len() as u64 <= limit;
        Ok(match nexora_files::content_of(path, bytes) {
            // A picture without its extension, of which only the start came.
            Content::Image { .. } if !whole => Content::TooLarge,
            content => content,
        })
    }

    /// Writes the file whose content is `blob` to `target`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (too large), `PERMISSION_DENIED`, `NOT_FOUND`,
    /// `GITHUB_*`.
    pub fn download_code(&self, project_id: &str, blob: &str, target: &Path) -> Result<(), AppError> {
        let item = self.project(project_id)?;
        let (bytes, cut) = self
            .inner
            .client
            .file_content(&item.owner, &item.name, blob, MAX_FILE)?;
        if cut {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        std::fs::write(target, bytes).map_err(|e| nexora_platform::files::path_error(e, target))
    }

    /// The last commits up to `sha`, of the file `path` when given.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn code_history(
        &self,
        project_id: &str,
        sha: &str,
        path: Option<&str>,
    ) -> Result<Vec<PullCommit>, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.commits(&item.owner, &item.name, sha, path)
    }

    /// Who last changed each line of a file.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `GITHUB_*`.
    pub fn code_blame(&self, project_id: &str, sha: &str, path: &str) -> Result<Vec<BlameRange>, AppError> {
        let item = self.project(project_id)?;
        self.inner.client.blame(&item.owner, &item.name, sha, path)
    }

    /// Writes `commit` on GitHub, if nothing is at `new_path` yet; `pull`:
    /// then opens a pull request from its new branch, with the message of
    /// the commit.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field`: `path` when a file is already
    /// there), `CONFLICT` (the branch moved), `NOT_FOUND`, `GITHUB_*`.
    pub fn commit_code(
        &self,
        project_id: &str,
        commit: &FileCommit,
        new_path: Option<&str>,
        pull: bool,
    ) -> Result<CodeCommit, AppError> {
        commit.validate()?;
        let item = self.project(project_id)?;
        let (owner, name, c) = (&item.owner, &item.name, &self.inner.client);
        let tree = c.file_tree(owner, name, &commit.parent)?;
        let freed = commit.changes.iter().find_map(|change| match change {
            FileChange::Move { from, .. } => Some(from.as_str()),
            FileChange::Delete { path } => Some(path.as_str()),
            FileChange::Write { .. } => None,
        });
        if new_path.is_some_and(|path| !is_free(&tree, path, freed)) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
        }
        let sha = c.commit_files(owner, name, commit)?;
        // The branches kept are those of before.
        if let Err(e) = c.branch_refs(owner, name, true) {
            tracing::debug!(error = %e, "branches not read again");
        }
        let pull = (pull && commit.new_branch.is_some()).then(|| {
            c.create_pull(
                owner,
                name,
                &NewPull {
                    base: commit.branch.clone(),
                    head: commit.target().to_string(),
                    title: commit.title.trim().to_string(),
                    body: commit.body.trim().to_string(),
                    draft: false,
                },
            )
            .map(|p| p.number)
            .map_err(|e| e.to_string())
        });
        Ok(CodeCommit {
            branch: commit.target().to_string(),
            sha,
            pull,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_never_lands_on_another() {
        let entry = |path: &str, kind| nexora_github::TreeEntry {
            path: path.into(),
            kind,
            sha: String::new(),
            size: 0,
            executable: false,
        };
        let tree = FileTree {
            entries: vec![
                entry("src", EntryKind::Folder),
                entry("src/a.rs", EntryKind::File),
                entry("LICENSE", EntryKind::File),
            ],
            truncated: false,
        };
        for (path, free) in [
            ("src/b.rs", true),
            ("src/a.rs", false),
            ("src", false),
            ("LICENSE/x", false),
            ("LICENSES", true),
        ] {
            assert_eq!(is_free(&tree, path, None), free, "{path}");
        }
        assert!(is_free(&tree, "LICENSE/x", Some("LICENSE")), "moved below itself");
    }

    #[test]
    fn the_default_branch_comes_first() {
        let mut list: Vec<GitRef> = ["a", "b", "main", "z"]
            .iter()
            .map(|n| GitRef {
                name: (*n).into(),
                sha: String::new(),
            })
            .collect();
        default_first(&mut list, "main");
        let names: Vec<&str> = list.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["main", "a", "b", "z"]);
        default_first(&mut list, "gone");
        assert_eq!(list[0].name, "main");
    }
}
