//! The manifests of a version for the Windows Package Manager (`winget`),
//! ready to be proposed to its public catalogue. `release` writes them;
//! nothing sends them.

use std::path::Path;

use nexora_updates::manifest::{Installer, Installers};

/// What the catalogue calls the application.
const ID: &str = "NEXORA.NEXORA";
/// The key of the application in the installed programs of Windows
/// (`build/windows/nexora.nsi`).
const PRODUCT_CODE: &str = "NEXORANEXORA";
/// The version of the format.
const SCHEMA: &str = "1.10.0";

/// The three files of a version, whose installers are served under `url`.
fn manifests(version: &str, installers: &Installers, url: &str) -> [(String, String); 3] {
    let head = |kind: &str, body: &str| {
        format!(
            "# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{SCHEMA}.schema.json\n\
             PackageIdentifier: {ID}\n\
             PackageVersion: {version}\n\
             {body}\
             ManifestType: {kind}\n\
             ManifestVersion: {SCHEMA}\n"
        )
    };
    let installer = |scope: &str, installer: &Installer| {
        format!(
            "- Architecture: x64\n  Scope: {scope}\n  InstallerUrl: {}/{}\n  InstallerSha256: {}\n",
            url.trim_end_matches('/'),
            installer.file,
            installer.sha256.to_uppercase()
        )
    };
    let locale = |tag: &str, description: &str| {
        format!(
            "PackageLocale: {tag}\n\
             Publisher: NEXORA\n\
             PackageName: NEXORA\n\
             License: PolyForm Strict License 1.0.0\n\
             LicenseUrl: https://polyformproject.org/licenses/strict/1.0.0\n\
             ShortDescription: {description}\n"
        )
    };
    [
        (format!("{ID}.yaml"), head("version", "DefaultLocale: en-US\n")),
        (
            format!("{ID}.installer.yaml"),
            head(
                "installer",
                &format!(
                    "MinimumOSVersion: 10.0.17763.0\n\
                     InstallerType: nullsoft\n\
                     UpgradeBehavior: install\n\
                     ProductCode: {PRODUCT_CODE}\n\
                     Protocols:\n- nexora\n\
                     Dependencies:\n  PackageDependencies:\n  - PackageIdentifier: Git.Git\n    MinimumVersion: 2.30.0\n\
                     Installers:\n{}{}",
                    installer("user", &installers.user),
                    installer("machine", &installers.machine)
                ),
            ),
        ),
        (
            format!("{ID}.locale.en-US.yaml"),
            head(
                "defaultLocale",
                &locale("en-US", "Every development project of the computer in one place"),
            ),
        ),
    ]
}

/// Writes them in `<out>/winget`.
///
/// # Errors
///
/// They cannot be written.
pub fn write(version: &str, installers: &Installers, url: &str, out: &Path) -> Result<(), String> {
    let folder = out.join("winget");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for (name, text) in manifests(version, installers, url) {
        let file = folder.join(name);
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installers() -> Installers {
        let one = |file: &str, pair: &str| Installer {
            file: file.into(),
            size: 1,
            sha256: pair.repeat(32),
        };
        Installers {
            machine: one("nexora-1.0.0-x64-setup.exe", "ab"),
            user: one("nexora-1.0.0-x64-user-setup.exe", "cd"),
        }
    }

    #[test]
    fn each_installer_has_its_address_and_its_hash() {
        let files = manifests("1.0.0", &installers(), "https://example.com/nexora/");
        let text = &files[1].1;
        assert!(text.contains("InstallerUrl: https://example.com/nexora/nexora-1.0.0-x64-user-setup.exe"));
        assert!(text.contains(&"AB".repeat(32)));
        assert!(files.iter().all(|(_, t)| t.contains("PackageVersion: 1.0.0\n")));
    }

    #[test]
    #[ignore = "needs winget: cargo test -p xtask -- --ignored winget"]
    fn winget_accepts_them() {
        let out = crate::tools::root().join("target").join("winget-test");
        write("1.0.0", &installers(), "https://example.com/nexora", &out).unwrap();
        let folder = out.join("winget").display().to_string();
        let checked = crate::tools::run("winget", &["validate", "--manifest", &folder]);
        std::fs::remove_dir_all(out).unwrap();
        checked.unwrap();
    }
}
