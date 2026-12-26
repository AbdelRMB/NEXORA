//! The other folders of a repository: its worktrees, and the submodules
//! it uses.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, CancelToken, ErrorCode, pathguard};

use crate::Progress;
use crate::desktop::new_folder;
use crate::exec::{Command, Git, OpKind};
use crate::paths::{check_relative, repo_file};
use crate::refs::validate_ref;
use crate::version::Version;

/// Submodules read at most.
const MAX_SUBMODULES: usize = 256;
/// The first version of git that refuses, by itself, a submodule cloned
/// from a local path.
const SAFE_SUBMODULES: Version = Version {
    major: 2,
    minor: 38,
    patch: 1,
};

/// A folder where a branch of the repository is checked out.
#[allow(clippy::struct_excessive_bools, reason = "independent facts git reports")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    /// Its folder.
    pub path: PathBuf,
    /// The commit checked out; empty for a bare repository.
    pub commit: String,
    /// The branch checked out; `None` when the commit alone is.
    pub branch: Option<String>,
    /// The folder the repository was made in: it cannot be removed.
    pub main: bool,
    /// The folder of the project asked for.
    pub current: bool,
    /// Protected against its removal.
    pub locked: bool,
    /// Its folder is not there any more.
    pub missing: bool,
}

/// Reads the output of `worktree list --porcelain`. The first is the main
/// one.
#[must_use]
pub fn parse_worktrees(out: &str) -> Vec<Worktree> {
    let mut list: Vec<Worktree> = Vec::new();
    for line in out.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            list.push(Worktree {
                path: pathguard::clean(value).unwrap_or_else(|_| PathBuf::from(value)),
                main: list.is_empty(),
                ..Worktree::default()
            });
            continue;
        }
        let Some(tree) = list.last_mut() else { continue };
        match key {
            "HEAD" => tree.commit = value.to_string(),
            "branch" => tree.branch = Some(value.trim_start_matches("refs/heads/").to_string()),
            "locked" => tree.locked = true,
            _ => {}
        }
    }
    list
}

/// How a submodule stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmoduleState {
    /// Never downloaded.
    Missing,
    /// On the commit the repository asks for.
    UpToDate,
    /// On another commit.
    Moved,
}

/// A repository used inside another one, at a precise commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmoduleRef {
    /// Its folder, relative to the repository, with `/`.
    pub path: String,
    /// The commit the repository asks for.
    pub commit: String,
    /// Where it is downloaded from, without credentials; empty when it is
    /// not declared.
    pub url: String,
    /// How it stands.
    pub state: SubmoduleState,
}

/// Reads the output of `ls-files --stage -z`: the path and the commit of
/// each submodule.
fn parse_links(out: &str) -> Vec<(String, String)> {
    let mut links: Vec<(String, String)> = out
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let commit = meta.strip_prefix("160000 ")?.split(' ').next()?;
            Some((path.to_string(), commit.to_string()))
        })
        .collect();
    // One in conflict is listed once per side.
    links.dedup_by(|a, b| a.0 == b.0);
    links.truncate(MAX_SUBMODULES);
    links
}

impl Git {
    /// The worktrees of the repository at `dir`, the main one first.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn worktrees(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<Worktree>, AppError> {
        let c = Command::new(OpKind::Read, Some(dir), &["worktree", "list", "--porcelain"]);
        let mut list = parse_worktrees(&self.run(&c, cancel)?.stdout_text());
        let here = pathguard::clean(dir)?;
        for tree in &mut list {
            tree.current = same_folder(&tree.path, &here);
            tree.missing = !tree.path.is_dir();
        }
        Ok(list)
    }

    /// Checks `branch` out in the new folder `parent/name` and returns it.
    /// With `create`, the branch is made first, from the current commit.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `INVALID_ARGUMENT`, `PATH_*`, `CONFLICT` (the
    /// folder exists), `GIT_BRANCH_EXISTS`, `GIT_*`.
    pub fn add_worktree(
        &self,
        dir: &str,
        (parent, name): (&str, &str),
        branch: &str,
        create: bool,
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<PathBuf, AppError> {
        validate_ref(branch)?;
        if create && self.branch_exists(dir, branch, cancel)? {
            return Err(AppError::new(ErrorCode::GitBranchExists).param("branch", branch));
        }
        let folder = new_folder(parent, name)?;
        // As long as a download: every file of the branch is written.
        let mut c = Command::new(OpKind::Network, Some(dir), &["worktree", "add"]).progress(progress);
        if create {
            c = c.arg("-b").arg(branch);
        }
        c = c.arg("--").arg(folder.to_string_lossy());
        if !create {
            c = c.arg(branch);
        }
        self.write(&c, cancel)?;
        Ok(folder)
    }

    /// Moves the folder of a worktree to the recycle bin, then has the
    /// repository forget it; one already gone is only forgotten. Its branch
    /// stays.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (not a worktree of this repository, the main one,
    /// the one of the project, or a locked one), `GIT_DIRTY` (it has
    /// changes), `PATH_*`, `GIT_*`.
    pub fn remove_worktree(&self, dir: &str, path: &Path, cancel: &CancelToken) -> Result<(), AppError> {
        let refused = || AppError::new(ErrorCode::InvalidArgument).param("field", "worktree");
        let tree = self
            .worktrees(dir, cancel)?
            .into_iter()
            .find(|t| same_folder(&t.path, path))
            .ok_or_else(refused)?;
        if tree.main || tree.current || tree.locked {
            return Err(refused());
        }
        let folder = tree.path.to_string_lossy().into_owned();
        if !tree.missing {
            if !self.status(&folder, cancel)?.entries.is_empty() {
                return Err(AppError::new(ErrorCode::GitDirty));
            }
            (self.trash)(&tree.path)?;
        }
        let c = Command::new(OpKind::Write, Some(dir), &["worktree", "remove", "--"]).arg(folder);
        self.write(&c, cancel).map(drop)
    }

    /// The submodules of the repository at `dir`, at most
    /// [`MAX_SUBMODULES`].
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn submodules(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<SubmoduleRef>, AppError> {
        let root = pathguard::clean(dir)?;
        if !root.join(".gitmodules").is_file() {
            return Ok(Vec::new());
        }
        let c = Command::new(OpKind::Read, Some(dir), &["ls-files", "--stage", "-z"]).max_output(64 << 20);
        let links = parse_links(&self.run(&c, cancel)?.stdout_text());
        let declared = std::fs::read(root.join(".gitmodules"))
            .ok()
            .filter(|d| d.len() <= crate::config::MAX_SIZE)
            .and_then(|d| crate::config::parse(&d).ok());
        let url = |path: &str| {
            let cfg = declared.as_ref()?;
            let name = cfg
                .subsections("submodule")
                .into_iter()
                .find(|n| cfg.get("submodule", n, "path") == Some(path))?;
            cfg.get("submodule", &name, "url").map(crate::redact)
        };
        links
            .into_iter()
            .map(|(path, commit)| {
                Ok(SubmoduleRef {
                    url: url(&path).unwrap_or_default(),
                    state: self.submodule_state(&root, &path, &commit, cancel)?,
                    path,
                    commit,
                })
            })
            .collect()
    }

    fn submodule_state(
        &self,
        root: &Path,
        path: &str,
        commit: &str,
        cancel: &CancelToken,
    ) -> Result<SubmoduleState, AppError> {
        // Without its own `.git`, git would answer for the repository around.
        let Some(folder) = repo_file(&root.to_string_lossy(), path)
            .ok()
            .filter(|f| f.join(".git").exists())
        else {
            return Ok(SubmoduleState::Missing);
        };
        let c = Command::new(
            OpKind::Read,
            Some(&folder.to_string_lossy()),
            &["rev-parse", "--verify", "--quiet", "HEAD"],
        )
        .exit_ok(&[1]);
        Ok(if self.run(&c, cancel)?.stdout_text().trim() == commit {
            SubmoduleState::UpToDate
        } else {
            SubmoduleState::Moved
        })
    }

    /// Downloads the submodules at `paths` (all when empty) and those they
    /// use, and puts each on the commit its repository asks for. Changed
    /// files are never overwritten: git refuses then.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `GIT_*`.
    pub fn update_submodules(
        &self,
        dir: &str,
        paths: &[String],
        progress: Option<&Progress>,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        paths.iter().try_for_each(|p| check_relative(p))?;
        // `--checkout`: a configuration may ask for a command instead.
        let mut args = vec![
            "submodule",
            "update",
            "--init",
            "--recursive",
            "--checkout",
            "--progress",
        ];
        if !self.detect(cancel)?.version.at_least(SAFE_SUBMODULES) {
            args.splice(0..0, ["-c", "protocol.file.allow=user"]);
        }
        let c = Command::new(OpKind::Network, Some(dir), &args)
            .progress(progress)
            .paths(paths);
        self.write(&c, cancel).map(drop)
    }
}

/// The same folder (Windows ignores the case).
fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// [`same`], also when one path holds a short name (`RUNNER~1`) and Git
/// gives the long one.
fn same_folder(a: &Path, b: &Path) -> bool {
    use nexora_platform::files::identify;
    same(a, b) || matches!((identify(a), identify(b)), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgit::{Repo, never, real_git};

    #[test]
    fn worktrees_are_read() {
        let list = parse_worktrees(
            "worktree C:/code/app\nHEAD aaa\nbranch refs/heads/main\n\n\
             worktree C:/code/app fix\nHEAD bbb\nbranch refs/heads/fix/one\nlocked usb stick\n\n\
             worktree C:/code/old\nHEAD ccc\ndetached\nprunable gone\n",
        );
        assert_eq!(list.len(), 3);
        assert!(list[0].main && !list[1].main);
        assert_eq!(list[1].path, PathBuf::from(r"C:\code\app fix"));
        assert_eq!(list[1].branch.as_deref(), Some("fix/one"));
        assert!(list[1].locked && !list[0].locked);
        assert_eq!(
            (list[2].branch.as_deref(), list[2].commit.as_str()),
            (None, "ccc")
        );
    }

    #[test]
    fn only_links_to_other_repositories_are_submodules() {
        let out =
            "100644 111 0\tREADME.md\x00160000 222 0\tlib/one two\x00160000 333 2\tx\x00160000 444 3\tx\x00";
        assert_eq!(
            parse_links(out),
            vec![
                ("lib/one two".to_string(), "222".to_string()),
                ("x".to_string(), "333".to_string())
            ]
        );
    }

    #[test]
    fn a_worktree_is_added_then_removed() {
        let Some(mut git) = real_git().and_then(std::sync::Arc::into_inner) else {
            return;
        };
        git.trash = |p| std::fs::remove_dir_all(p).map_err(|e| nexora_platform::files::path_error(e, p));
        let repo = Repo::new();
        repo.commit("first", &[("a.txt", "a")]);
        let parent = tempfile::tempdir().unwrap();
        let place = parent.path().to_string_lossy().into_owned();
        let add = |name: &str, branch: &str, create: bool| {
            git.add_worktree(&repo.dir, (&place, name), branch, create, None, &never())
        };
        let made = add("fix", "fix", true).unwrap();
        assert!(made.join("a.txt").is_file());
        assert_eq!(add("fix", "other", true).unwrap_err().code(), ErrorCode::Conflict);
        assert_eq!(
            add("again", "fix", true).unwrap_err().code(),
            ErrorCode::GitBranchExists
        );
        // A branch is checked out in one folder at a time.
        assert!(add("twice", "fix", false).is_err());

        let list = git.worktrees(&repo.dir, &never()).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].current && list[0].main && !list[1].missing);
        let remove = |p: &Path| git.remove_worktree(&repo.dir, p, &never());
        assert_eq!(
            remove(&list[0].path).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            remove(parent.path()).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );

        std::fs::write(made.join("new.txt"), "x").unwrap();
        assert_eq!(remove(&list[1].path).unwrap_err().code(), ErrorCode::GitDirty);
        assert!(made.join("new.txt").is_file());
        std::fs::remove_file(made.join("new.txt")).unwrap();
        remove(&list[1].path).unwrap();
        assert!(!made.exists());
        assert_eq!(git.worktrees(&repo.dir, &never()).unwrap().len(), 1);

        // Its branch stays; a folder deleted elsewhere is only forgotten.
        let made = add("fix", "fix", false).unwrap();
        std::fs::remove_dir_all(&made).unwrap();
        assert!(git.worktrees(&repo.dir, &never()).unwrap()[1].missing);
        // The path Git knows: the temporary folder may have a short name.
        let gone = git.worktrees(&repo.dir, &never()).unwrap().remove(1).path;
        remove(&gone).unwrap();
        assert_eq!(git.worktrees(&repo.dir, &never()).unwrap().len(), 1);
    }

    #[test]
    fn a_submodule_is_downloaded_then_put_back() {
        let Some(mut git) = real_git().and_then(std::sync::Arc::into_inner) else {
            return;
        };
        // A local path stands for the server.
        git.test_env.extend([
            ("GIT_CONFIG_COUNT", "1".to_string()),
            ("GIT_CONFIG_KEY_0", "protocol.file.allow".to_string()),
            ("GIT_CONFIG_VALUE_0", "always".to_string()),
        ]);
        let library = Repo::new();
        library.commit("library", &[("lib.txt", "1")]);
        let source = Repo::new();
        source.git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--",
            &library.dir,
            "lib",
        ]);
        source.git(&["commit", "-m", "with a library"]);
        let place = tempfile::tempdir().unwrap();
        let copy = git
            .clone_checked(
                &source.dir,
                &place.path().to_string_lossy(),
                "copy",
                None,
                &never(),
            )
            .unwrap();
        let dir = copy.to_string_lossy().into_owned();
        let state = || git.submodules(&dir, &never()).unwrap()[0].state;

        assert_eq!(state(), SubmoduleState::Missing);
        assert_eq!(git.submodules(&dir, &never()).unwrap()[0].path, "lib");
        git.update_submodules(&dir, &["lib".into()], None, &never())
            .unwrap();
        assert!(copy.join("lib").join("lib.txt").is_file());
        assert_eq!(state(), SubmoduleState::UpToDate);

        library.commit("more", &[("lib.txt", "2")]);
        let inside = Repo::at(&copy.join("lib").to_string_lossy());
        inside.git(&["pull", "origin", "HEAD"]);
        assert_eq!(state(), SubmoduleState::Moved);
        git.update_submodules(&dir, &[], None, &never()).unwrap();
        assert_eq!(state(), SubmoduleState::UpToDate);
        assert!(
            git.update_submodules(&dir, &["../out".into()], None, &never())
                .is_err()
        );
    }
}
