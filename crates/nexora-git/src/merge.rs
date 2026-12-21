//! Merging a branch into the current one, and what it would do before it
//! is done: the commits that come in, the files they touch and, with Git
//! 2.38 or later, the files that would be in conflict (`git merge-tree`,
//! which writes objects but changes neither the index nor the work tree).

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};
use crate::log::{Commit, LOG_FORMAT, parse_log};
use crate::refs::validate_ref;
use crate::version::Version;

/// `merge-tree --write-tree` exists from this version.
const MERGE_TREE_VERSION: Version = Version {
    major: 2,
    minor: 38,
    patch: 0,
};
/// Most commits listed by a preview.
pub(crate) const MAX_PREVIEW_COMMITS: usize = 100;
/// Most files listed by a preview.
pub const MAX_PREVIEW_FILES: usize = 500;
/// Most bytes read from the list of files.
pub(crate) const MAX_PREVIEW_OUTPUT: usize = 8 << 20;

/// How a branch is merged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MergeMode {
    /// A fast-forward when possible, a merge commit otherwise.
    #[default]
    Merge,
    /// Always a merge commit (`--no-ff`).
    NoFastForward,
    /// The changes are staged as one; the commit is left to the user.
    Squash,
}

/// What merging a branch into the current one would do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergePreview {
    /// Commits of the branch missing from the current one.
    pub incoming: u32,
    /// The newest of them, [`MAX_PREVIEW_COMMITS`] at most.
    pub commits: Vec<Commit>,
    /// Files changed by the branch since the two diverged,
    /// [`MAX_PREVIEW_FILES`] at most.
    pub files: Vec<String>,
    /// More files were changed.
    pub more_files: bool,
    /// Files that would be in conflict; `None` when Git is too old to tell.
    pub conflicts: Option<Vec<String>>,
    /// The current branch only has to move forward.
    pub fast_forward: bool,
}

impl Git {
    /// What merging `branch` into the current branch would do. Nothing is
    /// changed in the repository.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_*`.
    pub fn merge_preview(
        &self,
        dir: &str,
        branch: &str,
        cancel: &CancelToken,
    ) -> Result<MergePreview, AppError> {
        validate_ref(branch)?;
        let range = format!("HEAD..{branch}");
        let c = Command::new(OpKind::Read, Some(dir), &["rev-list", "--count"]).arg(&range);
        let incoming = self.run(&c, cancel)?.stdout_text().trim().parse().unwrap_or(0);
        let c = Command::new(OpKind::Read, Some(dir), &["log", "-z", LOG_FORMAT])
            .arg(format!("--max-count={MAX_PREVIEW_COMMITS}"))
            .arg(&range);
        let commits = parse_log(&self.run(&c, cancel)?.stdout_text()).map_err(AppError::internal)?;
        let c = Command::new(
            OpKind::Read,
            Some(dir),
            &["diff", "--name-only", "-z", "--no-renames"],
        )
        .arg(format!("HEAD...{branch}"))
        .max_output(MAX_PREVIEW_OUTPUT);
        let mut files = names(&self.run(&c, cancel)?.stdout_text());
        let more_files = files.len() > MAX_PREVIEW_FILES;
        files.truncate(MAX_PREVIEW_FILES);
        let c = Command::new(OpKind::Read, Some(dir), &["merge-base", "--is-ancestor", "HEAD"])
            .arg(branch)
            .exit_ok(&[1]);
        let fast_forward = incoming > 0 && self.run(&c, cancel)?.exit_code == 0;
        let conflicts = if incoming == 0 || fast_forward {
            Some(Vec::new())
        } else if self.detect(cancel)?.version.at_least(MERGE_TREE_VERSION) {
            let c = Command::new(
                OpKind::Read,
                Some(dir),
                &[
                    "merge-tree",
                    "--write-tree",
                    "--name-only",
                    "--no-messages",
                    "-z",
                    "HEAD",
                ],
            )
            .arg(branch)
            .exit_ok(&[1]);
            let out = self.run(&c, cancel)?;
            Some(if out.exit_code == 0 {
                Vec::new()
            } else {
                // The tree written comes first, then the files in conflict.
                names(&out.stdout_text()).into_iter().skip(1).collect()
            })
        } else {
            None
        };
        Ok(MergePreview {
            incoming,
            commits,
            files,
            more_files,
            conflicts,
            fast_forward,
        })
    }

    /// Merges a branch into the current one.
    ///
    /// # Errors
    ///
    /// `GIT_REF_INVALID`, `GIT_CONFLICT`, `GIT_*`.
    pub fn merge(
        &self,
        dir: &str,
        branch: &str,
        mode: MergeMode,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        validate_ref(branch)?;
        let args: &[&str] = match mode {
            MergeMode::Merge => &["merge", "--no-edit"],
            MergeMode::NoFastForward => &["merge", "--no-edit", "--no-ff"],
            MergeMode::Squash => &["merge", "--squash"],
        };
        let c = Command::new(OpKind::Write, Some(dir), args).arg(branch).editor();
        self.write(&c, cancel).map(drop)
    }
}

/// The distinct names of a `-z` list.
pub(crate) fn names(out: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    out.split('\0')
        .filter(|n| !n.is_empty() && seen.insert(n.to_string()))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::names;

    #[test]
    fn a_list_keeps_each_name_once() {
        assert_eq!(names("a.txt\0b.txt\0a.txt\0\0"), vec!["a.txt", "b.txt"]);
        assert_eq!(names(""), Vec::<String>::new());
    }
}
