//! Git through the command line only: status, diffs, history, branches and
//! daily operations. Configuration files, `HEAD` and remote URLs are read
//! without running `git`, for discovery.
//!
//! Every command goes through [`Git`]: no shell, separate arguments, user
//! paths after `--`, reference names validated, an environment where no
//! program may ask for credentials, and the writes of a repository
//! serialised.

pub mod config;
mod exec;
mod lock;
mod log;
mod queue;
mod refresh;
mod refs;
pub mod remote_url;
mod status;
mod version;

pub use exec::{Git, Info, PROCESS_CATEGORY, redact};
pub use log::{Commit, parse_log};
pub use queue::{Priority, Queue};
pub use refresh::{DEFAULT_REFRESH_CONCURRENCY, STATUS_CHANGED, StatusChanged, Statuses};
pub use refs::validate_ref;
pub use status::{
    AheadBehind, Counts, Entry, EntryKind, Head, MalformedOutput, Status, Submodule, UNCHANGED, parse_status,
};
pub use version::{MIN_VERSION, Version, parse_version};

#[cfg(test)]
mod testgit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_exec;
#[cfg(test)]
mod tests_real;
#[cfg(test)]
mod tests_status;
