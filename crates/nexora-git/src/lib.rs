//! Git through the command line only: status, diffs, history, branches and
//! daily operations. Configuration files, `HEAD` and remote URLs are read
//! without running `git`, for discovery.
//!
//! Every command goes through [`Git`]: no shell, separate arguments, user
//! paths after `--` or on the standard input, read literally, reference
//! names validated, an environment where no program may ask for
//! credentials, and the writes of a repository serialised.

mod activity;
mod blame;
mod branch;
pub mod config;
mod conflict;
mod desktop;
mod diff;
mod exec;
mod graph;
mod guard;
mod lock;
mod log;
mod merge;
mod ops;
mod partial;
mod patch;
mod paths;
mod pull;
mod queue;
mod rebase;
mod refresh;
mod refs;
pub mod remote_url;
mod repo;
mod rewrite;
mod safety;
mod stash;
mod status;
mod tags;
mod version;
mod wiki;
mod worktree;

pub use activity::{is_mine, parse_activity};
pub use blame::{BlameRange, parse_blame};
pub use branch::{Branch, parse_branches};
pub use conflict::{Conflict, ConflictBlock, ConflictContent, ConflictKind, ConflictPart, parse_conflicts};
pub use desktop::{
    BranchComparison, MAX_GITIGNORE, ResetMode, ResetPlan, ResetPreview, Side, validate_clone_url,
};
pub use diff::{Diff, DiffOptions, DiffSide, LARGE_DIFF, MAX_FILE_VERSION, Versions, without_secret_files};
pub use exec::{Git, Info, PROCESS_CATEGORY, Progress, redact};
pub use graph::{GraphRow, Lane, graph, kin};
pub use log::{Commit, LogOptions, MAX_LOG_PAGE, MAX_LOG_REFERENCES, is_hash, parse_log};
pub use merge::{MAX_PREVIEW_FILES, MergeMode, MergePreview};
pub use ops::{MAX_MESSAGE, PullStrategy, PushOptions};
pub use partial::{LineAction, LineAt};
pub use patch::{DiffLine, FileDiff, FileStatus, Hunk, LineKind, parse_patch, unquote};
pub use paths::{MAX_PATHS, check_relative, repo_file};
pub use pull::PullCheckout;
pub use queue::{Priority, Queue};
pub use rebase::{MAX_TRIED_COMMITS, OperationStep, RebaseForecast, RebasePreview};
pub use refresh::{
    CONFLICT_DETECTED, ConflictDetected, DEFAULT_REFRESH_CONCURRENCY, STATUS_CHANGED, StatusChanged, Statuses,
};
pub use refs::validate_ref;
pub use repo::{
    GitRemote, Identity, LARGE_GIT_BYTES, LARGE_TRACKED_FILES, Operation, Signing, SigningFormat, Size,
    State, parse_remotes,
};
pub use rewrite::Rewrite;
pub use safety::{LARGE_STAGED_FILE, MAX_BACKUP, Warning, WarningReason, backup, likely_secret};
pub use stash::{MAX_STASHES, Stash, StashOptions, parse_stashes};
pub use status::{
    AheadBehind, Counts, Entry, EntryKind, Head, MalformedOutput, Status, Submodule, UNCHANGED, parse_status,
};
pub use tags::{TagRef, parse_remote_tags, parse_tags};
pub use version::{MIN_VERSION, Version, parse_version};
pub use wiki::{
    MAX_WIKI_PAGE, MAX_WIKI_PAGES, WikiEdit, WikiOutcome, WikiPage, WikiText, wiki_page_named, wiki_url,
};
pub use worktree::{SubmoduleRef, SubmoduleState, Worktree, parse_worktrees};

#[cfg(test)]
mod testgit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_desktop;
#[cfg(test)]
mod tests_exec;
#[cfg(test)]
mod tests_fuzz;
#[cfg(test)]
mod tests_ops;
#[cfg(test)]
mod tests_real;
#[cfg(test)]
mod tests_status;
#[cfg(test)]
mod tests_wiki;
