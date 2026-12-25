//! Diffs of changed files and of commits.

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};
use crate::log::is_hash;
use crate::ops::invalid;
use crate::patch::{FileDiff, FileStatus, parse_patch};
use crate::paths::{check_relative, repo_file};
use crate::safety::likely_secret;
use crate::stash::MAX_DIFF;

/// Patch size above which a diff is only read on demand.
pub const LARGE_DIFF: usize = 1 << 20;

/// Most bytes of a file version read for a preview (images).
pub const MAX_FILE_VERSION: usize = 10 << 20;

/// The two versions of a changed file: before and after; `None` when
/// missing or too large.
pub type Versions = (Option<Vec<u8>>, Option<Vec<u8>>);

/// Which side of a changed file to compare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DiffSide {
    /// The working tree with the index.
    #[default]
    Unstaged,
    /// The index with `HEAD`.
    Staged,
    /// An untracked file with nothing.
    Untracked,
}

/// The diff of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DiffOptions {
    /// Path relative to the repository.
    pub path: String,
    /// Which side.
    pub side: DiffSide,
    /// Ignores changes of white space.
    pub ignore_whitespace: bool,
    /// Reads a diff larger than [`LARGE_DIFF`].
    pub full: bool,
}

/// The diff of a file, or the reason it is not shown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// The file; without hunks when `too_large`.
    pub file: FileDiff,
    /// The patch exceeds [`LARGE_DIFF`] and `full` was not asked.
    pub too_large: bool,
    /// Size of the patch, in bytes.
    pub size: usize,
}

pub(crate) const DIFF_ARGS: &[&str] = &[
    "diff",
    "--patch",
    "--no-color",
    "--no-ext-diff",
    "-M",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// The empty side of an untracked file.
const NULL_FILE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

fn plain(path: &str) -> FileDiff {
    FileDiff {
        path: path.to_string(),
        old_path: path.to_string(),
        ..FileDiff::default()
    }
}

impl Git {
    /// The command that prints the diff of one changed file.
    pub(crate) fn diff_command(dir: &str, o: &DiffOptions) -> Command {
        let mut c = Command::new(OpKind::Read, Some(dir), DIFF_ARGS);
        if o.ignore_whitespace {
            c = c.arg("--ignore-all-space");
        }
        let rel = o.path.replace('\\', "/");
        match o.side {
            // "git diff --no-index" exits with 1 when the files differ.
            DiffSide::Untracked => c.arg("--no-index").exit_ok(&[1]).paths(&[NULL_FILE, &rel]),
            DiffSide::Staged => c.arg("--cached").paths(&[&o.path]),
            DiffSide::Unstaged => c.paths(&[&o.path]),
        }
    }

    /// Reads the diff of one changed file.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, and the `GIT_*` codes.
    pub fn file_diff(&self, dir: &str, o: &DiffOptions, cancel: &CancelToken) -> Result<Diff, AppError> {
        check_relative(&o.path)?;
        let c = Self::diff_command(dir, o).max_output(MAX_DIFF);
        let text = self.run(&c, cancel)?.stdout_text();
        let mut d = Diff {
            size: text.len(),
            ..Diff::default()
        };
        if d.size > LARGE_DIFF && !o.full {
            d.too_large = true;
            d.file = plain(&o.path);
            return Ok(d);
        }
        d.file = parse_patch(&text)
            .into_iter()
            .next()
            .unwrap_or_else(|| plain(&o.path));
        if o.side == DiffSide::Untracked {
            d.file.status = FileStatus::Added;
            d.file.path.clone_from(&o.path);
            d.file.old_path.clone_from(&o.path);
        }
        Ok(d)
    }

    /// Reads the patch of everything staged (`git diff --cached`), as the
    /// next commit would record it, without the files that may hold
    /// credentials ([`likely_secret`]).
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes.
    pub fn staged_patch(&self, dir: &str, cancel: &CancelToken) -> Result<String, AppError> {
        let c = Command::new(OpKind::Read, Some(dir), DIFF_ARGS)
            .max_output(MAX_DIFF)
            .arg("--cached");
        Ok(without_secret_files(&self.run(&c, cancel)?.stdout_text()))
    }

    /// Reads the patch of a commit, compared with its first parent, without
    /// the files that may hold credentials ([`likely_secret`]).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`commit`), and the `GIT_*` codes.
    pub fn commit_patch(&self, dir: &str, hash: &str, cancel: &CancelToken) -> Result<String, AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let text = self.run(&show_patch(dir, hash), cancel)?.stdout_text();
        Ok(without_secret_files(&text))
    }

    /// Reads the files changed by a commit, compared with its first
    /// parent. Large patches keep their file list without hunks (`true`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`commit`), and the `GIT_*` codes.
    pub fn commit_diff(
        &self,
        dir: &str,
        hash: &str,
        cancel: &CancelToken,
    ) -> Result<(Vec<FileDiff>, bool), AppError> {
        if !is_hash(hash) {
            return Err(invalid("commit"));
        }
        let c = show_patch(dir, hash);
        let text = self.run(&c, cancel)?.stdout_text();
        let mut files = parse_patch(&text);
        let truncated = text.len() > 4 * LARGE_DIFF;
        if truncated {
            for f in &mut files {
                f.hunks.clear();
            }
        }
        Ok((files, truncated))
    }

    /// Reads the two versions of a changed file, for a preview of images:
    /// before (`HEAD`, or the index for an unstaged change) and after (the
    /// index for a staged change, or the working tree). A missing or too
    /// large side is `None`.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`.
    pub fn file_versions(
        &self,
        dir: &str,
        path: &str,
        staged: bool,
        cancel: &CancelToken,
    ) -> Result<Versions, AppError> {
        check_relative(path)?;
        let rel = path.replace('\\', "/");
        if staged {
            return Ok((
                self.blob(dir, &format!("HEAD:{rel}"), cancel),
                self.blob(dir, &format!(":{rel}"), cancel),
            ));
        }
        let before = self.blob(dir, &format!(":{rel}"), cancel);
        let after = repo_file(dir, path).ok().and_then(|full| {
            let meta = std::fs::metadata(&full).ok()?;
            if meta.len() > MAX_FILE_VERSION as u64 {
                return None;
            }
            std::fs::read(full).ok()
        });
        Ok((before, after))
    }

    /// Reads the object named by `rev:path` (`:path` for the index).
    pub(crate) fn blob(&self, dir: &str, spec: &str, cancel: &CancelToken) -> Option<Vec<u8>> {
        let c = Command::new(OpKind::Read, Some(dir), &["cat-file", "blob"])
            .arg(spec)
            .raw()
            .max_output(MAX_FILE_VERSION);
        self.run(&c, cancel).ok().map(|o| o.stdout)
    }
}

/// Shows the patch of the commit `hash`, a checked hash.
fn show_patch(dir: &str, hash: &str) -> Command {
    Command::new(
        OpKind::Read,
        Some(dir),
        &[
            "show",
            "--format=",
            "--patch",
            "--no-color",
            "--no-ext-diff",
            "-M",
            "-m",
            "--first-parent",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ],
    )
    .arg(hash)
    .max_output(MAX_DIFF)
}

/// `patch` without the sections of the files that may hold credentials.
#[must_use]
pub fn without_secret_files(patch: &str) -> String {
    let mut out = String::with_capacity(patch.len());
    let mut keep = true;
    for line in patch.split_inclusive('\n') {
        if let Some(header) = line.strip_prefix("diff --git ") {
            let header = header.trim_end();
            keep = !header.split(" b/").any(|p| likely_secret(p.trim_matches('"')));
        }
        if keep {
            out.push_str(line);
        }
    }
    out
}
