//! `cargo xtask sbom`: the list of what `nexora.exe` is made of, in the
//! `CycloneDX` 1.6 format, published beside each version.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::licenses::Crate;
use crate::{licenses, package, tools};

/// The inventory of `version`: the crates linked into the application, with
/// the licence and the fingerprint `Cargo.lock` holds.
fn document(version: &str, crates: &[Crate], lock: &str) -> Value {
    let components: Vec<Value> = crates
        .iter()
        .map(|c| {
            let purl = format!("pkg:cargo/{}@{}", c.name, c.version);
            let mut component = json!({
                "type": "library",
                "bom-ref": purl,
                "name": c.name,
                "version": c.version,
                "purl": purl,
                "licenses": [{ "expression": c.license.replace('/', " OR ") }],
            });
            if let Some(hash) = checksum(lock, &c.name, &c.version) {
                component["hashes"] = json!([{ "alg": "SHA-256", "content": hash }]);
            }
            if c.source.starts_with("https://") {
                component["externalReferences"] = json!([{ "type": "vcs", "url": c.source }]);
            }
            component
        })
        .collect();
    json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "bom-ref": format!("nexora@{version}"),
                "name": "NEXORA",
                "version": version,
            }
        },
        "components": components,
    })
}

/// The SHA-256 of a crate in the text of `Cargo.lock`.
fn checksum<'a>(lock: &'a str, name: &str, version: &str) -> Option<&'a str> {
    let value = |block: &'a str, key: &str| {
        block
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(" = \"")?.strip_suffix('"'))
    };
    lock.split("[[package]]")
        .find(|b| value(b, "name") == Some(name) && value(b, "version") == Some(version))
        .and_then(|b| value(b, "checksum"))
}

/// Writes `target/release/nexora-<version>.cdx.json`.
pub fn write() -> Result<PathBuf, String> {
    let version = package::version()?;
    let lock = std::fs::read_to_string(tools::root().join("Cargo.lock"))
        .map_err(|e| format!("Cargo.lock: {e}"))?
        .replace("\r\n", "\n");
    let document = document(&version, &licenses::current()?, &lock);
    let dir = tools::root().join("target").join("release");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("nexora-{version}.cdx.json"));
    let text = serde_json::to_string_pretty(&document).map_err(|e| e.to_string())?;
    std::fs::write(&file, text + "\n").map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_crate_has_its_licence_and_its_fingerprint() {
        let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\nchecksum = \"old\"\n\n\
                    [[package]]\nname = \"a\"\nversion = \"2.0.0\"\nsource = \"registry\"\nchecksum = \"abc\"\n";
        let krate = |version: &str| Crate {
            name: "a".into(),
            version: version.into(),
            license: "MIT/Apache-2.0".into(),
            source: "https://example.org/a".into(),
        };
        let doc = document("1.2.3", &[krate("2.0.0"), krate("3.0.0")], lock);
        assert_eq!(doc["metadata"]["component"]["version"], "1.2.3");
        let first = &doc["components"][0];
        assert_eq!(first["purl"], "pkg:cargo/a@2.0.0");
        assert_eq!(first["licenses"][0]["expression"], "MIT OR Apache-2.0");
        assert_eq!(first["hashes"][0]["content"], "abc");
        assert_eq!(first["externalReferences"][0]["url"], "https://example.org/a");
        assert!(doc["components"][1]["hashes"].is_null());
    }
}
