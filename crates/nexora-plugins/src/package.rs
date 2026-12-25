//! The file of an extension (`.dwx`): its manifest and its code, signed by
//! its author.
//!
//! ```text
//! NXEXT1\n | length, manifest | length, code | public key (32) | signature (64)
//! ```
//!
//! The lengths take four bytes, the least significant first. The ed25519
//! signature covers all that stands before it. The key says that two
//! versions come from the same author, not who that is.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use nexora_core::{AppError, ErrorCode};
use sha2::{Digest, Sha256};

use crate::manifest::{MAX_BYTES, Manifest, Point};
use crate::permission::Permission;
use crate::runtime::Program;

/// Extension of the files.
pub const FILE_EXTENSION: &str = "dwx";
/// Largest file read.
pub const MAX_FILE: usize = 8 * 1024 * 1024;

const MAGIC: &[u8] = b"NXEXT1\n";
const KEY: usize = 32;
const SIGNATURE: usize = 64;
/// Identifiers kept for the modules of the application.
const RESERVED: &str = "com.nexora.";

/// An extension read from its file, its signature and its content checked.
#[derive(Clone, Debug)]
pub struct Package {
    /// What it declares.
    pub manifest: Manifest,
    /// Its code.
    pub program: Program,
    key: [u8; KEY],
}

fn invalid(reason: &'static str) -> AppError {
    AppError::new(ErrorCode::PluginInvalid).param("reason", reason)
}

/// The key of an author, which signs their extensions.
pub struct AuthorKey(SigningKey);

impl std::fmt::Debug for AuthorKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthorKey(..)")
    }
}

impl AuthorKey {
    /// From 32 random bytes.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; KEY]) -> Self {
        Self(SigningKey::from_bytes(bytes))
    }

    /// From its 64 hexadecimal digits.
    #[must_use]
    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes: [u8; KEY] = hex::decode(text.trim()).ok()?.try_into().ok()?;
        Some(Self::from_bytes(&bytes))
    }

    /// Its 64 hexadecimal digits: a secret.
    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0.to_bytes())
    }
}

/// A key as it is shown: the start of its SHA-256, by groups of four.
fn fingerprint(key: &[u8; KEY]) -> String {
    let digest = hex::encode(Sha256::digest(key));
    let groups: Vec<&str> = (0..32).step_by(4).filter_map(|i| digest.get(i..i + 4)).collect();
    groups.join(" ")
}

/// Takes `length` bytes off the start of `rest`.
fn cut<'a>(rest: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (part, after) = rest.split_at_checked(length)?;
    *rest = after;
    Some(part)
}

/// Takes a part with its length in front.
fn part<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length: [u8; 4] = cut(rest, 4)?.try_into().ok()?;
    cut(rest, usize::try_from(u32::from_le_bytes(length)).ok()?)
}

/// What is offered to the extensions of this version.
const fn offered(permission: &Permission) -> bool {
    !matches!(
        permission,
        Permission::GitWrite | Permission::GitHubRead | Permission::GitHubWrite | Permission::TerminalCreate
    )
}

/// What a manifest of the application may do, and one from a file may not.
fn check(manifest: &Manifest) -> Result<(), AppError> {
    if manifest.id.starts_with(RESERVED) {
        return Err(invalid("id"));
    }
    if !manifest.permissions.iter().all(offered) {
        return Err(invalid("permissions"));
    }
    // An identifier of the application, taken over, would hide what it
    // names; the ones of an extension are under its own.
    let own = format!("{}.", manifest.id);
    let named = Point::ALL.into_iter().all(|point| {
        manifest.contributes.at(point).iter().all(|id| {
            matches!(point, Point::View | Point::Command)
                && id.starts_with(&own)
                && manifest.titles.contains_key(id)
        })
    });
    if named {
        Ok(())
    } else {
        Err(invalid("contributes"))
    }
}

impl Package {
    /// Reads a file.
    ///
    /// # Errors
    ///
    /// `PLUGIN_INVALID` (`reason`: `size`, `format`, `signature`,
    /// `manifest`, `id`, `permissions`, `contributes`, `module`),
    /// `PLUGIN_INCOMPATIBLE`.
    pub fn open(file: &[u8]) -> Result<Self, AppError> {
        if file.len() > MAX_FILE {
            return Err(invalid("size"));
        }
        let (signed, signature) = file
            .split_last_chunk::<SIGNATURE>()
            .ok_or_else(|| invalid("format"))?;
        let mut rest = signed.strip_prefix(MAGIC).ok_or_else(|| invalid("format"))?;
        let manifest = part(&mut rest).ok_or_else(|| invalid("format"))?;
        let code = part(&mut rest).ok_or_else(|| invalid("format"))?;
        let key: [u8; KEY] = rest.try_into().map_err(|_| invalid("format"))?;
        VerifyingKey::from_bytes(&key)
            .and_then(|k| k.verify_strict(signed, &Signature::from_bytes(signature)))
            .map_err(|_| invalid("signature"))?;

        let text = std::str::from_utf8(manifest).map_err(|_| invalid("manifest"))?;
        let manifest = Manifest::parse(text).map_err(|e| invalid("manifest").with_cause(format!("{e:?}")))?;
        if !manifest.compatible() {
            return Err(
                AppError::new(ErrorCode::PluginIncompatible).param("engine", manifest.engine.to_string())
            );
        }
        check(&manifest)?;
        Ok(Self {
            manifest,
            program: Program::new(code)?,
            key,
        })
    }

    /// Writes and signs a file. What is wrong in it is told now, not to its
    /// users.
    ///
    /// # Errors
    ///
    /// Those of [`Package::open`].
    pub fn build(manifest: &str, code: &[u8], key: &AuthorKey) -> Result<Vec<u8>, AppError> {
        if manifest.len() > MAX_BYTES || code.len() > MAX_FILE {
            return Err(invalid("size"));
        }
        let mut file = MAGIC.to_vec();
        for part in [manifest.as_bytes(), code] {
            let length = u32::try_from(part.len()).map_err(|_| invalid("size"))?;
            file.extend(length.to_le_bytes());
            file.extend(part);
        }
        file.extend(key.0.verifying_key().to_bytes());
        let signature = key.0.sign(&file);
        file.extend(signature.to_bytes());
        Self::open(&file)?;
        Ok(file)
    }

    /// The key of its author, as it is shown.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.key)
    }

    /// Whether it may replace `current`: the same author, and not an older
    /// version.
    ///
    /// # Errors
    ///
    /// `PLUGIN_INVALID` (`author`, `version`).
    pub fn replaces(&self, current: &Package) -> Result<(), AppError> {
        if self.key != current.key {
            return Err(invalid("author"));
        }
        if self.manifest.version < current.manifest.version {
            return Err(invalid("version"));
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(crate) fn key(n: u8) -> AuthorKey {
        AuthorKey::from_bytes(&[n; 32])
    }

    pub(crate) fn manifest() -> Value {
        json!({
            "id": "com.example.hello", "name": "Hello", "version": "1.2.0", "engine": "^1.1",
            "description": "Says hello.", "author": "Example", "license": "MIT",
            "permissions": ["projects:read", "storage:own"],
            "contributes": { "commands": ["com.example.hello.say"] },
            "titles": { "com.example.hello.say": { "en": "Say hello", "fr": "Dire bonjour" } }
        })
    }

    /// Answers with the event it was given.
    pub(crate) fn echo() -> Vec<u8> {
        wat::parse_str(
            r#"(module
                (import "nexora" "read" (func $read (param i32)))
                (import "nexora" "answer" (func $answer (param i32 i32)))
                (memory (export "memory") 1)
                (func (export "nexora_run") (param $n i32)
                    (call $read (i32.const 0))
                    (call $answer (i32.const 0) (local.get $n))))"#,
        )
        .unwrap()
    }

    fn reason(result: Result<impl std::fmt::Debug, AppError>) -> String {
        let e = result.unwrap_err();
        assert_eq!(e.code(), ErrorCode::PluginInvalid);
        e.params()["reason"].clone()
    }

    fn with(field: &str, value: Value) -> Result<Vec<u8>, AppError> {
        let mut m = manifest();
        m[field] = value;
        Package::build(&m.to_string(), &echo(), &key(1))
    }

    #[test]
    fn a_file_is_written_and_read() {
        let file = Package::build(&manifest().to_string(), &echo(), &key(1)).unwrap();
        let package = Package::open(&file).unwrap();
        assert_eq!(package.manifest.id, "com.example.hello");
        assert_eq!(package.fingerprint().len(), 39);
        let hex = key(1).to_hex();
        assert_eq!(AuthorKey::from_hex(&hex).unwrap().to_hex(), hex);
        assert!(AuthorKey::from_hex("12").is_none());
    }

    #[test]
    fn a_file_changed_anywhere_is_refused() {
        let file = Package::build(&manifest().to_string(), &echo(), &key(1)).unwrap();
        for at in 0..file.len() {
            let mut changed = file.clone();
            changed[at] ^= 1;
            assert!(Package::open(&changed).is_err(), "byte {at}");
        }
        for length in 0..file.len() {
            assert!(Package::open(&file[..length]).is_err(), "cut at {length}");
        }
        let mut longer = file;
        longer.push(0);
        assert!(Package::open(&longer).is_err());
        assert_eq!(reason(Package::open(&vec![0; MAX_FILE + 1])), "size");
    }

    #[test]
    fn a_file_takes_nothing_over_from_the_application() {
        assert_eq!(reason(with("id", json!("com.nexora.git"))), "id");
        assert_eq!(reason(with("permissions", json!(["git:write"]))), "permissions");
        for contributes in [
            json!({ "views": ["projects"] }),
            json!({ "commands": ["com.example.hello.other"] }),
            json!({ "widgets": ["com.example.hello.say"] }),
        ] {
            assert_eq!(reason(with("contributes", contributes)), "contributes");
        }
        assert_eq!(reason(with("name", json!(""))), "manifest");
        assert_eq!(
            with("engine", json!("^2")).unwrap_err().code(),
            ErrorCode::PluginIncompatible
        );
    }

    #[test]
    fn only_the_same_author_updates_it() {
        let made = |version: &str, author: u8| {
            let mut m = manifest();
            m["version"] = json!(version);
            Package::open(&Package::build(&m.to_string(), &echo(), &key(author)).unwrap()).unwrap()
        };
        let current = made("1.2.0", 1);
        made("1.3.0", 1).replaces(&current).unwrap();
        made("1.2.0", 1).replaces(&current).unwrap();
        assert_eq!(reason(made("1.3.0", 2).replaces(&current)), "author");
        assert_eq!(reason(made("1.1.0", 1).replaces(&current)), "version");
    }
}
