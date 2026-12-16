//! Windows API wrappers (volumes, file attributes, priorities, DWM, Shell,
//! single instance, process snapshots). The only crate allowed to use
//! `unsafe`: every block states why it is sound (`// SAFETY:`) and is tested.

// The one place of the workspace where `unsafe` is allowed (ADR-0011).
#![allow(unsafe_code)]

#[cfg(all(windows, test))]
mod junction;

#[cfg(all(windows, test))]
mod pathguard_links;
