//! Commands and profiles proposed from the files of a project. Read only:
//! nothing is created or run without a click and the approval of the user.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::store::Profile;

/// Largest manifest read.
const MAX_MANIFEST: u64 = 512 << 10;

/// Subfolders where a front end or a back end often lives.
const SUBFOLDERS: [&str; 8] = [
    "web", "frontend", "client", "app", "ui", "backend", "server", "api",
];

/// A command found in a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// Name.
    pub name: String,
    /// The command line.
    pub command: String,
    /// Subfolder of the project; empty: its root.
    pub dir: String,
    /// `package.json`, `go.mod`, `Cargo.toml`, `compose`, `Taskfile.yml`,
    /// `Makefile`.
    pub source: String,
}

static SCRIPT_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9:._-]{0,79}$").unwrap_or_else(|_| unreachable!()));
static MAKE_TARGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9][A-Za-z0-9_.-]*)\s*:([^=]|$)").unwrap_or_else(|_| unreachable!())
});

fn valid_script(name: &str) -> bool {
    SCRIPT_NAME.is_match(name)
}

/// A small file of the project; `None` when absent or too large.
fn read_manifest(dir: &Path, name: &str) -> Option<String> {
    let file = std::fs::File::open(dir.join(name)).ok()?;
    let mut data = Vec::new();
    file.take(MAX_MANIFEST + 1).read_to_end(&mut data).ok()?;
    if data.len() as u64 > MAX_MANIFEST {
        return None;
    }
    String::from_utf8(data).ok()
}

fn exists(dir: &Path, name: &str) -> bool {
    dir.join(name).exists()
}

/// npm, pnpm, yarn or bun, from the lock file.
fn package_manager(dir: &Path) -> &'static str {
    if exists(dir, "pnpm-lock.yaml") {
        "pnpm"
    } else if exists(dir, "yarn.lock") {
        "yarn"
    } else if exists(dir, "bun.lockb") || exists(dir, "bun.lock") {
        "bun"
    } else {
        "npm"
    }
}

/// The root and the usual subfolders that exist.
fn folders(root: &Path) -> Vec<&'static str> {
    let mut out = vec![""];
    out.extend(SUBFOLDERS.iter().filter(|s| root.join(s).is_dir()));
    out
}

/// The commands of a project (root and usual subfolders): `package.json`
/// scripts with the right package manager, Go, Cargo, Docker Compose,
/// Taskfile and Makefile.
#[must_use]
pub fn suggest_commands(root: &Path) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let mut add = |name: String, command: String, dir: &str, source: &str| {
        out.push(Suggestion {
            name,
            command,
            dir: dir.to_string(),
            source: source.to_string(),
        });
    };
    for rel in folders(root) {
        let dir = root.join(rel);
        if let Some(text) = read_manifest(&dir, "package.json")
            && let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&text)
            && let Some(scripts) = pkg.get("scripts").and_then(serde_json::Value::as_object)
        {
            let mut pm = package_manager(&dir);
            if pm == "npm" && !rel.is_empty() {
                // Workspaces keep their lock at the root.
                pm = package_manager(root);
            }
            let mut names: Vec<&String> = scripts.keys().filter(|n| valid_script(n)).collect();
            names.sort();
            for name in names {
                add(name.clone(), format!("{pm} run {name}"), rel, "package.json");
            }
        }
        if exists(&dir, "go.mod") {
            add("go run".into(), "go run .".into(), rel, "go.mod");
            add("go test".into(), "go test ./...".into(), rel, "go.mod");
        }
        if exists(&dir, "Cargo.toml") {
            add("cargo run".into(), "cargo run".into(), rel, "Cargo.toml");
            add("cargo test".into(), "cargo test".into(), rel, "Cargo.toml");
        }
        if [
            "compose.yaml",
            "compose.yml",
            "docker-compose.yml",
            "docker-compose.yaml",
        ]
        .iter()
        .any(|c| exists(&dir, c))
        {
            add(
                "docker compose up".into(),
                "docker compose up".into(),
                rel,
                "compose",
            );
        }
        if let Some(text) = ["Taskfile.yml", "Taskfile.yaml"]
            .iter()
            .find_map(|n| read_manifest(&dir, n))
        {
            for task in taskfile_tasks(&text) {
                add(
                    format!("task {task}"),
                    format!("task {task}"),
                    rel,
                    "Taskfile.yml",
                );
            }
        }
        if let Some(text) = read_manifest(&dir, "Makefile") {
            for target in make_targets(&text) {
                add(
                    format!("make {target}"),
                    format!("make {target}"),
                    rel,
                    "Makefile",
                );
            }
        }
    }
    out
}

/// The names under `tasks:` (two-space indentation).
fn taskfile_tasks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_tasks = false;
    for line in text.lines() {
        let line = line.trim_end_matches([' ', '\r']);
        if line.is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            in_tasks = line == "tasks:";
            continue;
        }
        if !in_tasks || !line.starts_with("  ") || line.starts_with("   ") {
            continue;
        }
        if let Some((name, rest)) = line.trim().split_once(':') {
            let name = name.trim_matches(['"', '\'']);
            if (rest.is_empty() || rest.starts_with(' ')) && valid_script(name) && !name.starts_with('_') {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// The explicit targets of a Makefile.
fn make_targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let Some(m) = MAKE_TARGET.captures(line) else {
            continue;
        };
        let name = &m[1];
        if name.starts_with('.') || name.contains('%') || !seen.insert(name.to_string()) {
            continue;
        }
        out.push(name.to_string());
    }
    out
}

/// Profiles from the technologies found: a front end where a
/// `package.json` is, a back end where `go.mod`, `Cargo.toml` or
/// `pyproject.toml` is, tests, and Git.
#[must_use]
pub fn suggest_profiles(root: &Path) -> Vec<Profile> {
    let mut out = Vec::new();
    let add = |out: &mut Vec<Profile>, name: String, kind: &str, rel: &str| {
        out.push(Profile {
            name,
            kind: kind.to_string(),
            dir_mode: if rel.is_empty() { "project" } else { "relative" }.to_string(),
            dir_value: rel.to_string(),
            env: BTreeMap::new(),
            ..Profile::default()
        });
    };
    for rel in folders(root) {
        let dir = root.join(rel);
        let label = if rel.is_empty() { "." } else { rel };
        if exists(&dir, "package.json") {
            add(&mut out, format!("Frontend ({label})"), "frontend", rel);
        }
        if ["go.mod", "Cargo.toml", "pyproject.toml"]
            .iter()
            .any(|m| exists(&dir, m))
        {
            add(&mut out, format!("Backend ({label})"), "backend", rel);
        }
    }
    if !out.is_empty() {
        add(&mut out, "Tests".into(), "tests", "");
    }
    add(&mut out, "Git".into(), "git", "");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_give_commands_with_the_right_package_manager() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"dev":"vite","build":"vite build","bad name":"x"}}"#,
        )
        .unwrap();
        std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
        std::fs::create_dir(root.join("web")).unwrap();
        std::fs::write(root.join("web/package.json"), r#"{"scripts":{"test":"vitest"}}"#).unwrap();
        std::fs::write(root.join("Cargo.toml"), "").unwrap();
        std::fs::write(root.join("compose.yaml"), "").unwrap();
        std::fs::write(
            root.join("Taskfile.yml"),
            "version: '3'\ntasks:\n  build:\n    cmds: [x]\n  _hidden:\n    cmds: [y]\n  \"lint\": x\n",
        )
        .unwrap();
        std::fs::write(
            root.join("Makefile"),
            "all: x\n.PHONY: all\n%.o: %.c\nVAR := 1\nall: y\n",
        )
        .unwrap();
        let list: Vec<(String, String, String)> = suggest_commands(root)
            .into_iter()
            .map(|s| (s.command, s.dir, s.source))
            .collect();
        let has = |c: &str, d: &str| list.iter().any(|(x, y, _)| x == c && y == d);
        assert!(has("pnpm run build", "") && has("pnpm run dev", ""));
        assert!(has("pnpm run test", "web"), "workspaces use the lock of the root");
        assert!(has("cargo run", "") && has("cargo test", ""));
        assert!(has("docker compose up", ""));
        assert!(has("task build", "") && has("task lint", "") && !has("task _hidden", ""));
        assert!(has("make all", ""));
        assert_eq!(list.iter().filter(|(c, ..)| c == "make all").count(), 1);
        assert!(
            !list
                .iter()
                .any(|(c, ..)| c.contains("bad name") || c.contains("VAR"))
        );
    }

    #[test]
    fn profiles_follow_the_technologies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("backend")).unwrap();
        std::fs::write(root.join("backend/go.mod"), "").unwrap();
        std::fs::write(root.join("package.json"), "{}").unwrap();
        let names: Vec<(String, String, String)> = suggest_profiles(root)
            .into_iter()
            .map(|p| (p.name, p.dir_mode, p.dir_value))
            .collect();
        assert_eq!(
            names,
            [
                ("Frontend (.)".into(), "project".into(), String::new()),
                ("Backend (backend)".into(), "relative".into(), "backend".into()),
                ("Tests".into(), "project".into(), String::new()),
                ("Git".into(), "project".into(), String::new()),
            ]
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(suggest_profiles(empty.path()).len(), 1);
    }
}
