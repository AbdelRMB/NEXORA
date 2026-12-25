//! GitLab (gitlab.com or a server of a company) and Bitbucket, behind the
//! same words: a repository, the changes proposed to it, its issues and its
//! pipelines. Only reads.
//!
//! A public repository needs no account. For the others, the user connects
//! with an OAuth application of their own: in the browser for GitLab, with
//! the key and the secret of a private consumer for Bitbucket.

mod accounts;
mod bitbucket;
mod forge;
mod gitlab;
mod model;
#[cfg(test)]
mod tests;
mod wire;

pub use accounts::{Account, Approval};
pub use forge::Forges;
pub use model::{
    Change, Comment, Issue, Kind, MAX_BODY, PAGE, Page, Place, Repository, Run, RunState, Stage, Subject,
};
