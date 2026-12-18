//! Embeds the icon and the version information in `nexora.exe`.
//!
//! GPUI loads the icon of resource 1 for its windows; Explorer, the
//! shortcuts and *Apps & features* show it and the version.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a failing build script stops the build"
)]

fn main() {
    println!("cargo::rerun-if-changed=resources/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env("CARGO_PKG_VERSION");
    let numbers = numeric(&version);
    let dir = std::path::PathBuf::from(env("CARGO_MANIFEST_DIR")).join("resources");
    let icon = dir.join("icon.ico").display().to_string().replace('\\', "\\\\");
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "NEXORA"
      VALUE "FileDescription", "NEXORA"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "nexora"
      VALUE "LegalCopyright", "(c) 2026 NEXORA"
      VALUE "OriginalFilename", "nexora.exe"
      VALUE "ProductName", "NEXORA"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let out = std::path::PathBuf::from(env("OUT_DIR")).join("nexora.rc");
    std::fs::write(&out, rc).expect("write nexora.rc");
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .expect("compile the resources of nexora.exe");
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is set by Cargo"))
}

/// `1.2.3-beta.1` → `1,2,3,0`: the numeric version of a resource.
fn numeric(version: &str) -> String {
    let core = version.split(['-', '+']).next().unwrap_or("0");
    let mut parts: Vec<String> = core
        .split('.')
        .map(|p| p.parse::<u16>().unwrap_or(0).to_string())
        .collect();
    parts.resize(4, "0".into());
    parts.join(",")
}
