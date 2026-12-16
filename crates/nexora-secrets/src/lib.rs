//! Secrets: the [`Secret`] type, which never prints its value, the [`Store`]
//! kept in the system vault, and [`redact`], which masks known secret
//! patterns in any text written to the logs.
//!
//! Secrets live only in the system vault: never in the database, the logs,
//! the events nor the interface state.

mod redact;
mod store;

pub use redact::redact;
pub use store::{Backend, BackendError, INDEX_REF, MAX_SIZE, Memory, SERVICE_NAME, Store};

use std::fmt;

/// The text shown instead of a secret.
pub const MASKED: &str = "***";

/// A secret value. `Debug` and `Display` print `***`: only
/// [`Secret::reveal`] gives the value, at the point where it is used.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value, for the single call that needs it.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// Whether the secret is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MASKED)
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MASKED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_prints() {
        let token = "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123";
        let secret = Secret::new(token);
        for shown in [
            format!("{secret}"),
            format!("{secret:?}"),
            format!("{:?}", Some(&secret)),
        ] {
            assert!(!shown.contains("ghp_"), "{shown}");
        }
        assert_eq!(secret.reveal(), token);
    }
}
