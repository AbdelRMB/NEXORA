//! The crate list of `THIRD_PARTY_NOTICES.md`: every third-party crate linked
//! into `nexora.exe` (normal dependencies only, Windows target), with its
//! version, licence and source.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::Value;

use crate::tools;

const FILE: &str = "THIRD_PARTY_NOTICES.md";
const BEGIN: &str = "<!-- rust-crates:begin -->";
const END: &str = "<!-- rust-crates:end -->";
const TARGET: &str = "x86_64-pc-windows-msvc";
const ROOT_CRATE: &str = "nexora-app";

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Crate {
    pub name: String,
    pub version: String,
    pub license: String,
    pub source: String,
}

/// Third-party crates reachable from the application through normal dependencies.
pub fn linked_crates(meta: &Value) -> Result<Vec<Crate>, String> {
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let packages: BTreeMap<&str, &Value> = meta["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let nodes: BTreeMap<&str, &Value> = meta["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?, n)))
        .collect();
    let root = packages
        .iter()
        .find(|(_, p)| p["name"] == ROOT_CRATE)
        .map(|(id, _)| *id)
        .ok_or("nexora-app not found in cargo metadata")?;

    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let deps = nodes.get(id).map(|n| &n["deps"]).and_then(Value::as_array);
        for dep in deps.into_iter().flatten() {
            let normal = dep["dep_kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|k| k["kind"].is_null());
            if let (true, Some(pkg)) = (normal, dep["pkg"].as_str()) {
                stack.push(pkg);
            }
        }
    }

    let mut out: Vec<Crate> = seen
        .into_iter()
        .filter(|id| !members.contains(id))
        .filter_map(|id| packages.get(id))
        .map(|p| Crate {
            name: p["name"].as_str().unwrap_or_default().to_string(),
            version: p["version"].as_str().unwrap_or_default().to_string(),
            license: p["license"]
                .as_str()
                .unwrap_or("(see its licence file)")
                .to_string(),
            source: p["repository"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    out.sort();
    Ok(out)
}

/// The generated block, markers included.
pub fn render(crates: &[Crate]) -> String {
    let mut s = format!("{BEGIN}\n");
    if crates.is_empty() {
        s.push_str("Aucun crate tiers n'est encore intégré à l'application Rust.\n");
    } else {
        s.push_str("| Crate | Version | Licence | Source |\n|---|---|---|---|\n");
        for c in crates {
            let _ = writeln!(
                s,
                "| `{}` | {} | {} | {} |",
                c.name, c.version, c.license, c.source
            );
        }
    }
    s.push_str(END);
    s
}

/// Replaces the block between the markers of `text`.
pub fn replace_block(text: &str, block: &str) -> Result<String, String> {
    let start = text
        .find(BEGIN)
        .ok_or_else(|| format!("{FILE}: marker {BEGIN} not found"))?;
    let end = text[start..]
        .find(END)
        .ok_or_else(|| format!("{FILE}: marker {END} not found"))?
        + start;
    Ok(format!("{}{block}{}", &text[..start], &text[end + END.len()..]))
}

/// The crates linked into the application now.
pub fn current() -> Result<Vec<Crate>, String> {
    let text = tools::output(
        "cargo",
        &[
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            TARGET,
        ],
    )
    .ok_or("cargo metadata failed")?;
    let meta: Value = serde_json::from_str(&text).map_err(|e| format!("cargo metadata: {e}"))?;
    linked_crates(&meta)
}

pub fn run(check: bool) -> Result<(), String> {
    let crates = current()?;
    let path = tools::root().join(FILE);
    let current = std::fs::read_to_string(&path).map_err(|e| format!("{FILE}: {e}"))?;
    let updated = replace_block(&current, &render(&crates))?;
    if updated == current {
        println!("licences up to date ({} third-party crates)", crates.len());
        Ok(())
    } else if check {
        Err(format!("{FILE} is out of date: run `cargo xtask licenses`"))
    } else {
        std::fs::write(&path, updated).map_err(|e| format!("{FILE}: {e}"))?;
        println!("{FILE} updated ({} third-party crates)", crates.len());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_only_normal_third_party_dependencies() {
        let meta = json!({
            "workspace_members": ["app", "core"],
            "packages": [
                {"id": "app", "name": "nexora-app", "version": "0.0.0"},
                {"id": "core", "name": "nexora-core", "version": "0.0.0"},
                {"id": "a", "name": "alpha", "version": "1.0.0", "license": "MIT", "repository": "https://a"},
                {"id": "b", "name": "beta", "version": "2.0.0", "license": "Apache-2.0"},
                {"id": "t", "name": "test-only", "version": "1.0.0", "license": "MIT"}
            ],
            "resolve": {"nodes": [
                {"id": "app", "deps": [
                    {"pkg": "core", "dep_kinds": [{"kind": null}]},
                    {"pkg": "t", "dep_kinds": [{"kind": "dev"}]}
                ]},
                {"id": "core", "deps": [{"pkg": "a", "dep_kinds": [{"kind": null}]}]},
                {"id": "a", "deps": [{"pkg": "b", "dep_kinds": [{"kind": null}]}]},
                {"id": "b", "deps": []},
                {"id": "t", "deps": []}
            ]}
        });
        let names: Vec<String> = linked_crates(&meta)
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["alpha", "beta"]);
    }

    #[test]
    fn replaces_only_the_generated_block() {
        let text = format!("intro\n{BEGIN}\nold\n{END}\noutro\n");
        let out = replace_block(&text, &render(&[])).unwrap();
        assert!(out.starts_with("intro\n") && out.ends_with("\noutro\n"));
        assert!(out.contains("Aucun crate tiers"));
        assert!(!out.contains("old"));
        assert!(replace_block("no markers", "x").is_err());
    }
}
