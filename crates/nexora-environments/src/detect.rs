//! The tools of the catalog found in `PATH`: every installation, the active
//! one first, and the version of the active one. Version commands run in
//! parallel, a few at once, each with its timeout. Nothing of a project is
//! ever run (`./gradlew`, `./mvnw`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use nexora_process::{Cmd, Encoding, Runner};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::catalog::{Category, TOOLS, Tool};

/// Version commands running at once.
pub const PARALLEL: usize = 4;

/// What was found of a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Found, and it gave its version.
    Installed,
    /// Not in `PATH`.
    Missing,
    /// Only the alias of the Microsoft Store: it opens the Store.
    StoreAlias,
    /// Found, but its version could not be read.
    Failed,
}

/// A program found in `PATH`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    /// Where it is.
    pub path: PathBuf,
    /// An alias of the Microsoft Store, not a real installation.
    pub store_alias: bool,
}

/// What is known of a tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    /// Identifier in the catalog.
    pub id: String,
    /// What was found.
    pub state: State,
    /// Version of the active installation.
    pub version: Option<String>,
    /// Every installation, the one `PATH` runs first.
    pub installs: Vec<Install>,
    /// Why the version could not be read.
    pub error: Option<String>,
    /// When it was read (milliseconds since 1970).
    pub checked_at: i64,
}

impl Detected {
    /// The installation `PATH` runs.
    #[must_use]
    pub fn active(&self) -> Option<&Install> {
        self.installs.iter().find(|i| !i.store_alias)
    }

    /// Its category in the catalog.
    #[must_use]
    pub fn category(&self) -> Option<Category> {
        crate::catalog::tool(&self.id).map(|t| t.category)
    }
}

/// Extensions run without a shell, then those run through `cmd.exe`.
const DIRECT: &[&str] = &["exe", "com"];
const SCRIPTS: &[&str] = &["cmd", "bat"];

/// An alias of the Microsoft Store: an empty file in `WindowsApps`, which
/// opens the Store instead of running a program.
fn is_store_alias(path: &Path) -> bool {
    let in_apps = path
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"));
    in_apps && std::fs::metadata(path).map_or(true, |m| m.len() == 0)
}

/// Every installation of `programs` in the folders of `path_var`, in the
/// order `PATH` runs them.
#[must_use]
pub fn installs(programs: &[&str], path_var: &str) -> Vec<Install> {
    let mut found: Vec<Install> = Vec::new();
    for dir in std::env::split_paths(path_var).filter(|d| d.is_absolute()) {
        for program in programs {
            let names: Vec<String> = if cfg!(windows) {
                DIRECT
                    .iter()
                    .chain(SCRIPTS)
                    .map(|e| format!("{program}.{e}"))
                    .collect()
            } else {
                vec![(*program).to_string()]
            };
            for name in names {
                let path = dir.join(&name);
                if path.is_file() && !found.iter().any(|f| f.path == path) {
                    found.push(Install {
                        store_alias: is_store_alias(&path),
                        path,
                    });
                    // One per folder and program: the first extension wins.
                    break;
                }
            }
        }
    }
    found
}

/// The version in what a program printed.
#[must_use]
pub fn version_in(pattern: &str, stdout: &str, stderr: &str) -> Option<String> {
    let regex = Regex::new(pattern).ok()?;
    [stdout, stderr]
        .iter()
        .find_map(|text| regex.captures(text)?.get(1).map(|m| m.as_str().to_string()))
}

/// The command that prints the version of `install`: a script (`npm.cmd`)
/// runs through `cmd.exe` with the fixed arguments of the catalog.
fn command(tool: &Tool, install: &Install) -> Cmd {
    let script = install
        .path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SCRIPTS.iter().any(|s| s.eq_ignore_ascii_case(e)));
    let cmd = if script {
        let name = install
            .path
            .file_stem()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Cmd::new("cmd.exe")
            .args(["/d", "/c"])
            .arg(name)
            .args(tool.args.iter().copied())
    } else {
        Cmd::new(install.path.to_string_lossy().into_owned()).args(tool.args.iter().copied())
    };
    let cmd = cmd
        .timeout(tool.timeout())
        .max_output(64 * 1024)
        .category("environments");
    if tool.utf16 {
        cmd.encoding(Encoding::Utf16Le)
    } else {
        cmd
    }
}

/// Finds `tool` in `path_var` and reads the version of its active
/// installation.
#[must_use]
pub fn detect(runner: &Runner, tool: &Tool, path_var: &str, now: i64) -> Detected {
    let installs = installs(tool.programs, path_var);
    let mut detected = Detected {
        id: tool.id.to_string(),
        state: State::Missing,
        version: None,
        installs,
        error: None,
        checked_at: now,
    };
    let Some(active) = detected.active().cloned() else {
        if !detected.installs.is_empty() {
            detected.state = State::StoreAlias;
        }
        return detected;
    };
    match runner.run(command(tool, &active)) {
        Ok(output) => {
            detected.version = version_in(tool.pattern, &output.stdout_text(), &output.stderr_text());
            detected.state = if detected.version.is_some() {
                State::Installed
            } else {
                State::Failed
            };
        }
        // `java -version` and others may end with a code, the version said.
        Err(e) => {
            let version = e
                .output
                .as_ref()
                .and_then(|o| version_in(tool.pattern, &o.stdout_text(), &o.stderr_text()));
            if let Some(version) = version {
                detected.version = Some(version);
                detected.state = State::Installed;
            } else {
                detected.state = State::Failed;
                detected.error = Some(e.error.code().as_str().to_string());
            }
        }
    }
    // The active installation first.
    detected
        .installs
        .sort_by_key(|i| (i.path != active.path, i.store_alias));
    detected
}

/// Every tool of the catalog, [`PARALLEL`] at once.
#[must_use]
pub fn detect_all(runner: &Runner, path_var: &str, now: i64) -> Vec<Detected> {
    runner.set_limit("environments", PARALLEL);
    let found = Mutex::new(Vec::with_capacity(TOOLS.len()));
    std::thread::scope(|scope| {
        for tool in TOOLS {
            let found = &found;
            scope.spawn(move || {
                let detected = detect(runner, tool, path_var, now);
                found
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(detected);
            });
        }
    });
    let mut found = found
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let order = |id: &str| TOOLS.iter().position(|t| t.id == id).unwrap_or(usize::MAX);
    found.sort_by_key(|d| order(&d.id));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_where_tools_print_them() {
        let t = |id| crate::catalog::tool(id).unwrap().pattern;
        assert_eq!(
            version_in(t("node"), "v20.11.1\n", "").as_deref(),
            Some("20.11.1")
        );
        assert_eq!(
            version_in(t("go"), "go version go1.22.3 windows/amd64", "").as_deref(),
            Some("1.22.3")
        );
        let java = "openjdk version \"17.0.10\" 2024-01-16\nOpenJDK Runtime";
        assert_eq!(version_in(t("java"), "", java).as_deref(), Some("17.0.10"));
        assert_eq!(
            version_in(t("java"), "", "java version \"21\"").as_deref(),
            Some("21")
        );
        assert_eq!(
            version_in(t("mvn"), "Apache Maven 3.9.6 (bc0240f)", "").as_deref(),
            Some("3.9.6")
        );
        assert_eq!(
            version_in(t("git"), "git version 2.45.1.windows.1", "").as_deref(),
            Some("2.45.1")
        );
        assert_eq!(version_in(t("python"), "", "nothing"), None);
    }

    #[test]
    fn every_installation_is_found_the_first_in_path_first() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, apps) = (
            dir.path().join("a"),
            dir.path().join("b"),
            dir.path().join("WindowsApps"),
        );
        for d in [&a, &b, &apps] {
            std::fs::create_dir_all(d).unwrap();
        }
        let ext = if cfg!(windows) { ".exe" } else { "" };
        std::fs::write(apps.join(format!("python{ext}")), "").unwrap();
        std::fs::write(b.join(format!("python{ext}")), "x").unwrap();
        std::fs::write(a.join(format!("python3{ext}")), "x").unwrap();
        if cfg!(windows) {
            std::fs::write(b.join("npm.cmd"), "@echo 10.2.0").unwrap();
        }
        let path = std::env::join_paths([&apps, &a, &b, &PathBuf::from("relative")]).unwrap();
        let path = path.to_string_lossy();
        let found = installs(&["python", "python3"], &path);
        assert_eq!(found.len(), 3);
        assert!(found[0].store_alias && !found[1].store_alias);
        assert_eq!(found[1].path, a.join(format!("python3{ext}")));
        if cfg!(windows) {
            assert_eq!(installs(&["npm"], &path)[0].path, b.join("npm.cmd"));
        }
        // Only the alias: not installed.
        let alias_only = std::env::join_paths([&apps]).unwrap();
        let runner = Runner::new();
        let tool = crate::catalog::tool("python").unwrap();
        let detected = detect(&runner, tool, &alias_only.to_string_lossy(), 1);
        assert_eq!(detected.state, State::StoreAlias);
        let none = detect(&runner, tool, "", 1);
        assert_eq!((none.state, none.installs.len()), (State::Missing, 0));
    }

    #[test]
    fn a_real_tool_gives_its_version() {
        let runner = Runner::new();
        let path = std::env::var("PATH").unwrap_or_default();
        let git = detect(&runner, crate::catalog::tool("git").unwrap(), &path, 1);
        if git.state != State::Missing {
            assert_eq!(git.state, State::Installed, "{git:?}");
            assert!(git.version.is_some());
        }
    }
}
