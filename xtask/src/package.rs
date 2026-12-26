//! `cargo xtask package`: the NSIS installer of the release build.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::tools;

/// Builds `nexora.exe` in release, then `target/release/nexora-<version>-x64-setup.exe`
/// (`--user`: a per-user installer, without administrator rights).
pub fn run(user: bool) -> Result<(), String> {
    let version = version()?;
    build()?;
    let out = installer(&version, user)?;
    println!("{}", out.display());
    Ok(())
}

/// `target/release/nexora-<version>-x64-portable.zip`: the program, and the
/// file that makes it keep its data beside itself.
pub fn portable() -> Result<(), String> {
    let version = version()?;
    build()?;
    let release = tools::root().join("target").join("release");
    sign(&release.join("nexora.exe"))?;
    let staging = release.join("portable");
    let folder = staging.join("NEXORA");
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(error)?;
    }
    std::fs::create_dir_all(&folder).map_err(error)?;
    std::fs::copy(release.join("nexora.exe"), folder.join("nexora.exe")).map_err(error)?;
    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
        std::fs::copy(tools::root().join(name), folder.join(name)).map_err(error)?;
    }
    std::fs::write(
        folder.join("nexora.portable"),
        "NEXORA keeps its data in the folder nexora-data, beside this file.\r\n\
         NEXORA garde ses données dans le dossier nexora-data, à côté de ce fichier.\r\n",
    )
    .map_err(error)?;
    let out = release.join(format!("nexora-{version}-x64-portable.zip"));
    if out.exists() {
        std::fs::remove_file(&out).map_err(error)?;
    }
    // The archiver of Windows: the one of Git does not write zip files.
    let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
        .join("tar.exe");
    tools::run(
        &tar.to_string_lossy(),
        &[
            "-a",
            "-c",
            "-f",
            &out.to_string_lossy(),
            "-C",
            &staging.to_string_lossy(),
            "NEXORA",
        ],
    )?;
    std::fs::remove_dir_all(&staging).map_err(error)?;
    println!("{}", out.display());
    Ok(())
}

/// The release build of `nexora.exe`: the same sources give the same file,
/// and the folders of this computer are not in it.
pub fn build() -> Result<(), String> {
    let home = |var: &str, name: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(name)))
    };
    let mut flags = vec!["-Clink-arg=/Brepro".to_string()];
    let mut trimmed = Vec::new();
    for (folder, name) in [
        (home("CARGO_HOME", ".cargo"), "cargo"),
        (
            tools::output("rustc", &["--print", "sysroot"]).map(PathBuf::from),
            "rust",
        ),
        (Some(tools::root()), "nexora"),
    ] {
        let Some(folder) = folder else { continue };
        flags.push(format!("--remap-path-prefix={}={name}", folder.display()));
        // The same for the grammars, written in C. A path with a space
        // would be cut by the `cc` crate.
        if !folder.to_string_lossy().contains(' ') {
            trimmed.push(format!("/d1trimfile:{}\\", folder.display()));
        }
    }
    let env = [
        ("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f")),
        ("CFLAGS_x86_64_pc_windows_msvc", trimmed.join(" ")),
        ("CXXFLAGS_x86_64_pc_windows_msvc", trimmed.join(" ")),
    ];
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    tools::cargo_with(
        &["build", "--release", "--locked", "--package", "nexora-app"],
        &env,
    )
}

/// Signs `file` with the certificate whose thumbprint is in
/// `NEXORA_SIGN_THUMBPRINT` (Windows certificate store, or a hardware key
/// shown there), with a timestamp. Without it, nothing is signed.
pub fn sign(file: &Path) -> Result<(), String> {
    let Some(command) = sign_command()? else {
        return Ok(());
    };
    let (program, args) = command.split_first().ok_or("no signing command")?;
    let path = file.to_string_lossy();
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    args.push(&path);
    tools::run(program, &args)
}

/// The signing command, to which the file is added; `None`: not signed.
fn sign_command() -> Result<Option<Vec<String>>, String> {
    let Some(thumbprint) = tools::publish_var("NEXORA_SIGN_THUMBPRINT") else {
        return Ok(None);
    };
    if thumbprint.len() != 40 || !thumbprint.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("NEXORA_SIGN_THUMBPRINT is not the SHA-1 thumbprint of a certificate".into());
    }
    let timestamp =
        tools::publish_var("NEXORA_SIGN_TIMESTAMP").unwrap_or_else(|| "http://timestamp.digicert.com".into());
    if timestamp.contains(['"', '\'', ' ']) {
        return Err("NEXORA_SIGN_TIMESTAMP is not an address".into());
    }
    let tool = signtool()?.to_string_lossy().into_owned();
    let args = [
        "sign",
        "/q",
        "/sha1",
        &thumbprint,
        "/fd",
        "SHA256",
        "/tr",
        &timestamp,
        "/td",
        "SHA256",
    ];
    Ok(Some(
        std::iter::once(tool).chain(args.map(str::to_string)).collect(),
    ))
}

/// `signtool.exe` of the newest Windows SDK.
fn signtool() -> Result<PathBuf, String> {
    let bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut found: Vec<PathBuf> = std::fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64").join("signtool.exe"))
        .filter(|f| f.is_file())
        .collect();
    found.sort();
    found
        .pop()
        .ok_or_else(|| "signtool.exe not found: install the Windows SDK".into())
}

/// The installer of the release build already in `target/release`, both
/// signed when a certificate is set.
pub fn installer(version: &str, user: bool) -> Result<PathBuf, String> {
    let root = tools::root();
    let binary = root.join("target").join("release").join("nexora.exe");
    let name = if user {
        format!("nexora-{version}-x64-user-setup.exe")
    } else {
        format!("nexora-{version}-x64-setup.exe")
    };
    let out = root.join("target").join("release").join(name);
    sign(&binary)?;
    let scope = if user { &["SCOPE=user"][..] } else { &[] };
    make(numeric(version), &binary, &out, scope)?;
    sign(&out)?;
    Ok(out)
}

/// Builds the installer `out` of `binary`, with more NSIS `defines`.
pub fn make(version: &str, binary: &Path, out: &Path, defines: &[&str]) -> Result<(), String> {
    let types = tools::root().join("target").join("open-types.nsh");
    std::fs::write(&types, crate::opens::nsis()).map_err(|e| format!("{}: {e}", types.display()))?;
    let mut cmd = Command::new(makensis()?);
    cmd.arg("/V2")
        .arg("/WX")
        // Without it, the script is read in the code page of the computer.
        .args(["/INPUTCHARSET", "UTF8"])
        .arg(format!("/DVERSION={version}"))
        .arg(format!("/DBINARY={}", binary.display()))
        .arg(format!("/DOUTFILE={}", out.display()))
        .arg(format!("/DTYPES={}", types.display()))
        .args(defines.iter().map(|d| format!("/D{d}")));
    if let Some(command) = sign_command()? {
        let quoted: Vec<String> = command.iter().map(|a| format!("\"{a}\"")).collect();
        cmd.arg(format!("/DSIGN={}", quoted.join(" ")));
    }
    let status = cmd
        .arg("nexora.nsi")
        .current_dir(tools::root().join("build").join("windows"))
        .status()
        .map_err(|e| format!("cannot run makensis: {e}"))?;
    if !status.success() {
        return Err("makensis failed".into());
    }
    Ok(())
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
pub fn numeric(version: &str) -> &str {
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
