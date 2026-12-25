//! What an extension may do. Everything is refused unless the manifest asks
//! for it and the user agreed; no permission gives access to everything.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One permission, written `projects:read` or `network:api.example.com`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// Read the list of projects.
    ProjectsRead,
    /// Read the state and the history of repositories.
    GitRead,
    /// Change repositories (stage, commit, push).
    GitWrite,
    /// Read from GitHub with the account of the user.
    GitHubRead,
    /// Write on GitHub with the account of the user.
    GitHubWrite,
    /// Open terminals.
    TerminalCreate,
    /// Send notifications.
    NotificationsSend,
    /// Exchange data with one domain, and no other.
    Network(String),
    /// Keep its own data.
    StorageOwn,
    /// Read the files of the projects.
    FilesReadProject,
}

impl Permission {
    /// The permissions without a parameter.
    pub const FIXED: [Permission; 9] = [
        Permission::ProjectsRead,
        Permission::GitRead,
        Permission::GitWrite,
        Permission::GitHubRead,
        Permission::GitHubWrite,
        Permission::TerminalCreate,
        Permission::NotificationsSend,
        Permission::StorageOwn,
        Permission::FilesReadProject,
    ];

    /// The name of its kind, without the domain of the network.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Permission::ProjectsRead => "projects:read",
            Permission::GitRead => "git:read",
            Permission::GitWrite => "git:write",
            Permission::GitHubRead => "github:read",
            Permission::GitHubWrite => "github:write",
            Permission::TerminalCreate => "terminal:create",
            Permission::NotificationsSend => "notifications:send",
            Permission::Network(_) => "network",
            Permission::StorageOwn => "storage:own",
            Permission::FilesReadProject => "files:read:project",
        }
    }

    /// Whether it lets the extension change something, act in the name of
    /// the user or send data out of the computer.
    #[must_use]
    pub const fn sensitive(&self) -> bool {
        matches!(
            self,
            Permission::GitWrite
                | Permission::GitHubWrite
                | Permission::TerminalCreate
                | Permission::Network(_)
                | Permission::FilesReadProject
        )
    }
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Permission::Network(domain) => write!(f, "network:{domain}"),
            other => f.write_str(other.kind()),
        }
    }
}

/// The text is not a permission of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownPermission;

impl fmt::Display for UnknownPermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown permission")
    }
}

impl std::error::Error for UnknownPermission {}

impl FromStr for Permission {
    type Err = UnknownPermission;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Some(domain) = s.strip_prefix("network:") {
            return if is_domain(domain) {
                Ok(Permission::Network(domain.to_string()))
            } else {
                Err(UnknownPermission)
            };
        }
        Self::FIXED
            .into_iter()
            .find(|p| p.kind() == s)
            .ok_or(UnknownPermission)
    }
}

impl Serialize for Permission {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Permission {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A full domain name in lower case: no wildcard, no address, no port.
fn is_domain(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    s.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        && labels
            .last()
            .is_some_and(|l| l.bytes().any(|b| b.is_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_are_read_and_written() {
        for p in Permission::FIXED {
            assert_eq!(p.to_string().parse(), Ok(p));
        }
        let network: Permission = "network:api.example.com".parse().unwrap();
        assert_eq!(network, Permission::Network("api.example.com".into()));
        assert_eq!(network.to_string(), "network:api.example.com");
        assert!(network.sensitive());
        assert!(!Permission::ProjectsRead.sensitive());
    }

    #[test]
    fn nothing_gives_access_to_everything() {
        for bad in [
            "",
            "*",
            "all",
            "projects:*",
            "Projects:read",
            "network",
            "network:",
            "network:*",
            "network:*.example.com",
            "network:localhost",
            "network:127.0.0.1",
            "network:example.com:80",
            "network:https://example.com",
            "network:-a.com",
            "network:a..com",
            "files:read",
        ] {
            assert_eq!(bad.parse::<Permission>(), Err(UnknownPermission), "{bad}");
        }
    }
}
