//! `cargo xtask package`: the NSIS installer of the release build.

use std::path::PathBuf;
use std::process::Command;

use crate::tools;

/// Builds `nexora.exe` in release, then `target/release/nexora-<version>-x64-setup.exe`
/// (`--user`: a per-user installer, without administrator rights).
pub fn run(user: bool) -> Result<(), String> {
    let version = version()?;
    tools::cargo(&["build", "--release", "--locked", "--package", "nexora-app"])?;
    let out = installer(&version, user)?;
    println!("{}", out.display());
    Ok(())
}

/// The installer of the release build already in `target/release`.
pub fn installer(version: &str, user: bool) -> Result<PathBuf, String> {
    let root = tools::root();
    let binary = root.join("target").join("release").join("nexora.exe");
    let name = if user {
        format!("nexora-{version}-x64-user-setup.exe")
    } else {
        format!("nexora-{version}-x64-setup.exe")
    };
    let out = root.join("target").join("release").join(name);
    let mut cmd = Command::new(makensis()?);
    cmd.arg("/V2")
        .arg(format!("/DVERSION={}", numeric(version)))
        .arg(format!("/DBINARY={}", binary.display()))
        .arg(format!("/DOUTFILE={}", out.display()));
    if user {
        cmd.arg("/DSCOPE=user");
    }
    let status = cmd
        .arg("nexora.nsi")
        .current_dir(root.join("build").join("windows"))
        .status()
        .map_err(|e| format!("cannot run makensis: {e}"))?;
    if !status.success() {
        return Err("makensis failed".into());
    }
    Ok(out)
}

/// `makensis` from the `PATH`, else from its default folder.
fn makensis() -> Result<PathBuf, String> {
    if tools::output("makensis", &["/VERSION"]).is_some() {
        return Ok("makensis".into());
    }
    let default = PathBuf::from(r"C:\Program Files (x86)\NSIS\makensis.exe");
    if default.is_file() {
        return Ok(default);
    }
    Err("NSIS is not installed (winget install NSIS.NSIS)".into())
}

/// The version of `[workspace.package]` in the root `Cargo.toml`.
pub fn version() -> Result<String, String> {
    let text = std::fs::read_to_string(tools::root().join("Cargo.toml")).map_err(|e| e.to_string())?;
    let section = text
        .split("[workspace.package]")
        .nth(1)
        .ok_or("no [workspace.package] in Cargo.toml")?;
    section
        .lines()
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| l.trim().strip_prefix("version = \""))
        .and_then(|v| v.strip_suffix('"'))
        .map(str::to_string)
        .ok_or_else(|| "no version in [workspace.package]".into())
}

/// `1.2.3-beta.1` → `1.2.3`: NSIS version fields are numeric.
fn numeric(version: &str) -> &str {
    version.split(['-', '+']).next().unwrap_or(version)
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_the_numeric_version() {
        assert_eq!(super::numeric("1.2.3-beta.1"), "1.2.3");
        assert_eq!(super::numeric("0.0.0"), "0.0.0");
    }

    #[test]
    fn reads_the_workspace_version() {
        let version = super::version().unwrap();
        assert!(crate::version::Version::parse(&version).is_ok(), "{version}");
    }
}
