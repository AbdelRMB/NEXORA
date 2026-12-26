//! Layer rules: which NEXORA crate may depend on which, where `unsafe` is
//! allowed, and that every crate inherits the workspace lints.
//!
//! Layers: core → infrastructure → domains → app. The interface framework
//! (`nexora-ui`, `nexora-widgets`) never depends on a domain.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::tools;

/// The only crate allowed to use `unsafe` (Windows API calls).
const UNSAFE_CRATE: &str = "nexora-platform";

/// Internal dependencies allowed for each crate. A crate missing from this
/// table is refused: adding a crate means deciding its place first.
pub const ALLOWED: &[(&str, &[&str])] = &[
    ("nexora-core", &[]),
    // Infrastructure
    ("nexora-platform", &["nexora-core"]),
    ("nexora-process", &["nexora-core", "nexora-platform"]),
    ("nexora-secrets", &["nexora-core", "nexora-platform"]),
    ("nexora-db", &["nexora-core", "nexora-platform"]),
    ("nexora-settings", &["nexora-core", "nexora-db"]),
    ("nexora-jobs", &["nexora-core"]),
    ("nexora-i18n", &["nexora-core"]),
    // Domains
    (
        "nexora-discovery",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-process",
            "nexora-db",
            "nexora-settings",
            "nexora-jobs",
            "nexora-projects",
            "nexora-git",
        ],
    ),
    (
        "nexora-projects",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-process",
            "nexora-db",
            "nexora-settings",
        ],
    ),
    (
        "nexora-git",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-process",
            "nexora-db",
            "nexora-settings",
            "nexora-jobs",
        ],
    ),
    (
        "nexora-github",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-process",
            "nexora-db",
            "nexora-secrets",
            "nexora-settings",
            "nexora-jobs",
            "nexora-git",
        ],
    ),
    ("nexora-lsp", &["nexora-core", "nexora-process"]),
    (
        "nexora-terminal",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-process",
            "nexora-db",
            "nexora-settings",
        ],
    ),
    ("nexora-updates", &["nexora-core"]),
    ("nexora-ai", &["nexora-core"]),
    ("nexora-registry", &["nexora-core"]),
    ("nexora-requests", &["nexora-core", "nexora-db"]),
    ("nexora-docker", &["nexora-core"]),
    ("nexora-forges", &["nexora-core", "nexora-db", "nexora-secrets"]),
    ("nexora-sync", &["nexora-core", "nexora-db", "nexora-secrets"]),
    ("nexora-kubernetes", &["nexora-core", "nexora-process"]),
    (
        "nexora-databases",
        &["nexora-core", "nexora-db", "nexora-secrets"],
    ),
    ("nexora-tasks", &["nexora-core", "nexora-db"]),
    ("nexora-notes", &["nexora-core", "nexora-db"]),
    ("nexora-snippets", &["nexora-core", "nexora-db"]),
    ("nexora-files", &["nexora-core", "nexora-platform", "nexora-db"]),
    ("nexora-search", &["nexora-core", "nexora-db"]),
    (
        "nexora-monitoring",
        &[
            "nexora-core",
            "nexora-platform",
            "nexora-db",
            "nexora-projects",
            "nexora-tasks",
        ],
    ),
    ("nexora-plugins", &["nexora-core", "nexora-db"]),
    (
        "nexora-workspaces",
        &["nexora-core", "nexora-db", "nexora-projects"],
    ),
    (
        "nexora-environments",
        &["nexora-core", "nexora-process", "nexora-db", "nexora-secrets"],
    ),
    // Interface
    ("nexora-ui", &["nexora-core", "nexora-platform", "nexora-i18n"]),
    // A text library, without a domain: the interface may use it.
    ("nexora-editor", &[]),
    ("nexora-syntax", &[]),
    (
        "nexora-widgets",
        &[
            "nexora-core",
            "nexora-i18n",
            "nexora-ui",
            "nexora-editor",
            "nexora-syntax",
        ],
    ),
    // Application: may use every crate.
    (
        "nexora-app",
        &[
            "nexora-core",
            "nexora-ai",
            "nexora-registry",
            "nexora-requests",
            "nexora-docker",
            "nexora-forges",
            "nexora-sync",
            "nexora-kubernetes",
            "nexora-databases",
            "nexora-platform",
            "nexora-process",
            "nexora-secrets",
            "nexora-db",
            "nexora-settings",
            "nexora-jobs",
            "nexora-lsp",
            "nexora-i18n",
            "nexora-discovery",
            "nexora-projects",
            "nexora-tasks",
            "nexora-notes",
            "nexora-snippets",
            "nexora-files",
            "nexora-search",
            "nexora-workspaces",
            "nexora-monitoring",
            "nexora-plugins",
            "nexora-environments",
            "nexora-git",
            "nexora-github",
            "nexora-terminal",
            "nexora-updates",
            "nexora-ui",
            "nexora-widgets",
            "nexora-editor",
        ],
    ),
    // End-to-end tests: they start the application, never link it.
    (
        "nexora-e2e",
        &[
            "nexora-platform",
            "nexora-github",
            "nexora-i18n",
            "nexora-core",
            "nexora-db",
            "nexora-secrets",
            "nexora-sync",
            "nexora-updates",
        ],
    ),
    // Release tools: the update signing and the vault of the signing key.
    ("xtask", &["nexora-plugins", "nexora-secrets", "nexora-updates"]),
    // Throwaway prototypes (prototypes/): no NEXORA dependency, removed after their phase.
    ("proto-r01", &[]),
];

/// Internal dependencies of each workspace crate, read from `cargo metadata`.
fn workspace_dependencies() -> Result<BTreeMap<String, Vec<String>>, String> {
    let text = tools::output(
        "cargo",
        &["metadata", "--format-version", "1", "--no-deps", "--locked"],
    )
    .ok_or("cargo metadata failed")?;
    let meta: Value = serde_json::from_str(&text).map_err(|e| format!("cargo metadata: {e}"))?;
    let mut out = BTreeMap::new();
    for package in meta["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default().to_string();
        let deps = package["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["name"].as_str())
            .filter(|d| d.starts_with("nexora-"))
            .map(str::to_string)
            .collect();
        out.insert(name, deps);
    }
    Ok(out)
}

/// Problems of the dependency graph against the allowed table.
pub fn dependency_problems(graph: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let allowed: BTreeMap<&str, &[&str]> = ALLOWED.iter().copied().collect();
    let mut problems = Vec::new();
    for (name, deps) in graph {
        let Some(ok) = allowed.get(name.as_str()) else {
            problems.push(format!(
                "{name}: crate missing from the layer table (xtask/src/layers.rs)"
            ));
            continue;
        };
        for dep in deps {
            if !ok.contains(&dep.as_str()) {
                problems.push(format!("{name} must not depend on {dep}"));
            }
        }
    }
    problems
}

/// Rust files of a directory, recursively.
fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// True if a source line lifts the `unsafe_code` lint.
pub fn allows_unsafe(line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    !line.starts_with("//")
        && (line.contains("allow(") || line.contains("expect("))
        && line.contains("unsafe_code")
}

/// True if a source line starts a program without `nexora-process` (no
/// shell, bounded time and output, killed with its children).
pub fn starts_a_program(line: &str) -> bool {
    let line = line.trim_start();
    !line.starts_with("//") && line.contains("process::Command")
}

/// Whether a file only holds tests.
fn is_test(file: &Path) -> bool {
    let name = file.file_stem().unwrap_or_default().to_string_lossy();
    name.contains("tests") || file.components().any(|c| c.as_os_str() == "tests")
}

/// Problems of the source files: `unsafe` allowed outside the platform crate,
/// workspace lints not inherited.
fn source_problems(root: &Path, crates: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    for name in crates {
        let dir = if name == "xtask" {
            root.join("xtask")
        } else if let Some(proto) = name.strip_prefix("proto-") {
            root.join("prototypes").join(proto)
        } else {
            root.join("crates").join(name)
        };
        // Prototypes are throwaway: unsafe is allowed there, never in the product.
        let checks_unsafe = name != UNSAFE_CRATE && name != "xtask" && !name.starts_with("proto-");
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
        if !manifest.contains("[lints]\nworkspace = true") {
            problems.push(format!(
                "{name}: Cargo.toml must contain `[lints] workspace = true`"
            ));
        }
        let mut files = Vec::new();
        rust_files(&dir.join("src"), &mut files);
        rust_files(&dir.join("tests"), &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let checks_programs =
                checks_unsafe && !matches!(name.as_str(), "nexora-process" | "nexora-e2e") && !is_test(&file);
            for (i, line) in text.lines().enumerate() {
                // xtask is the checker: its tests contain the patterns it looks for.
                if allows_unsafe(line) && checks_unsafe {
                    problems.push(format!(
                        "{}:{}: unsafe code is only allowed in {UNSAFE_CRATE}",
                        file.strip_prefix(root).unwrap_or(&file).display(),
                        i + 1
                    ));
                }
                if checks_programs && starts_a_program(line) {
                    problems.push(format!(
                        "{}:{}: programs are only started by nexora-process",
                        file.strip_prefix(root).unwrap_or(&file).display(),
                        i + 1
                    ));
                }
            }
        }
    }
    problems
}

pub fn check() -> Result<(), String> {
    let graph = workspace_dependencies()?;
    let crates: Vec<String> = graph.keys().cloned().collect();
    let mut problems = dependency_problems(&graph);
    problems.extend(source_problems(&tools::root(), &crates));
    if problems.is_empty() {
        println!("layers ok ({} crates)", graph.len());
        Ok(())
    } else {
        Err(format!("layer rules broken:\n  {}", problems.join("\n  ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        entries
            .iter()
            .map(|(n, d)| ((*n).to_string(), d.iter().map(|s| (*s).to_string()).collect()))
            .collect()
    }

    #[test]
    fn accepts_allowed_dependencies() {
        let g = graph(&[
            ("nexora-git", &["nexora-core", "nexora-process"]),
            ("nexora-core", &[]),
        ]);
        assert_eq!(dependency_problems(&g), Vec::<String>::new());
    }

    #[test]
    fn refuses_upward_and_cross_dependencies() {
        let g = graph(&[
            ("nexora-core", &["nexora-db"]),
            ("nexora-ui", &["nexora-git"]),
            ("nexora-git", &["nexora-github"]),
        ]);
        let problems = dependency_problems(&g);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn refuses_unknown_crates() {
        let g = graph(&[("nexora-new", &[])]);
        assert_eq!(dependency_problems(&g).len(), 1);
    }

    #[test]
    fn every_listed_dependency_is_a_listed_crate() {
        let names: Vec<&str> = ALLOWED.iter().map(|(n, _)| *n).collect();
        for (name, deps) in ALLOWED {
            for dep in *deps {
                assert!(names.contains(dep), "{name} lists unknown crate {dep}");
                assert_ne!(name, dep, "{name} lists itself");
            }
        }
    }

    #[test]
    fn detects_programs_started_elsewhere() {
        assert!(starts_a_program("use std::process::Command;"));
        assert!(starts_a_program("let c = std::process::Command::new(\"git\");"));
        assert!(!starts_a_program("/// Like `std::process::Command`."));
        assert!(!starts_a_program(
            "let c = Command::new(OpKind::Read, None, &[]);"
        ));
        assert!(is_test(Path::new("src/git_tests.rs")) && !is_test(Path::new("src/git.rs")));
    }

    #[test]
    fn detects_unsafe_allowances() {
        assert!(allows_unsafe("#![allow(unsafe_code)]"));
        assert!(allows_unsafe("#[expect(unsafe_code, reason = \"FFI\")]"));
        assert!(allows_unsafe("#![allow(clippy::pedantic, unsafe_code)]"));
        assert!(!allows_unsafe("// #![allow(unsafe_code)]"));
        assert!(!allows_unsafe("let unsafe_code = 1;"));
    }
}
