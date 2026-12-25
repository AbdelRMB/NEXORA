//! Embeds the public key of the updates: `NEXORA_UPDATE_PUBLIC_KEY`, or
//! else the `build/update-key.pub` file of the repository (written by
//! `cargo xtask keygen`). Without one, the build never installs an update.
//! And `build/extensions-key.pub`, that of the extensions accepted on the
//! site, which signs no update.

use std::path::Path;

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let build = Path::new(&manifest).join("../../build");
    println!("cargo:rerun-if-changed={}", build.display());
    println!("cargo:rerun-if-env-changed=NEXORA_UPDATE_PUBLIC_KEY");
    println!("cargo:rerun-if-env-changed=NEXORA_UPDATE_URL");
    let key = std::env::var("NEXORA_UPDATE_PUBLIC_KEY")
        .ok()
        .or_else(|| std::fs::read_to_string(build.join("update-key.pub")).ok())
        .unwrap_or_default();
    let key: String = key.trim().chars().filter(char::is_ascii_hexdigit).collect();
    println!("cargo:rustc-env=NEXORA_UPDATE_KEY_EMBEDDED={key}");
    let key = std::fs::read_to_string(build.join("extensions-key.pub")).unwrap_or_default();
    println!("cargo:rustc-env=NEXORA_EXTENSIONS_KEY_EMBEDDED={}", key.trim());
}
