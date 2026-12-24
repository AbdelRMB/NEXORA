//! The version managers of the computer and the versions they hold, read
//! from their folders: none of them is ever run, nothing is installed.

use std::path::{Path, PathBuf};

/// A version manager NEXORA knows.
#[derive(Clone, Copy, Debug)]
struct Known {
    id: &'static str,
    name: &'static str,
    /// The tools it manages: name, and the folder of its versions.
    tools: &'static [(&'static str, &'static str)],
    /// Variables that hold its folder.
    vars: &'static [&'static str],
    /// Its usual folders: the variable they start from, and the rest.
    usual: &'static [(&'static str, &'static str)],
}

const KNOWN: &[Known] = &[
    Known {
        id: "nvm",
        name: "nvm-windows",
        tools: &[("Node.js", "")],
        vars: &["NVM_HOME"],
        usual: &[("APPDATA", "nvm"), ("LOCALAPPDATA", "nvm")],
    },
    Known {
        id: "fnm",
        name: "fnm",
        tools: &[("Node.js", "node-versions")],
        vars: &["FNM_DIR"],
        usual: &[("APPDATA", "fnm"), ("LOCALAPPDATA", "fnm")],
    },
    Known {
        id: "volta",
        name: "Volta",
        tools: &[
            ("Node.js", "tools/image/node"),
            ("npm", "tools/image/npm"),
            ("pnpm", "tools/image/pnpm"),
            ("Yarn", "tools/image/yarn"),
        ],
        vars: &["VOLTA_HOME"],
        usual: &[("LOCALAPPDATA", "Volta")],
    },
    Known {
        id: "pyenv",
        name: "pyenv-win",
        tools: &[("Python", "versions")],
        vars: &["PYENV_ROOT", "PYENV"],
        usual: &[("USERPROFILE", ".pyenv/pyenv-win")],
    },
    Known {
        id: "rustup",
        name: "rustup",
        tools: &[("Rust", "toolchains")],
        vars: &["RUSTUP_HOME"],
        usual: &[("USERPROFILE", ".rustup")],
    },
];

/// The versions of a tool a manager holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// The tool.
    pub tool: &'static str,
    /// Its versions, the newest first.
    pub versions: Vec<String>,
}

/// A version manager found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manager {
    /// Stable identifier.
    pub id: &'static str,
    /// Its name.
    pub name: &'static str,
    /// Its folder.
    pub path: PathBuf,
    /// What it holds.
    pub held: Vec<Held>,
}

/// The numbers of a version, to order `9.1` before `18.0`.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}

/// The versions in `dir`: its folders with a digit in their name, or the
/// channels of Rust (`stable-…`).
fn versions(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let channel = |n: &str| ["stable", "beta", "nightly"].iter().any(|c| n.starts_with(c));
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .map(|n| match n.strip_prefix('v') {
            Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest.to_string(),
            _ => n,
        })
        .filter(|n| n.starts_with(|c: char| c.is_ascii_digit()) || channel(n))
        .collect();
    found.sort_by(|a, b| {
        (channel(b), numbers(b))
            .cmp(&(channel(a), numbers(a)))
            .then_with(|| a.cmp(b))
    });
    found
}

/// The managers found, given the variables of the system.
#[must_use]
pub fn managers(var: impl Fn(&str) -> Option<String>) -> Vec<Manager> {
    let folder = |name: &str| var(name).map(PathBuf::from).filter(|p| p.is_absolute());
    KNOWN
        .iter()
        .filter_map(|known| {
            let path = known
                .vars
                .iter()
                .filter_map(|v| folder(v))
                .chain(
                    known
                        .usual
                        .iter()
                        .filter_map(|(v, rest)| Some(folder(v)?.join(rest))),
                )
                .find(|p| p.is_dir())?;
            let held = known
                .tools
                .iter()
                .map(|(tool, dir)| Held {
                    tool,
                    versions: versions(&path.join(dir)),
                })
                .filter(|h| !h.versions.is_empty())
                .collect();
            Some(Manager {
                id: known.id,
                name: known.name,
                path,
                held,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_managers_and_their_versions_are_read_from_their_folders() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        for d in [
            "nvm/v9.11.2",
            "nvm/v18.19.0",
            "nvm/v20.1.0",
            "nvm/elevate",
            "home/.rustup/toolchains/1.80.0-x86_64-pc-windows-msvc",
            "home/.rustup/toolchains/stable-x86_64-pc-windows-msvc",
            "local/Volta/tools/image/node/20.5.1",
        ] {
            std::fs::create_dir_all(at(d)).unwrap();
        }
        let found = managers(|name| {
            let path = match name {
                "NVM_HOME" => at("nvm"),
                "USERPROFILE" => at("home"),
                "LOCALAPPDATA" => at("local"),
                "APPDATA" => return Some("relative".into()),
                _ => return None,
            };
            Some(path.to_string_lossy().into_owned())
        });
        let ids: Vec<_> = found.iter().map(|m| m.id).collect();
        assert_eq!(ids, ["nvm", "volta", "rustup"]);
        assert_eq!(found[0].held[0].versions, ["20.1.0", "18.19.0", "9.11.2"]);
        assert_eq!(found[1].held.len(), 1, "npm, pnpm and Yarn hold nothing");
        assert_eq!(
            found[2].held[0].versions,
            ["stable-x86_64-pc-windows-msvc", "1.80.0-x86_64-pc-windows-msvc"]
        );
    }
}
