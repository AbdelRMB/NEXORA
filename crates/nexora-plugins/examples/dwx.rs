//! Makes the file of an extension.
//!
//! ```text
//! dwx keygen <key file>
//! dwx pack <manifest.json> <code.wasm> <key file> <out.dwx>
//! dwx check <file.dwx>
//! ```

#![allow(clippy::print_stdout, reason = "a command line tool")]

use nexora_plugins::{AuthorKey, Package};

fn read(file: &str) -> Result<Vec<u8>, String> {
    std::fs::read(file).map_err(|e| format!("{file}: {e}"))
}

fn text(file: &str) -> Result<String, String> {
    String::from_utf8(read(file)?).map_err(|_| format!("{file}: not text"))
}

/// Writes a file that does not exist yet.
fn write_new(file: &str, content: &[u8]) -> Result<(), String> {
    use std::io::Write;
    std::fs::File::create_new(file)
        .and_then(|mut f| f.write_all(content))
        .map_err(|e| format!("{file}: {e}"))
}

/// The error, with what is wrong and where.
fn explain(e: &nexora_core::AppError) -> String {
    format!("{e} {:?} {:?}", e.params(), std::error::Error::source(e))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["keygen", file] => {
            let mut bytes = [0; 32];
            getrandom::fill(&mut bytes).map_err(|e| format!("no randomness: {e}"))?;
            write_new(file, AuthorKey::from_bytes(&bytes).to_hex().as_bytes())?;
            println!("{file}: keep it secret, and safe: without it, no update can be made");
        }
        ["pack", manifest, code, key, out] => {
            let key = AuthorKey::from_hex(&text(key)?).ok_or("not a key")?;
            let file = Package::build(&text(manifest)?, &read(code)?, &key).map_err(|e| explain(&e))?;
            std::fs::write(out, &file).map_err(|e| format!("{out}: {e}"))?;
            println!("{out}: {} bytes", file.len());
        }
        ["check", file] => {
            let package = Package::open(&read(file)?).map_err(|e| explain(&e))?;
            println!("{} {}", package.manifest.id, package.manifest.version);
            println!("key of the author: {}", package.fingerprint());
            for permission in &package.manifest.permissions {
                println!("asks for: {permission}");
            }
        }
        _ => {
            return Err("usage: dwx keygen <key> | pack <manifest> <code> <key> <out> | check <file>".into());
        }
    }
    Ok(())
}
