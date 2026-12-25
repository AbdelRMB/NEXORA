//! The dependencies of a project that come from a public registry, and the
//! version of each that is used: the one locked when a lock file says it,
//! else the lowest the manifest accepts.
//!
//! Only these names may be asked to a service: a package of the project
//! itself, a local one, or one of a private registry never is.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::dependencies::{Dependency, Manifest};

/// The largest lock file read, in bytes.
const MAX_LOCK: u64 = 64 * 1024 * 1024;
/// The largest other file read.
const MAX_FILE: u64 = 2 * 1024 * 1024;

/// Where a package is published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ecosystem {
    /// npm.
    Npm,
    /// crates.io.
    Cargo,
    /// The modules of Go.
    Go,
    /// The Python package index.
    PyPi,
    /// Maven Central.
    Maven,
}

/// A package of a public registry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Package {
    /// Where it is published.
    pub ecosystem: Ecosystem,
    /// Its name there.
    pub name: String,
    /// The version used; empty when nothing says it.
    pub version: String,
    /// The version is the one installed, not the lowest accepted.
    pub exact: bool,
}

/// The file name of a path with `/`, in lower case.
fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase()
}

fn ecosystem(file: &str) -> Option<Ecosystem> {
    Some(match file_name(file).as_str() {
        "package.json" => Ecosystem::Npm,
        "cargo.toml" => Ecosystem::Cargo,
        "go.mod" => Ecosystem::Go,
        "pyproject.toml" | "requirements.txt" | "requirements-dev.txt" | "dev-requirements.txt" => {
            Ecosystem::PyPi
        }
        "pom.xml" => Ecosystem::Maven,
        // The service asked does not know the others.
        _ => return None,
    })
}

fn read(path: &Path, max: u64) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    Some(String::from_utf8_lossy(&std::fs::read(path).ok()?).into_owned())
}

/// The first version written in a requirement, and whether it is the only
/// one accepted: `^1.2` gives `1.2.0`, `==5.0` gives `5.0` exactly.
fn required(ecosystem: Ecosystem, text: &str) -> Option<(String, bool)> {
    static VERSION: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"^(==|=|\^|~=|~>|~|>=|\[|)\s*(v?\d+(?:\.\d+)*(?:[-+.]?[0-9A-Za-z][0-9A-Za-z.+-]*)?)(.*)$")
            .ok()
    });
    let text = text.trim();
    let found = VERSION.as_ref()?.captures(text)?;
    let (operator, version) = (found.get(1)?.as_str(), found.get(2)?.as_str());
    let rest = found.get(3).map_or("", |m| m.as_str()).trim();
    // `1.x`, `1.*`: any of them.
    let cut = version
        .split('.')
        .take_while(|p| !matches!(*p, "x" | "X" | "*"))
        .collect::<Vec<_>>()
        .join(".");
    let wild = cut.len() < version.len() || rest.starts_with(".*") || rest.starts_with('*');
    let alone = rest.is_empty() && !wild;
    let exact = alone
        && match ecosystem {
            Ecosystem::Go => true,
            Ecosystem::Npm => operator.is_empty() || operator == "=",
            Ecosystem::Cargo => operator == "=",
            Ecosystem::PyPi => operator == "==",
            Ecosystem::Maven => operator.is_empty(),
        };
    let mut version = cut;
    // These two always publish three numbers.
    if matches!(ecosystem, Ecosystem::Npm | Ecosystem::Cargo)
        && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        while version.split('.').count() < 3 {
            version.push_str(".0");
        }
    }
    (!version.is_empty()).then_some((version, exact))
}

/// The versions a lock file keeps, by name.
type Locked = HashMap<String, Vec<String>>;

/// `[[package]] name, version`: Cargo, Poetry, uv.
fn toml_lock(text: &str) -> Locked {
    let mut out = Locked::new();
    let Ok(value) = toml::from_str::<toml::Value>(text) else {
        return out;
    };
    let packages = value.get("package").and_then(toml::Value::as_array);
    for package in packages.into_iter().flatten() {
        let field = |k: &str| package.get(k).and_then(toml::Value::as_str);
        if let (Some(name), Some(version)) = (field("name"), field("version")) {
            out.entry(name.to_lowercase())
                .or_default()
                .push(version.to_string());
        }
    }
    out
}

/// `packages: {"node_modules/<name>": {version}}` of npm, for the project
/// in `folder` (relative to the lock file).
fn npm_lock(text: &str, folder: &str) -> Locked {
    let mut out = Locked::new();
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return out;
    };
    let own = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    for (key, package) in value
        .get("packages")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(version) = package.get("version").and_then(Value::as_str) else {
            continue;
        };
        let direct = |prefix: &str| {
            key.strip_prefix(prefix)
                .and_then(|k| k.strip_prefix("node_modules/"))
                .filter(|name| !name.contains("node_modules/"))
        };
        // The copy of this project wins over the shared one.
        if let Some(name) = direct(&own) {
            out.insert(name.to_string(), vec![version.to_string()]);
        } else if let Some(name) = direct("") {
            out.entry(name.to_string())
                .or_insert_with(|| vec![version.to_string()]);
        }
    }
    out
}

/// The lock file of the manifest in `folder` (relative, with `/`): its own,
/// else the one of a folder above, within the project.
fn locked(root: &Path, folder: &str, ecosystem: Ecosystem) -> Locked {
    let names: &[&str] = match ecosystem {
        Ecosystem::Npm => &["package-lock.json"],
        Ecosystem::Cargo => &["Cargo.lock"],
        Ecosystem::PyPi => &["uv.lock", "poetry.lock"],
        Ecosystem::Go | Ecosystem::Maven => return Locked::new(),
    };
    let parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for depth in (0..=parts.len()).rev() {
        let dir = parts[..depth].iter().fold(root.to_path_buf(), |d, p| d.join(p));
        for name in names {
            if let Some(text) = read(&dir.join(name), MAX_LOCK) {
                return if ecosystem == Ecosystem::Npm {
                    npm_lock(&text, &parts[depth..].join("/"))
                } else {
                    toml_lock(&text)
                };
            }
        }
    }
    Locked::new()
}

/// Among several versions locked, the one of the same line as `wanted`
/// (`1.4.2` for `1`).
fn pick<'a>(versions: &'a [String], wanted: Option<&str>) -> Option<&'a String> {
    let line = |v: &str| {
        let mut parts = v.split('.');
        let first = parts.next().unwrap_or_default().to_string();
        // Before 1.0, the second number is the one that breaks.
        if first == "0" {
            format!("0.{}", parts.next().unwrap_or_default())
        } else {
            first
        }
    };
    let same = wanted.and_then(|w| versions.iter().rev().find(|v| line(v) == line(w)));
    same.or_else(|| versions.last())
}

/// What npm asks elsewhere than its public registry.
#[derive(Default)]
struct Npmrc {
    everything: bool,
    scopes: HashSet<String>,
}

fn npmrc(dirs: &[PathBuf]) -> Npmrc {
    let mut out = Npmrc::default();
    for text in dirs.iter().filter_map(|d| read(&d.join(".npmrc"), MAX_FILE)) {
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let public = value.contains("//registry.npmjs.org") || value.contains("//registry.yarnpkg.com");
            if public {
                continue;
            }
            if key == "registry" {
                out.everything = true;
            } else if let Some(scope) = key.strip_suffix(":registry") {
                out.scopes.insert(scope.to_string());
            }
        }
    }
    out
}

/// Whether a manifest of Python or Maven names a registry of its own.
fn own_registry(ecosystem: Ecosystem, text: &str) -> bool {
    match ecosystem {
        Ecosystem::PyPi => text.lines().map(str::trim).any(|l| {
            l.starts_with("-i ")
                || l.starts_with("--index-url")
                || l.starts_with("--extra-index-url")
                || l.starts_with("[[tool.poetry.source]]")
                || l.starts_with("[[tool.uv.index]]")
                || l.starts_with("index-url")
                || l.starts_with("extra-index-url")
        }),
        Ecosystem::Maven => text.contains("<repositories>"),
        Ecosystem::Npm | Ecosystem::Cargo | Ecosystem::Go => false,
    }
}

/// The name a manifest gives to its own package.
fn own_name(ecosystem: Ecosystem, text: &str) -> Option<String> {
    match ecosystem {
        Ecosystem::Npm => serde_json::from_str::<Value>(text)
            .ok()?
            .get("name")?
            .as_str()
            .map(String::from),
        Ecosystem::Cargo | Ecosystem::PyPi => {
            let value: toml::Value = toml::from_str(text).ok()?;
            ["package", "project"]
                .iter()
                .find_map(|t| value.get(*t)?.get("name")?.as_str())
                .map(String::from)
        }
        Ecosystem::Go => text
            .lines()
            .find_map(|l| l.trim().strip_prefix("module "))
            .map(|m| m.trim().trim_matches('"').to_string()),
        Ecosystem::Maven => {
            let document = roxmltree::Document::parse(text).ok()?;
            let child = |name: &str| {
                document
                    .root_element()
                    .children()
                    .find(|c| c.tag_name().name() == name)
                    .and_then(|c| c.text())
                    .map(|t| t.trim().to_string())
            };
            Some(format!("{}:{}", child("groupId")?, child("artifactId")?))
        }
    }
}

/// The name asked for a dependency, when it comes from a registry.
fn published(ecosystem: Ecosystem, dependency: &Dependency) -> Option<String> {
    let version = dependency.version.as_str();
    let elsewhere = match ecosystem {
        // `file:`, `link:`, `workspace:*`, `git+ssh://`, `owner/repository`,
        // and `npm:other@1`, another package.
        Ecosystem::Npm => version.contains([':', '/']),
        // Written by `toml_version` for one that has no version.
        Ecosystem::Cargo => version == "workspace" || version.contains(':'),
        Ecosystem::PyPi => version.contains("://") || version.contains(": "),
        Ecosystem::Go => dependency.name.split('/').next().is_none_or(|h| !h.contains('.')),
        Ecosystem::Maven => {
            dependency.name.contains("${")
                || dependency.name.starts_with(':')
                || dependency.name.ends_with(':')
        }
    };
    (!elsewhere && !dependency.elsewhere).then(|| {
        dependency
            .package
            .clone()
            .unwrap_or_else(|| dependency.name.clone())
    })
}

/// For each dependency of each manifest, the public package it is; `None`
/// for those nobody else should hear about, or that cannot be checked.
#[must_use]
pub fn packages(root: &Path, manifests: &[Manifest]) -> Vec<Vec<Option<Package>>> {
    let text = |m: &Manifest| {
        let path = m.file.split('/').fold(root.to_path_buf(), |d, p| d.join(p));
        read(&path, MAX_FILE).unwrap_or_default()
    };
    // Those of the project itself, whatever depends on them.
    let own: HashSet<(Ecosystem, String)> = manifests
        .iter()
        .filter_map(|m| {
            let ecosystem = ecosystem(&m.file)?;
            Some((ecosystem, own_name(ecosystem, &text(m))?))
        })
        .collect();
    manifests
        .iter()
        .map(|manifest| {
            let list = manifest.dependencies.as_deref().unwrap_or_default();
            let Some(ecosystem) = ecosystem(&manifest.file) else {
                return vec![None; list.len()];
            };
            let folder = manifest.file.rsplit_once('/').map_or("", |(f, _)| f);
            let dir = folder
                .split('/')
                .filter(|p| !p.is_empty())
                .fold(root.to_path_buf(), |d, p| d.join(p));
            let npm = if ecosystem == Ecosystem::Npm {
                npmrc(&[root.to_path_buf(), dir])
            } else {
                Npmrc::default()
            };
            if npm.everything || own_registry(ecosystem, &text(manifest)) {
                return vec![None; list.len()];
            }
            let locks = locked(root, folder, ecosystem);
            list.iter()
                .map(|d| {
                    let name = published(ecosystem, d)?;
                    let scope = name.split_once('/').map_or("", |(s, _)| s);
                    if npm.scopes.contains(scope) || own.contains(&(ecosystem, name.clone())) {
                        return None;
                    }
                    let wanted = required(ecosystem, &d.version);
                    let key = if ecosystem == Ecosystem::Npm {
                        name.clone()
                    } else {
                        name.to_lowercase()
                    };
                    let found = locks
                        .get(&key)
                        .and_then(|v| pick(v, wanted.as_ref().map(|(v, _)| v.as_str())));
                    let (version, exact) = match (found, wanted) {
                        (Some(version), _) => (version.clone(), true),
                        (None, Some(wanted)) => wanted,
                        (None, None) => (String::new(), false),
                    };
                    Some(Package {
                        ecosystem,
                        name,
                        version,
                        exact,
                    })
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dependencies::manifests;

    /// The packages of a project made of `files`: `name@version`, with `!`
    /// when exact; `-` when it is not asked.
    fn found(files: &[(&str, &str)]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        packages(dir.path(), &manifests(dir.path()))
            .into_iter()
            .flatten()
            .map(|p| {
                p.map_or_else(
                    || "-".into(),
                    |p| format!("{}@{}{}", p.name, p.version, if p.exact { "!" } else { "" }),
                )
            })
            .collect()
    }

    #[test]
    fn the_lowest_version_accepted_is_read() {
        let of = |e, t| required(e, t);
        let some = |v: &str, exact| Some((v.to_string(), exact));
        assert_eq!(of(Ecosystem::Npm, "^19.1"), some("19.1.0", false));
        assert_eq!(of(Ecosystem::Npm, "7.2.0"), some("7.2.0", true));
        assert_eq!(of(Ecosystem::Npm, "1.x"), some("1.0.0", false));
        assert_eq!(of(Ecosystem::Npm, ">=1.2 <2"), some("1.2.0", false));
        assert_eq!(of(Ecosystem::Npm, "2.0.0-rc.1"), some("2.0.0-rc.1", true));
        assert_eq!(of(Ecosystem::Cargo, "1"), some("1.0.0", false));
        assert_eq!(of(Ecosystem::Cargo, "=1.2.3"), some("1.2.3", true));
        assert_eq!(of(Ecosystem::PyPi, "==5.0"), some("5.0", true));
        assert_eq!(of(Ecosystem::PyPi, "==5.*"), some("5", false));
        assert_eq!(of(Ecosystem::PyPi, "~=8,<9"), some("8", false));
        assert_eq!(of(Ecosystem::Go, "v1.7.0"), some("v1.7.0", true));
        for none in ["", "*", "latest", "<2", "!=1", "${v}"] {
            assert_eq!(of(Ecosystem::Npm, none), None, "{none:?}");
        }
    }

    #[test]
    fn what_a_lock_file_keeps_wins() {
        assert_eq!(
            found(&[
                (
                    "Cargo.toml",
                    "[dependencies]\nserde = \"1\"\nrand = \"0.8\"\nother = { package = \"real\", version = \"2\" }\n"
                ),
                (
                    "Cargo.lock",
                    "[[package]]\nname = \"rand\"\nversion = \"0.8.5\"\n[[package]]\nname = \"rand\"\nversion = \"0.9.1\"\n[[package]]\nname = \"serde\"\nversion = \"1.0.219\"\n"
                ),
            ]),
            ["real@2.0.0", "rand@0.8.5!", "serde@1.0.219!"]
        );
        let lock = r#"{"packages":{"":{},"node_modules/a":{"version":"1.5.0"},"apps/web/node_modules/a":{"version":"2.1.0"},"node_modules/b/node_modules/a":{"version":"9.0.0"}}}"#;
        assert_eq!(
            found(&[
                ("package.json", r#"{"dependencies":{"a":"^1"}}"#),
                ("apps/web/package.json", r#"{"dependencies":{"a":"^2"}}"#),
                ("package-lock.json", lock),
            ]),
            ["a@1.5.0!", "a@2.1.0!"]
        );
    }

    #[test]
    fn what_is_not_public_is_never_asked() {
        assert_eq!(
            found(&[
                (
                    "package.json",
                    r#"{"name":"mine","dependencies":{"@corp/ui":"1.0.0","a":"file:../a","b":"corp/b","c":"1.0.0","mine-too":"1.0.0"}}"#
                ),
                (
                    "packages/two/package.json",
                    r#"{"name":"mine-too","dependencies":{"mine":"*"}}"#
                ),
                (".npmrc", "@corp:registry=https://npm.corp.example\n"),
            ]),
            ["-", "-", "-", "c@1.0.0!", "-", "-"]
        );
        assert_eq!(
            found(&[(
                "Cargo.toml",
                "[package]\nname = \"me\"\n[dependencies]\na = { path = \"a\", version = \"1\" }\nb = { git = \"https://x\", version = \"1\" }\nc = { version = \"1\", registry = \"corp\" }\nd = \"1\"\n"
            )]),
            ["-", "-", "-", "d@1.0.0"]
        );
        assert_eq!(
            found(&[(
                "requirements.txt",
                "--extra-index-url https://pypi.corp.example\nsecret==1\n"
            )]),
            ["-"]
        );
        assert_eq!(
            found(&[("go.mod", "module x\nrequire internal/tool v1.0.0\n")]),
            ["-"]
        );
        assert_eq!(found(&[("composer.json", r#"{"require":{"a/b":"1"}}"#)]), ["-"]);
        assert_eq!(
            found(&[
                ("package.json", r#"{"dependencies":{"a":"1.0.0"}}"#),
                (".npmrc", "registry=https://npm.corp.example\n")
            ]),
            ["-"]
        );
    }

    proptest::proptest! {
        #[test]
        fn fuzz_any_requirement_is_read_without_panic(text in "\\PC{0,60}") {
            let _ = required(Ecosystem::Npm, &text);
            let _ = npm_lock(&text, "a");
            let _ = toml_lock(&text);
        }
    }
}
