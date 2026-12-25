//! Pieces of code to use again: a language (guessed from the code), a
//! category, tags, how often each is used, and files to share them.

pub mod exchange;
pub mod language;
pub mod model;
pub mod portable;
pub mod repository;
pub mod variables;

pub use exchange::{Duplicates, Imported, Library, Plan};
pub use language::{LANGUAGES, TEXT, detect};
pub use model::{Category, Draft, Snippet, Tag};
pub use repository::{MAX_CODE, Repository};
pub use variables::{Variable, fill, variables};

#[cfg(test)]
mod tests;
