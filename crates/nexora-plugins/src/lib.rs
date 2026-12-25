//! Extensions: what they declare ([`Manifest`]), what they may do
//! ([`Permission`]), and which are on ([`Registry`]).
//!
//! The modules delivered with the application (GitHub, tasks, notes…) are
//! declared with the same manifests as any extension: turning one off
//! removes all that it adds. No code of a third party is run.

pub mod manifest;
pub mod permission;
pub mod registry;

pub use manifest::{API_VERSION, Activation, Contributes, Invalid, Manifest, Point};
pub use permission::{Permission, UnknownPermission};
pub use registry::{Extension, JournalEntry, Origin, Registry, State, internal};
