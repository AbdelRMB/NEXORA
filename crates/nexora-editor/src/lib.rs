//! The text of a file being edited, without drawing it: its lines, the
//! cursors and the commands of an editor, their history, find and replace,
//! and the format the project asks for (`.editorconfig`).

pub mod buffer;
pub mod config;
pub mod document;
pub mod search;

pub use buffer::{Buffer, Edit, LineEnding, Pos};
pub use config::{Format, format_for};
pub use document::{Comments, Cursor, Document, Indent, Kind};
pub use search::{Finder, Query, QueryError};

#[cfg(test)]
mod tests;
