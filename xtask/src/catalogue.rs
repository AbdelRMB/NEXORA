//! `cargo xtask extensions`: the extensions of `sdk/extensions`, compiled
//! and signed, and the catalogue the application reads
//! (`docs/PLUGINS.md`).

use std::path::{Path, PathBuf};

use nexora_plugins::{AuthorKey, Package};
use nexora_updates::catalogue::{self, Listed};
use nexora_updates::manifest::{Installer, Notes, SecretKey};
use nexora_updates::server::sha256_file;

use crate::{release, tools};

const TARGET: &str = "wasm32-unknown-unknown";

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Builds the files and the catalogue in `target/release/extensions/`
/// (or `--out <folder>`), signed with the key of the updates (or `--key
/// <file>`); `--publish` sends them to the update server.
pub fn extensions(args: &[String]) -> Result<(), String> {
    let key = match release::flag(args, "--key") {
        Some(file) => SecretKey::from_hex(&read(Path::new(&file))?).map_err(|e| e.to_string())?,
        None => release::signing_key()?,
    };
    let out = release::flag(args, "--out").map_or_else(
        || tools::root().join("target").join("release").join("extensions"),
        PathBuf::from,
    );
    let sdk = tools::root().join("sdk");
    let project = sdk.join("Cargo.toml");
    let project = project.to_str().ok_or("path is not UTF-8")?;
    tools::cargo(&[
        "build",
        "--release",
        "--locked",
        "--manifest-path",
        project,
        "--target",
        TARGET,
    ])?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let folders = std::fs::read_dir(sdk.join("extensions")).map_err(|e| e.to_string())?;
    let mut folders: Vec<PathBuf> = folders.flatten().map(|f| f.path()).collect();
    folders.sort();
    let code = sdk.join("target").join(TARGET).join("release");
    let listed = folders
        .iter()
        .map(|folder| pack(folder, &code, &key, &out))
        .collect::<Result<Vec<Listed>, String>>()?;
    let signed = catalogue::sign(listed.clone(), &key).map_err(|e| e.to_string())?;
    std::fs::write(out.join(catalogue::FILE), signed).map_err(|e| e.to_string())?;
    println!("{}: {} extensions", out.display(), listed.len());
    println!("public key: {}", key.public_key().to_hex());
    if args.iter().any(|a| a == "--publish") {
        publish(&listed, &key, &out)?;
    }
    Ok(())
}

/// Signs the extension of `folder` and describes it.
fn pack(folder: &Path, code: &Path, key: &SecretKey, out: &Path) -> Result<Listed, String> {
    let name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("extension without a name")?;
    let code = code.join(format!("{name}.wasm"));
    let code = std::fs::read(&code).map_err(|e| format!("{}: {e}", code.display()))?;
    let author = AuthorKey::from_hex(&key.to_hex()).ok_or("not a key")?;
    let file = Package::build(&read(&folder.join("manifest.json"))?, &code, &author)
        .map_err(|e| format!("{name}: {e} {:?}", e.params()))?;
    let manifest = Package::open(&file).map_err(|e| format!("{name}: {e}"))?.manifest;
    let listing: serde_json::Value =
        serde_json::from_str(&read(&folder.join("listing.json"))?).map_err(|e| format!("{name}: {e}"))?;
    let french = listing["fr"]
        .as_str()
        .ok_or_else(|| format!("{name}: no French description"))?;
    let file_name = format!("{}-{}.dwx", manifest.id, manifest.version);
    let target = out.join(&file_name);
    std::fs::write(&target, &file).map_err(|e| e.to_string())?;
    Ok(Listed {
        id: manifest.id.clone(),
        name: Notes {
            en: manifest.name.clone(),
            fr: manifest
                .titles
                .get(&manifest.id)
                .ok_or_else(|| format!("{name}: no French name"))?
                .get("fr")
                .to_string(),
        },
        version: manifest.version.to_string(),
        engine: manifest.engine.to_string(),
        author: manifest.author.clone(),
        description: Notes {
            en: manifest.description.clone(),
            fr: french.to_string(),
        },
        permissions: manifest.permissions.iter().map(ToString::to_string).collect(),
        file: Installer {
            file: file_name,
            size: file.len() as u64,
            sha256: sha256_file(&target).map_err(|e| e.to_string())?,
        },
        rating: None,
    })
}

/// Sends the files, then the catalogue: it never names a missing file.
fn publish(listed: &[Listed], key: &SecretKey, out: &Path) -> Result<(), String> {
    let embedded = read(&tools::root().join("build").join("update-key.pub"))?;
    if embedded.trim() != key.public_key().to_hex() {
        return Err("this key is not that of build/update-key.pub: the application would refuse it".into());
    }
    let target = tools::publish_var("NEXORA_PUBLISH_TARGET")
        .ok_or("NEXORA_PUBLISH_TARGET is not set (.env): host:/folder of the update server")?;
    let (host, dir) = release::parse_target(&target)?;
    for extension in listed {
        release::send(out, &extension.file.file, host, dir)?;
    }
    release::send(out, catalogue::FILE, host, dir)
}
