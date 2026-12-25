//! Running cargo and the tools of the environment.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The root of the workspace (parent of `xtask`).
pub fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

/// Runs cargo with the given arguments in the workspace root.
pub fn cargo(args: &[&str]) -> Result<(), String> {
    cargo_with(args, &[])
}

/// Runs cargo with more environment variables.
pub fn cargo_with(args: &[&str], env: &[(&str, &str)]) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(args)
        .envs(build_env())
        .envs(env.iter().copied())
        .current_dir(root())
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`cargo {}` failed", args.join(" ")))
    }
}

/// Runs every test. Their temporary folders have a folder of their own,
/// emptied before and after: a database still open when its test ends
/// cannot be deleted by the test itself.
pub fn test() -> Result<(), String> {
    let folder = std::env::temp_dir().join("nexora-tests");
    let clean = || match std::fs::remove_dir_all(&folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            eprintln!("{} is not empty: {e}", folder.display());
        }
        _ => {}
    };
    clean();
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let path = folder.to_string_lossy().into_owned();
    let env = [
        ("TEMP", path.as_str()),
        ("TMP", path.as_str()),
        ("TMPDIR", path.as_str()),
    ];
    let result = cargo_with(&["test", "--workspace", "--locked"], &env);
    clean();
    result
}

/// The build-time variables of the local `.env` file, never committed,
/// that the environment does not set already: the GitHub client ID and
/// the update server of the build. The other variables of `.env` are for development runs only.
pub const BUILD_VARS: [&str; 2] = ["NEXORA_GITHUB_CLIENT_ID", "NEXORA_UPDATE_URL"];

/// The value of a build-time variable: the environment, else `.env`.
pub fn build_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| build_env().into_iter().find(|(k, _)| k == name).map(|(_, v)| v))
}

fn build_env() -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(root().join(".env")) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .filter(|(k, v)| BUILD_VARS.contains(&k.as_str()) && !v.is_empty() && std::env::var_os(k).is_none())
        .collect()
}

/// A publishing variable (`NEXORA_PUBLISH_TARGET`): the environment, else
/// `.env`. Never given to the builds.
pub fn publish_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            let text = std::fs::read_to_string(root().join(".env")).ok()?;
            text.lines()
                .map(str::trim)
                .filter(|l| !l.starts_with('#'))
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == name)
                .map(|(_, v)| v.trim().trim_matches('"').to_string())
                .filter(|v| !v.is_empty())
        })
}

/// Runs `program` with `args` in the repository and fails if it does.
pub fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir(root())
        .status()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program}` failed"))
    }
}

/// Runs a program and returns its standard output, or `None` if it cannot run.
pub fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(root())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// True if `cargo <name>` exists (an installed cargo subcommand).
pub fn has_cargo_subcommand(name: &str) -> bool {
    output("cargo", &[name, "--version"]).is_some()
}

/// Parses "git version 2.47.1.windows.1" into (2, 47).
pub fn git_version(text: &str) -> Option<(u32, u32)> {
    let version = text.split_whitespace().nth(2)?;
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The Rust version pinned in rust-toolchain.toml.
fn pinned_toolchain() -> Option<String> {
    let text = std::fs::read_to_string(root().join("rust-toolchain.toml")).ok()?;
    let line = text.lines().find(|l| l.trim_start().starts_with("channel"))?;
    Some(line.split('"').nth(1)?.to_string())
}

/// Checks the development environment and reports every problem at once.
pub fn doctor() -> Result<(), String> {
    let mut problems = Vec::new();
    let mut report = |ok: bool, name: &str, detail: String| {
        println!("{} {name}: {detail}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            problems.push(name.to_string());
        }
    };

    let rustc = output("rustc", &["--version"]).unwrap_or_default();
    let pinned = pinned_toolchain().unwrap_or_default();
    report(
        !pinned.is_empty() && rustc.contains(&pinned),
        "Rust",
        format!("{rustc} (rust-toolchain.toml: {pinned})"),
    );

    let git = output("git", &["--version"]).unwrap_or_default();
    report(
        git_version(&git).is_some_and(|v| v >= (2, 40)),
        "Git",
        if git.is_empty() {
            "not found (2.40 or later required)".into()
        } else {
            git
        },
    );

    if cfg!(windows) {
        let vswhere = Path::new(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
        let msvc = vswhere.is_file()
            && output(
                &vswhere.to_string_lossy(),
                &[
                    "-latest",
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "installationPath",
                ],
            )
            .is_some_and(|p| !p.is_empty());
        report(
            msvc,
            "MSVC",
            if msvc {
                "C++ build tools found".into()
            } else {
                "Visual Studio Build Tools with the C++ workload are required".into()
            },
        );
    }

    let deny = has_cargo_subcommand("deny");
    println!(
        "{} cargo-deny: {}",
        if deny { "ok  " } else { "info" },
        if deny {
            "installed"
        } else {
            "optional locally (cargo install --locked cargo-deny), required in CI"
        }
    );
    let cov = has_cargo_subcommand("llvm-cov");
    println!(
        "{} cargo-llvm-cov: {}",
        if cov { "ok  " } else { "info" },
        if cov {
            "installed"
        } else {
            "optional, for cargo xtask coverage (rustup component add llvm-tools-preview, then cargo install --locked cargo-llvm-cov)"
        }
    );
    let nsis = output("makensis", &["/VERSION"]).or_else(|| {
        output(r"C:\Program Files (x86)\NSIS\makensis.exe", &["/VERSION"])
            .map(|v| format!("{v} (not in PATH)"))
    });
    println!(
        "{} NSIS: {}",
        if nsis.is_some() { "ok  " } else { "info" },
        nsis.unwrap_or_else(|| "optional, needed for the installer".into())
    );

    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("environment incomplete: {}", problems.join(", ")))
    }
}

/// Builds the development application and starts it as `nexora-dev.exe`:
/// another process name, window title, single-instance lock, secret store
/// and data folder than the installed application.
pub fn dev() -> Result<(), String> {
    cargo(&["build", "--package", "nexora-app"])?;
    let dir = root().join("target").join("debug");
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let dev = dir.join(format!("nexora-dev{exe}"));
    std::fs::copy(dir.join(format!("nexora{exe}")), &dev).map_err(|e| {
        format!(
            "cannot copy to {}: {e} (is nexora-dev already running?)",
            dev.display()
        )
    })?;
    Command::new(&dev)
        .current_dir(root())
        // Detached: cargo xtask dev ends while the application runs.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("cannot start {}: {e}", dev.display()))
}

#[cfg(test)]
mod tests {
    use super::git_version;

    #[test]
    fn reads_git_versions() {
        assert_eq!(git_version("git version 2.47.1.windows.1"), Some((2, 47)));
        assert_eq!(git_version("git version 2.39.0"), Some((2, 39)));
        assert_eq!(git_version("not git"), None);
    }
}
