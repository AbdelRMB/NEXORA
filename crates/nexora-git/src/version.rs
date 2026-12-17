//! Version of the installed git.

use std::fmt;

/// A git version number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// Major number.
    pub major: u32,
    /// Minor number.
    pub minor: u32,
    /// Patch number (0 for a release candidate such as `2.45.rc1`).
    pub patch: u32,
}

/// The oldest supported git: porcelain v2 and `--no-optional-locks` are
/// stable from it.
pub const MIN_VERSION: Version = Version {
    major: 2,
    minor: 30,
    patch: 0,
};

impl Version {
    /// Whether `self` is `other` or newer.
    #[must_use]
    pub fn at_least(self, other: Self) -> bool {
        self >= other
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Reads the output of `git --version`, such as
/// `git version 2.52.0.windows.1` or `git version 2.39.5 (Apple Git-154)`.
#[must_use]
pub fn parse_version(output: &str) -> Option<Version> {
    let rest = output.trim().strip_prefix("git version ")?;
    let rest = rest.split(' ').next().unwrap_or_default();
    let mut parts = rest.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    // "2.45.rc1": the patch is not a number.
    let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some(Version { major, minor, patch })
}
