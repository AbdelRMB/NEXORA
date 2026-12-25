//! The key of a space, and what it encrypts.

use chacha20poly1305::aead::{Aead, Generate, Key as AeadKey, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use nexora_core::{AppError, ErrorCode};
use nexora_secrets::Secret;

/// The first bytes of a file.
const MAGIC: &[u8] = b"NXSYNC1\n";
const NONCE: usize = 24;
/// Without the letters read as digits.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 256 bits of key and 24 of control, five by five.
const CHARS: usize = 56;

/// The key shared by the computers of a space. Made by NEXORA, never chosen
/// by the user: a password could be guessed from the files.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 32]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

/// Tells a mistake of typing from another key. Not a protection.
fn control(key: &[u8; 32]) -> [u8; 3] {
    // FNV-1a.
    let hash = key.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    let bytes = (hash ^ (hash >> 32)).to_le_bytes();
    [bytes[0], bytes[1], bytes[2]]
}

impl Key {
    /// A new key.
    #[must_use]
    pub fn new() -> Self {
        // Those of the system.
        Self(AeadKey::<XChaCha20Poly1305>::generate().into())
    }

    /// The key as the user copies it to another computer.
    #[must_use]
    pub fn text(&self) -> Secret {
        let mut bytes = self.0.to_vec();
        bytes.extend(control(&self.0));
        let mut out = String::with_capacity(CHARS + CHARS / 8);
        for i in 0..CHARS {
            if i > 0 && i % 8 == 0 {
                out.push('-');
            }
            let value = (0..5).fold(0, |v, bit| {
                let at = i * 5 + bit;
                v << 1 | usize::from(bytes[at / 8] >> (7 - at % 8) & 1)
            });
            out.push(char::from(ALPHABET[value]));
        }
        Secret::new(out)
    }

    /// The key typed or pasted by the user.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`key`).
    pub fn parse(text: &str) -> Result<Self, AppError> {
        let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", "key");
        let mut bytes = [0_u8; CHARS * 5 / 8];
        let mut count = 0;
        for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            let value = ALPHABET
                .iter()
                .position(|a| char::from(*a) == c)
                .ok_or_else(invalid)?;
            if count == CHARS {
                return Err(invalid());
            }
            for bit in 0..5 {
                let at = count * 5 + bit;
                bytes[at / 8] |= u8::from(value >> (4 - bit) & 1 == 1) << (7 - at % 8);
            }
            count += 1;
        }
        let (key, check) = bytes.split_first_chunk::<32>().ok_or_else(invalid)?;
        if count != CHARS || control(key) != check {
            return Err(invalid());
        }
        Ok(Self(*key))
    }

    /// Encrypts `plain` as the file named `name`: under another name, it
    /// cannot be read.
    pub(crate) fn seal(&self, name: &str, plain: &[u8]) -> Result<Vec<u8>, AppError> {
        // Long enough to be drawn at random without ever being used twice.
        let nonce = XNonce::generate();
        let sealed = XChaCha20Poly1305::new(&self.0.into())
            .encrypt(
                &nonce,
                Payload {
                    msg: plain,
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| AppError::internal("encryption failed"))?;
        Ok([MAGIC, &nonce, &sealed].concat())
    }

    /// What the file named `name` holds; `None` when it was written with
    /// another key, changed, or cut.
    pub(crate) fn open(&self, name: &str, file: &[u8]) -> Option<Vec<u8>> {
        let (nonce, sealed) = file.strip_prefix(MAGIC)?.split_first_chunk::<NONCE>()?;
        XChaCha20Poly1305::new(&self.0.into())
            .decrypt(
                &XNonce::from(*nonce),
                Payload {
                    msg: sealed,
                    aad: name.as_bytes(),
                },
            )
            .ok()
    }
}

impl Default for Key {
    fn default() -> Self {
        Self::new()
    }
}
