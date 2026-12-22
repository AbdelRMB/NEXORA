//! The versions a project expects, read from its version files and
//! manifests. Files are only read; a file too large or unreadable is skipped.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// A version a project asks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expected {
    /// Tool of the catalog (`node`).
    pub tool: String,
    /// The constraint as written (`>=18`, `20.11.1`, `lts/iron`).
    pub constraint: String,
    /// The file that says it, relative to the project.
    pub source: String,
}

/// Version files larger than this are not read.
const MAX_FILE: u64 = 256 * 1024;

fn read(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// The first written line, without comments.
fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or_default().trim())
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// The quoted value of `key` in a TOML text, in `[section]` (or at the top
/// when `section` is empty). Enough for the few keys read here.
fn toml_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim().to_string();
            continue;
        }
        if current != section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            let v = v.split('#').next().unwrap_or_default().trim();
            return Some(v.trim_matches(['"', '\'']).to_string());
        }
    }
    None
}

/// Every version `root` expects, in a stable order.
#[must_use]
pub fn expected(root: &Path) -> Vec<Expected> {
    let mut out = Vec::new();
    let mut push = |tool: &str, constraint: String, source: &str| {
        let constraint = constraint.trim().to_string();
        if !constraint.is_empty() && !out.iter().any(|e: &Expected| e.tool == tool) {
            out.push(Expected {
                tool: tool.to_string(),
                constraint,
                source: source.to_string(),
            });
        }
    };

    for name in [".nvmrc", ".node-version"] {
        if let Some(v) = read(root, name).as_deref().and_then(first_line) {
            push("node", v.trim_start_matches('v').to_string(), name);
        }
    }
    if let Some(json) =
        read(root, "package.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        if let Some(v) = json.pointer("/engines/node").and_then(|v| v.as_str()) {
            push("node", v.to_string(), "package.json");
        }
        if let Some(v) = json.pointer("/engines/npm").and_then(|v| v.as_str()) {
            push("npm", v.to_string(), "package.json");
        }
        if let Some(pm) = json.get("packageManager").and_then(|v| v.as_str())
            && let Some((tool, version)) = pm.split_once('@')
        {
            let version = version.split('+').next().unwrap_or_default();
            if ["npm", "pnpm", "yarn"].contains(&tool) {
                push(tool, version.to_string(), "package.json");
            }
        }
    }
    if let Some(text) = read(root, "go.mod") {
        let directive = |word: &str| {
            text.lines()
                .find_map(|l| l.trim().strip_prefix(word)?.strip_prefix(' ').map(str::trim))
                .map(str::to_string)
        };
        if let Some(v) = directive("toolchain") {
            push("go", v.trim_start_matches("go").to_string(), "go.mod");
        }
        if let Some(v) = directive("go") {
            push("go", format!(">={v}"), "go.mod");
        }
    }
    if let Some(text) = read(root, "rust-toolchain.toml") {
        if let Some(v) = toml_value(&text, "toolchain", "channel") {
            push("rustc", v, "rust-toolchain.toml");
        }
    } else if let Some(v) = read(root, "rust-toolchain").as_deref().and_then(first_line) {
        push("rustc", v, "rust-toolchain");
    }
    if let Some(v) = read(root, ".python-version").as_deref().and_then(first_line) {
        push("python", v, ".python-version");
    }
    if let Some(v) = read(root, "pyproject.toml").and_then(|t| toml_value(&t, "project", "requires-python")) {
        push("python", v, "pyproject.toml");
    }
    if let Some(v) = read(root, ".java-version").as_deref().and_then(first_line) {
        push("java", v, ".java-version");
    }
    for name in [".tool-versions", "mise.toml", ".mise.toml"] {
        let Some(text) = read(root, name) else { continue };
        if name == ".tool-versions" {
            for line in text.lines() {
                let mut words = line.split('#').next().unwrap_or_default().split_whitespace();
                if let (Some(tool), Some(version)) = (words.next(), words.next()) {
                    let tool = match tool {
                        "nodejs" => "node",
                        "golang" => "go",
                        "rust" => "rustc",
                        other => other,
                    };
                    push(tool, version.to_string(), name);
                }
            }
        } else {
            for (key, tool) in [
                ("node", "node"),
                ("python", "python"),
                ("go", "go"),
                ("rust", "rustc"),
                ("java", "java"),
            ] {
                if let Some(v) = toml_value(&text, "tools", key) {
                    push(tool, v, name);
                }
            }
        }
    }
    if let Some(json) =
        read(root, "global.json").and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        && let Some(v) = json.pointer("/sdk/version").and_then(|v| v.as_str())
    {
        push("dotnet", v.to_string(), "global.json");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, name: &str, text: &str) {
        std::fs::write(root.join(name), text).unwrap();
    }

    #[test]
    fn version_files_and_manifests_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, ".nvmrc", "# node\nv20.11.1\n");
        write(
            root,
            "package.json",
            r#"{"engines": {"node": ">=18", "npm": "^10"}, "packageManager": "pnpm@9.1.0+sha256.abc"}"#,
        );
        write(root, "go.mod", "module x\n\ngo 1.22\n");
        write(
            root,
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"1.85.0\" # pinned\n",
        );
        write(
            root,
            "pyproject.toml",
            "[project]\nname = \"x\"\nrequires-python = \">=3.10\"\n",
        );
        write(root, ".tool-versions", "nodejs 18.0.0\njava temurin-17\n");
        write(root, "global.json", r#"{"sdk": {"version": "8.0.100"}}"#);
        let found: Vec<(String, String, String)> = expected(root)
            .into_iter()
            .map(|e| (e.tool, e.constraint, e.source))
            .collect();
        let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            found,
            [
                s("node", "20.11.1", ".nvmrc"),
                s("npm", "^10", "package.json"),
                s("pnpm", "9.1.0", "package.json"),
                s("go", ">=1.22", "go.mod"),
                s("rustc", "1.85.0", "rust-toolchain.toml"),
                s("python", ">=3.10", "pyproject.toml"),
                s("java", "temurin-17", ".tool-versions"),
                s("dotnet", "8.0.100", "global.json"),
            ]
        );
        assert_eq!(expected(&root.join("missing")), []);
    }
}
