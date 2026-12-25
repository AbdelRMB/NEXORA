//! Automatic updates (ADR-0013): a signed manifest on the owner's server,
//! the NSIS installer downloaded next to it, checked, then run silently.
//!
//! - [`manifest`]: the signed envelope, its checks, and the signing used
//!   by `cargo xtask release`;
//! - [`catalogue`]: the extensions that can be installed;
//! - [`server`]: reading the manifest and downloading an installer;
//! - [`install`]: where this copy is installed, and the update in
//!   progress across a restart.

pub mod catalogue;
pub mod install;
pub mod manifest;
pub mod server;

pub use manifest::{Channel, Installer, Installers, Notes, Release};

/// Address of the update server of this build (`NEXORA_UPDATE_URL` at
/// compile time); `None`: this build never looks for updates.
#[must_use]
pub fn server_url() -> Option<&'static str> {
    match option_env!("NEXORA_UPDATE_URL") {
        Some(url) if !url.trim().is_empty() => Some(url),
        _ => None,
    }
}

/// The public key that signs the updates, embedded at compile time from
/// `build/update-key.pub` (or `NEXORA_UPDATE_PUBLIC_KEY`); `None` when the
/// build has none.
#[must_use]
pub fn public_key() -> Option<manifest::PublicKey> {
    manifest::PublicKey::from_hex(env!("NEXORA_UPDATE_KEY_EMBEDDED")).ok()
}

/// The public key that signs the extensions accepted on the site
/// (`build/extensions-key.pub`). Its secret is on the server: it signs no
/// update.
#[must_use]
pub fn extensions_key() -> Option<manifest::PublicKey> {
    manifest::PublicKey::from_hex(env!("NEXORA_EXTENSIONS_KEY_EMBEDDED")).ok()
}

/// Whether `candidate` is a newer version than `current` (semantic
/// versioning; a pre-release is older than its release).
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (semver::Version::parse(candidate), semver::Version::parse(current)) {
        (Ok(c), Ok(cur)) => c > cur,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
