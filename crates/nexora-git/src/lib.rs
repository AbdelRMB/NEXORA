//! Git through the command line only: status, diffs, history, branches and
//! daily operations. Configuration files, `HEAD` and remote URLs are read
//! without running `git`, for discovery.

pub mod config;
pub mod remote_url;

#[cfg(test)]
mod tests;
