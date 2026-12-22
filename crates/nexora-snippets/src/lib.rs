//! Pieces of code to use again: a language (guessed from the code), a
//! category, tags, how often each is used, and files to share them.

pub mod exchange;
pub mod language;
pub mod model;
pub mod repository;

pub use exchange::{Duplicates, Imported, Library, Plan};
pub use language::{LANGUAGES, TEXT, detect};
pub use model::{Category, Draft, Snippet, Tag};
pub use repository::{MAX_CODE, Repository};

#[cfg(test)]
mod tests;
