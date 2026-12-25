//! Language servers: programs that know a language, already on the computer,
//! asked for the problems, the completions and the definitions of the files
//! being edited.
//!
//! A server may run code of the project (build scripts, plugins): it is only
//! started for a project the user trusts, and never taken from the project.
//! Positions count UTF-16 units, as every server does.

mod client;
pub mod servers;
mod service;
#[cfg(test)]
mod tests;
mod types;
mod uri;

pub use client::Refusal;
pub use servers::{Custom, KNOWN, Known};
pub use service::{Changed, MAX_TEXT, Phase, Servers, Status};
pub use types::{
    Action, Changes, Completion, Hint, Location, Place, Problem, Severity, Signature, Sort, Symbol, TextEdit,
    expand,
};
pub use uri::inside;
