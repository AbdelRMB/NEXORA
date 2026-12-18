//! `cargo xtask keygen` and `cargo xtask release`: the signing key of the
//! updates and the files of a version to put on the update server
//! (ADR-0013, `docs/UPDATES.md`).

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nexora_secrets::{Secret, Store};
use nexora_updates::manifest::{self, Channel, Installer, Installers, Notes, Release, SecretKey};
use nexora_updates::server::sha256_file;

use crate::{package, tools};

/// Vault entry of the private key, on the computer that publishes.
const KEY_SERVICE: &str = "NEXORA-release";
const KEY_REF: &str = "release:update-signing-key";

fn public_key_file() -> PathBuf {
    tools::root().join("build").join("update-key.pub")
}

fn store() -> Store {
    Store::system_for(KEY_SERVICE)
}

/// Creates the signing key: private key in the Windows vault and in the
/// `--backup` file (outside the repository), public key in
/// `build/update-key.pub`, to commit.
pub fn keygen(args: &[String]) -> Result<(), String> {
    let backup =
        flag(args, "--backup").ok_or("usage: cargo xtask keygen --backup <file outside the repository>")?;
    let backup = std::path::absolute(&backup).map_err(|e| e.to_string())?;
    if backup.starts_with(tools::root()) {
        return Err("the backup must be outside the repository".into());
    }
    if store().get(KEY_REF).is_ok() {
        return Err(format!(
            "a signing key already exists in the Windows vault ({KEY_SERVICE}); the installed versions only accept it"
        ));
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no randomness: {e}"))?;
    let key = SecretKey::from_bytes(&bytes);
    bytes.fill(0);
    if let Some(dir) = backup.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&backup, format!("{}\n", key.to_hex()))
        .map_err(|e| format!("{}: {e}", backup.display()))?;
    store()
        .set(KEY_REF, &Secret::new(key.to_hex()))
        .map_err(|e| format!("Windows vault: {e}"))?;
    std::fs::write(public_key_file(), format!("{}\n", key.public_key().to_hex()))
        .map_err(|e| e.to_string())?;
    println!(
        "private key: Windows vault ({KEY_SERVICE}) and {}",
        backup.display()
    );
    println!("public key:  {} (commit it)", public_key_file().display());
    println!(
        "Keep the backup somewhere safe: losing the key means no update can reach the installed versions."
    );
    Ok(())
}

/// Builds both installers of the workspace version and writes them with
/// the signed manifest(s) into `target/release/update/`.
pub fn release(args: &[String]) -> Result<(), String> {
    let version = package::version()?;
    let pre = version.contains('-');
    let channel = match flag(args, "--channel").as_deref() {
        Some("beta") => Channel::Beta,
        Some("stable") | None if !pre => Channel::Stable,
        Some("stable") | None => return Err(format!("{version} is a pre-release: use --channel beta")),
        Some(other) => return Err(format!("unknown channel {other} (stable or beta)")),
    };
    if tools::build_var("NEXORA_UPDATE_URL").is_none() {
        return Err("NEXORA_UPDATE_URL is not set (.env): this version would never look for updates".into());
    }
    let key = signing_key()?;
    let embedded = std::fs::read_to_string(public_key_file())
        .map_err(|_| "no build/update-key.pub: run cargo xtask keygen")?;
    if embedded.trim() != key.public_key().to_hex() {
        return Err("build/update-key.pub does not match the key of the vault".into());
    }
    let notes = Notes {
        en: read_notes(args, "--notes-en")?,
        fr: read_notes(args, "--notes-fr")?,
    };
    tools::cargo(&["build", "--release", "--locked", "--package", "nexora-app"])?;
    let out = tools::root().join("target").join("release").join("update");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let machine = publish_installer(&package::installer(&version, false)?, &out)?;
    let user = publish_installer(&package::installer(&version, true)?, &out)?;
    let release = Release {
        version: version.clone(),
        channel,
        date: today(),
        notes,
        installers: Installers { machine, user },
    };
    let signed = manifest::sign(&release, &key).map_err(|e| e.to_string())?;
    manifest::open(signed.as_bytes(), &key.public_key()).map_err(|e| e.to_string())?;
    // A release reaches both channels; a pre-release only the beta one.
    let files: &[&str] = match channel {
        Channel::Stable => &["latest.json", "beta.json"],
        Channel::Beta => &["beta.json"],
    };
    for file in files {
        std::fs::write(out.join(file), &signed).map_err(|e| e.to_string())?;
    }
    println!("{}", out.display());
    println!("Upload the installers first, then {}.", files.join(" and "));
    Ok(())
}

fn signing_key() -> Result<SecretKey, String> {
    let secret = store()
        .get(KEY_REF)
        .map_err(|_| "no signing key in the Windows vault: run cargo xtask keygen (or restore it)")?;
    SecretKey::from_hex(secret.reveal()).map_err(|e| e.to_string())
}

fn publish_installer(path: &Path, out: &Path) -> Result<Installer, String> {
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("installer without a name")?
        .to_string();
    let target = out.join(&file);
    std::fs::copy(path, &target).map_err(|e| e.to_string())?;
    Ok(Installer {
        size: std::fs::metadata(&target).map_err(|e| e.to_string())?.len(),
        sha256: sha256_file(&target).map_err(|e| e.to_string())?,
        file,
    })
}

fn read_notes(args: &[String], name: &str) -> Result<String, String> {
    match flag(args, name) {
        Some(path) => std::fs::read_to_string(&path)
            .map(|t| t.trim().to_string())
            .map_err(|e| format!("{path}: {e}")),
        None => Ok(String::new()),
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// Today in UTC, `YYYY-MM-DD`.
fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil(i64::try_from(secs / 86_400).unwrap_or(0))
}

/// The date of a day counted from 1970-01-01 (H. Hinnant's algorithm).
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_are_civil() {
        assert_eq!(super::civil(0), "1970-01-01");
        assert_eq!(super::civil(20_805), "2026-12-18");
        assert_eq!(super::civil(11_016), "2000-02-29");
    }

    #[test]
    fn flags_take_their_value() {
        let args: Vec<String> = ["--channel", "beta"].map(String::from).into();
        assert_eq!(super::flag(&args, "--channel").as_deref(), Some("beta"));
        assert_eq!(super::flag(&args, "--notes-en"), None);
    }
}
