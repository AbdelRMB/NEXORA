//! The files of a project, read-only: the content of its folders, the
//! preview of a file, the names for the search, the changes on the disk and
//! the favourites.
//!
//! Every path comes in relative to the project and goes through
//! [`Root`]: links are resolved, and nothing outside the project is read.

mod favorites;
mod list;
mod preview;
mod svg;
mod walk;
mod watch;

pub use favorites::Favorites;
pub use list::{Entry, Kind, Link, Listing, MAX_ENTRIES, Root, is_heavy, is_program, parent_of};
pub use preview::{Content, Encoding, ImageKind, MAX_IMAGE, MAX_TEXT, Preview};
pub use walk::MAX_WALKED;
pub use watch::{WATCH_DEBOUNCE, Watcher};

#[cfg(test)]
mod tests;
