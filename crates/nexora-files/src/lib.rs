//! The files of a project: the content of its folders, the preview of a
//! file, the names for the search, the changes on the disk, the favourites,
//! and the text of a file opened to be edited, written back only on demand.
//!
//! Every path comes in relative to the project and goes through
//! [`Root`]: links are resolved, and nothing outside the project is read.

mod edit;
mod favorites;
mod list;
mod preview;
mod svg;
mod walk;
mod watch;

pub use edit::{MAX_EDITABLE, MAX_OPENED, Opened, Stamp, encode};
pub use favorites::Favorites;
pub use list::{Entry, Kind, Link, Listing, MAX_ENTRIES, Root, is_heavy, is_program, parent_of};
pub use preview::{Content, Encoding, ImageKind, MAX_IMAGE, MAX_TEXT, Preview};
pub use walk::MAX_WALKED;
pub use watch::{WATCH_DEBOUNCE, Watcher};

#[cfg(test)]
mod tests;
