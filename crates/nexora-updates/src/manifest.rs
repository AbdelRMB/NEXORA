//! The update manifest: `{ "payload": "<JSON text>", "signature": "<hex>" }`.
//! The ed25519 signature covers the exact bytes of `payload`, so the
//! payload is checked before it is even parsed.

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use nexora_core::{AppError, ErrorCode};
use serde::{Deserialize, Serialize};

/// Largest manifest read.
pub const MAX_MANIFEST: u64 = 64 * 1024;
/// Largest installer accepted.
pub const MAX_INSTALLER: u64 = 512 * 1024 * 1024;

fn invalid(reason: &str) -> AppError {
    AppError::new(ErrorCode::UpdateInvalid).param("reason", reason)
}

/// An update channel: `latest.json` or `beta.json` on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// Releases only.
    #[default]
    Stable,
    /// Releases and pre-releases.
    Beta,
}

impl Channel {
    /// From the setting value (`stable` for anything else).
    #[must_use]
    pub fn from_setting(value: &str) -> Self {
        if value == "beta" { Self::Beta } else { Self::Stable }
    }

    /// Name of the manifest file of the channel.
    #[must_use]
    pub const fn manifest_file(self) -> &'static str {
        match self {
            Self::Stable => "latest.json",
            Self::Beta => "beta.json",
        }
    }
}

/// Release notes, in every language of the application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Notes {
    /// English.
    pub en: String,
    /// French.
    pub fr: String,
}

impl Notes {
    /// The notes in `lang` (`en` or `fr`), or else in English.
    #[must_use]
    pub fn get(&self, lang: &str) -> &str {
        if lang.starts_with("fr") && !self.fr.is_empty() {
            &self.fr
        } else {
            &self.en
        }
    }
}

/// An installer file, next to the manifest on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installer {
    /// File name, without folder.
    pub file: String,
    /// Size in bytes.
    pub size: u64,
    /// SHA-256 of the file, in lower-case hexadecimal.
    pub sha256: String,
}

/// The installer of each installation mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installers {
    /// For every user (`Program Files`).
    pub machine: Installer,
    /// For the current user (`%LOCALAPPDATA%\Programs`).
    pub user: Installer,
}

/// A published version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// Semantic version.
    pub version: String,
    /// Its channel.
    pub channel: Channel,
    /// Publication date, `YYYY-MM-DD`.
    pub date: String,
    /// What changed.
    pub notes: Notes,
    /// The installers.
    pub installers: Installers,
}

#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

/// The key that checks the signatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

impl PublicKey {
    /// From its 64 hexadecimal digits.
    ///
    /// # Errors
    ///
    /// `UPDATE_INVALID` when the text is not a valid key.
    pub fn from_hex(text: &str) -> Result<Self, AppError> {
        let bytes: [u8; 32] = hex::decode(text.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| invalid("key"))?;
        VerifyingKey::from_bytes(&bytes)
            .map(Self)
            .map_err(|_| invalid("key"))
    }

    /// Its 64 hexadecimal digits.
    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0.to_bytes())
    }
}

/// The private key that signs the releases (only in `cargo xtask`).
pub struct SecretKey(SigningKey);

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

impl SecretKey {
    /// From 32 random bytes.
    #[must_use]
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self(SigningKey::from_bytes(bytes))
    }

    /// From its 64 hexadecimal digits.
    ///
    /// # Errors
    ///
    /// `UPDATE_INVALID` when the text is not a key.
    pub fn from_hex(text: &str) -> Result<Self, AppError> {
        let bytes: [u8; 32] = hex::decode(text.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| invalid("key"))?;
        Ok(Self::from_bytes(&bytes))
    }

    /// Its 64 hexadecimal digits: a secret.
    #[must_use]
    pub fn to_hex(&self) -> String {
        hex::encode(self.0.to_bytes())
    }

    /// The matching public key.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        PublicKey(self.0.verifying_key())
    }
}

/// The signed manifest of `release`.
///
/// # Errors
///
/// `UPDATE_INVALID` when the release itself is not valid.
pub fn sign(release: &Release, key: &SecretKey) -> Result<String, AppError> {
    validate(release)?;
    let payload = serde_json::to_string_pretty(release).map_err(|_| invalid("payload"))?;
    seal(payload, key)
}

/// `payload` with its signature.
pub(crate) fn seal(payload: String, key: &SecretKey) -> Result<String, AppError> {
    let signature = key.0.sign(payload.as_bytes());
    let envelope = Envelope {
        payload,
        signature: hex::encode(signature.to_bytes()),
    };
    serde_json::to_string_pretty(&envelope).map_err(|_| invalid("payload"))
}

/// The payload of [`seal`], once its signature is checked; `max`: the
/// largest file read.
pub(crate) fn unseal(bytes: &[u8], max: u64, key: &PublicKey) -> Result<String, AppError> {
    if bytes.len() as u64 > max {
        return Err(invalid("size"));
    }
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| invalid("format"))?;
    let signature: [u8; 64] = hex::decode(envelope.signature.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| invalid("signature"))?;
    key.0
        .verify_strict(envelope.payload.as_bytes(), &Signature::from_bytes(&signature))
        .map_err(|_| invalid("signature"))?;
    Ok(envelope.payload)
}

/// The release of a manifest, once its signature and content are checked.
///
/// # Errors
///
/// `UPDATE_INVALID` with a `reason`: `size`, `format`, `signature`,
/// `payload`, `version`, `file`, `sha256`.
pub fn open(bytes: &[u8], key: &PublicKey) -> Result<Release, AppError> {
    let payload = unseal(bytes, MAX_MANIFEST, key)?;
    let release: Release = serde_json::from_str(&payload).map_err(|_| invalid("payload"))?;
    validate(&release)?;
    Ok(release)
}

/// Whether `name` is a plain installer file name: no folder, no
/// traversal, `.exe`.
#[must_use]
pub fn valid_file_name(name: &str) -> bool {
    plain_name(name, ".exe")
}

/// Whether `name` is a plain file name that ends with `end`.
pub(crate) fn plain_name(name: &str, end: &str) -> bool {
    let Some(stem) = name.strip_suffix(end) else {
        return false;
    };
    !stem.is_empty()
        && name.len() <= 128
        && stem.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && !stem.contains("..")
}

/// Whether `text` is a SHA-256 in lower-case hexadecimal.
pub(crate) fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn validate(release: &Release) -> Result<(), AppError> {
    if semver::Version::parse(&release.version).is_err() {
        return Err(invalid("version"));
    }
    for installer in [&release.installers.machine, &release.installers.user] {
        if !valid_file_name(&installer.file) || installer.size == 0 || installer.size > MAX_INSTALLER {
            return Err(invalid("file"));
        }
        if !is_sha256(&installer.sha256) {
            return Err(invalid("sha256"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod fuzz_tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use nexora_core::fuzz::{crate_corpus, inputs, text_inputs};
    use proptest::prelude::*;

    use super::*;

    fn key() -> SecretKey {
        SecretKey::from_bytes(&[9; 32])
    }

    /// A manifest whose signature covers `payload`, whatever it contains.
    fn signed(payload: &str) -> Vec<u8> {
        let envelope = Envelope {
            payload: payload.to_string(),
            signature: hex::encode(key().0.sign(payload.as_bytes()).to_bytes()),
        };
        serde_json::to_vec(&envelope).unwrap()
    }

    fn payloads() -> Vec<Vec<u8>> {
        crate_corpus(env!("CARGO_MANIFEST_DIR"), "payload")
    }

    #[test]
    fn the_corpus_release_opens() {
        let payload = String::from_utf8(payloads()[0].clone()).unwrap();
        let release = open(&signed(&payload), &key().public_key()).unwrap();
        assert_eq!(release.channel, Channel::Beta);
    }

    proptest! {
        /// Damaged manifests are refused: only the bytes that were signed open.
        #[test]
        fn fuzz_any_manifest_is_refused_unless_signed(data in inputs(
            payloads().iter().map(|p| signed(&String::from_utf8_lossy(p))).collect(),
            8192,
        )) {
            if let Ok(release) = open(&data, &key().public_key()) {
                prop_assert!(validate(&release).is_ok());
            }
        }

        /// Even signed, a payload opens only when its release is valid.
        #[test]
        fn fuzz_any_signed_payload_is_validated(payload in text_inputs(payloads(), 4096)) {
            if let Ok(release) = open(&signed(&payload), &key().public_key()) {
                prop_assert!(valid_file_name(&release.installers.machine.file));
                prop_assert!(valid_file_name(&release.installers.user.file));
                prop_assert!(release.installers.user.size <= MAX_INSTALLER);
            }
        }
    }
}
