//! Notes in Markdown: global or of a project, in folders, with links
//! between them (`[[Title]]`), revisions and a trash.

pub mod exchange;
pub mod folders;
pub mod links;
pub mod model;
pub mod portable;
pub mod repository;

pub use folders::Folder;
pub use links::Link;
pub use model::{Backlink, Change, NewNote, Note, Revision, Saved, Tag, Target};
pub use repository::{MAX_BODY, REVISIONS, Repository, TRASH_DAYS};

#[cfg(test)]
mod tests;
