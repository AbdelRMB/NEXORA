//! The tools NEXORA looks for: how to find them and read their version.
//! Nothing here installs anything.

use std::time::Duration;

/// What a tool is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// A language and its runtime.
    Language,
    /// A package manager.
    Packages,
    /// A build tool.
    Build,
    /// Containers and virtual machines.
    Containers,
    /// Version control.
    Vcs,
}

impl Category {
    /// Its stable name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Packages => "packages",
            Self::Build => "build",
            Self::Containers => "containers",
            Self::Vcs => "vcs",
        }
    }
}

/// A tool and how to read its version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    /// Stable identifier (`node`).
    pub id: &'static str,
    /// Name shown.
    pub name: &'static str,
    /// Programs to look for in `PATH`, in order.
    pub programs: &'static [&'static str],
    /// Arguments that print the version.
    pub args: &'static [&'static str],
    /// Expression whose first group is the version, read in the standard
    /// output then the standard error.
    pub pattern: &'static str,
    /// Where to read how to install it.
    pub docs: &'static str,
    /// What it is for.
    pub category: Category,
    /// Seconds given to the version command.
    pub timeout: u64,
    /// The program prints UTF-16 (`wsl.exe`).
    pub utf16: bool,
}

impl Tool {
    /// Time given to the version command.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout)
    }
}

/// Default time of a version command.
pub const TIMEOUT: u64 = 5;
/// Time of slow tools (Gradle, Docker).
pub const SLOW: u64 = 20;

const SEMVER: &str = r"(\d+\.\d+(?:\.\d+)?)";

macro_rules! tool {
    ($id:literal, $name:literal, [$($p:literal),+], [$($a:literal),*], $pattern:expr, $docs:literal, $cat:ident) => {
        tool!($id, $name, [$($p),+], [$($a),*], $pattern, $docs, $cat, TIMEOUT, false)
    };
    ($id:literal, $name:literal, [$($p:literal),+], [$($a:literal),*], $pattern:expr, $docs:literal, $cat:ident, $timeout:expr, $utf16:expr) => {
        Tool {
            id: $id,
            name: $name,
            programs: &[$($p),+],
            args: &[$($a),*],
            pattern: $pattern,
            docs: $docs,
            category: Category::$cat,
            timeout: $timeout,
            utf16: $utf16,
        }
    };
}

/// Every tool looked for.
pub const TOOLS: &[Tool] = &[
    tool!(
        "node",
        "Node.js",
        ["node"],
        ["--version"],
        SEMVER,
        "https://nodejs.org/en/download",
        Language
    ),
    tool!(
        "npm",
        "npm",
        ["npm"],
        ["--version"],
        SEMVER,
        "https://docs.npmjs.com/downloading-and-installing-node-js-and-npm",
        Packages
    ),
    tool!(
        "pnpm",
        "pnpm",
        ["pnpm"],
        ["--version"],
        SEMVER,
        "https://pnpm.io/installation",
        Packages
    ),
    tool!(
        "yarn",
        "Yarn",
        ["yarn"],
        ["--version"],
        SEMVER,
        "https://yarnpkg.com/getting-started/install",
        Packages
    ),
    tool!(
        "go",
        "Go",
        ["go"],
        ["version"],
        r"go(\d+\.\d+(?:\.\d+)?)",
        "https://go.dev/doc/install",
        Language
    ),
    tool!(
        "rustc",
        "Rust",
        ["rustc"],
        ["--version"],
        SEMVER,
        "https://www.rust-lang.org/tools/install",
        Language
    ),
    tool!(
        "cargo",
        "Cargo",
        ["cargo"],
        ["--version"],
        SEMVER,
        "https://www.rust-lang.org/tools/install",
        Packages
    ),
    tool!(
        "rustup",
        "rustup",
        ["rustup"],
        ["--version"],
        SEMVER,
        "https://rustup.rs",
        Packages
    ),
    tool!(
        "python",
        "Python",
        ["python", "python3", "py"],
        ["--version"],
        SEMVER,
        "https://www.python.org/downloads/windows/",
        Language
    ),
    tool!(
        "pip",
        "pip",
        ["pip", "pip3"],
        ["--version"],
        SEMVER,
        "https://pip.pypa.io/en/stable/installation/",
        Packages
    ),
    tool!(
        "uv",
        "uv",
        ["uv"],
        ["--version"],
        SEMVER,
        "https://docs.astral.sh/uv/getting-started/installation/",
        Packages
    ),
    tool!(
        "java",
        "Java",
        ["java"],
        ["-version"],
        r#"version "(\d+(?:\.\d+)*)"#,
        "https://adoptium.net",
        Language
    ),
    tool!(
        "mvn",
        "Maven",
        ["mvn"],
        ["-v"],
        r"Apache Maven (\d+\.\d+(?:\.\d+)?)",
        "https://maven.apache.org/install.html",
        Build
    ),
    tool!(
        "gradle",
        "Gradle",
        ["gradle"],
        ["--version"],
        r"Gradle (\d+\.\d+(?:\.\d+)?)",
        "https://gradle.org/install/",
        Build,
        SLOW,
        false
    ),
    tool!(
        "dotnet",
        ".NET",
        ["dotnet"],
        ["--version"],
        SEMVER,
        "https://dotnet.microsoft.com/download",
        Language
    ),
    tool!(
        "docker",
        "Docker",
        ["docker"],
        ["--version"],
        SEMVER,
        "https://docs.docker.com/desktop/setup/install/windows-install/",
        Containers,
        SLOW,
        false
    ),
    tool!(
        "git",
        "Git",
        ["git"],
        ["--version"],
        SEMVER,
        "https://git-scm.com/download/win",
        Vcs
    ),
    tool!(
        "wsl",
        "WSL",
        ["wsl"],
        ["--version"],
        SEMVER,
        "https://learn.microsoft.com/windows/wsl/install",
        Containers,
        TIMEOUT,
        true
    ),
];

/// The tool `id`.
#[must_use]
pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_is_well_formed() {
        let mut ids = std::collections::HashSet::new();
        for t in TOOLS {
            assert!(ids.insert(t.id), "{} twice", t.id);
            assert!(
                !t.programs.is_empty() && t.docs.starts_with("https://"),
                "{}",
                t.id
            );
            let regex = regex::Regex::new(t.pattern).unwrap();
            assert_eq!(regex.captures_len(), 2, "{}: one group", t.id);
        }
        assert_eq!(tool("gradle").unwrap().timeout(), Duration::from_secs(SLOW));
        assert!(tool("nope").is_none());
    }
}
