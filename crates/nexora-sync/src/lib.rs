//! Keeps the data of several computers the same through a folder that
//! something else carries: `OneDrive`, a shared disk, a USB key. NEXORA has
//! no server.
//!
//! Each computer writes one file, that only it writes: everything it knows,
//! with the time of each change. It reads the files of the others, and the
//! last change of each thing wins. The files are encrypted with a key that
//! only the computers have: whoever carries the folder sees their sizes and
//! their dates, nothing else.

mod folder;
mod key;
mod merge;
mod space;
#[cfg(test)]
mod tests;

pub use folder::Device;
pub use key::Key;
pub use merge::{Arrival, Item, Known, Local, Record};
pub use space::{Role, Space, Spaces, Synced};
