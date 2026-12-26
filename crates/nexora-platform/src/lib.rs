//! Windows API wrappers: system and volumes, file attributes and
//! identifiers, background priority, application folders, single instance
//! and the shell. The only crate allowed to use `unsafe`: every block states
//! why it is sound (`// SAFETY:`) and is tested.

// The one place of the workspace where `unsafe` is allowed (ADR-0011).
#![allow(unsafe_code)]

#[cfg(all(windows, feature = "automation"))]
pub mod automation;
#[cfg(windows)]
pub mod autostart;
pub mod credentials;
pub mod env;
pub mod files;
#[cfg(windows)]
pub mod instance;
pub mod keyboard;
pub mod locale;
#[cfg(windows)]
pub mod package;
pub mod paths;
pub mod ports;
pub mod power;
pub mod priority;
pub mod procs;
pub mod pty;
#[cfg(windows)]
pub mod shell;
pub mod system;
#[cfg(windows)]
pub mod toast;
pub mod tree;

#[cfg(windows)]
pub mod junction;

#[cfg(all(windows, test))]
mod pathguard_links;

/// The size of `T` as the `u32` that Windows structures and calls expect.
#[cfg(windows)]
fn size32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}
