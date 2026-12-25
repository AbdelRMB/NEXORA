//! Extensions: what they declare ([`Manifest`]), what they may do
//! ([`Permission`]), and which are on ([`Registry`]).
//!
//! The modules delivered with the application (GitHub, tasks, notes…) are
//! declared with the same manifests as any extension: turning one off
//! removes all that it adds.
//!
//! Those the user adds come in a signed file ([`Package`]). Their code runs
//! alone ([`Program`]) and speaks with the application by messages
//! ([`protocol`]), each checked against the permissions.

pub mod installed;
pub mod manifest;
pub mod package;
pub mod permission;
pub mod protocol;
pub mod registry;
pub mod runtime;

pub use installed::Installed;
pub use manifest::{API_VERSION, Activation, Contributes, Invalid, Manifest, Point, Title};
pub use package::{AuthorKey, Package};
pub use permission::{Permission, UnknownPermission};
pub use registry::{Extension, JournalEntry, Origin, Registry, State, internal};
pub use runtime::{Host, Program};
