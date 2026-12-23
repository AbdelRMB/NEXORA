//! The preview of a file: its text, its image, or only what is known of it.

use std::io::Read;

use nexora_core::{AppError, ErrorCode};

use crate::list::{Root, modified, read_error};
use crate::svg;

/// Most bytes of a text shown.
pub const MAX_TEXT: u64 = 2 << 20;

/// Largest image shown.
pub const MAX_IMAGE: u64 = 20 << 20;

/// Bytes looked at to tell a text from a binary file.
const SNIFFED: usize = 8 << 10;

/// The encoding of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// UTF-8.
    Utf8,
    /// UTF-8 with a byte order mark.
    Utf8Bom,
    /// UTF-16, little endian, with a byte order mark.
    Utf16Le,
    /// UTF-16, big endian, with a byte order mark.
    Utf16Be,
    /// Windows-1252, a superset of Latin-1: anything that is not Unicode.
    Windows1252,
}

impl Encoding {
    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
            Self::Windows1252 => "Windows-1252",
        }
    }
}

/// The format of an image, read from its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageKind {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// GIF.
    Gif,
    /// WebP.
    Webp,
    /// BMP.
    Bmp,
    /// ICO.
    Ico,
}

/// What a file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Text.
    Text {
        /// The text; only its start when `partial`.
        text: String,
        /// How it is written.
        encoding: Encoding,
        /// The file is longer than [`MAX_TEXT`].
        partial: bool,
    },
    /// An image. A drawing (SVG) is given as a PNG: nothing of it runs, and
    /// no other file is read for it.
    Image {
        /// Format of `bytes`.
        kind: ImageKind,
        /// The file, or the picture of the drawing.
        bytes: Vec<u8>,
        /// The text of a drawing.
        source: Option<String>,
    },
    /// An image larger than [`MAX_IMAGE`].
    TooLarge,
    /// Neither a text nor an image shown.
    Binary,
}

/// The preview of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// Its path in the project.
    pub path: String,
    /// Size in bytes.
    pub size: u64,
    /// Last change, Unix milliseconds (0: unknown).
    pub modified: i64,
    /// What it holds.
    pub content: Content,
}

fn image_kind(bytes: &[u8], ext: &str) -> Option<ImageKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageKind::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(ImageKind::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(ImageKind::Webp)
    } else if ext == "bmp" && bytes.starts_with(b"BM") {
        Some(ImageKind::Bmp)
    } else if ext == "ico" && bytes.starts_with(&[0, 0, 1, 0]) {
        Some(ImageKind::Ico)
    } else {
        None
    }
}

/// The characters 0x80 to 0x9F of Windows-1252 (the undefined ones as is).
const HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}',
    '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// The byte of `c` in Windows-1252, if it has one.
pub(crate) fn windows_1252_byte(c: char) -> Option<u8> {
    if let Some(i) = HIGH.iter().position(|h| *h == c) {
        return u8::try_from(0x80 + i).ok();
    }
    u8::try_from(u32::from(c))
        .ok()
        .filter(|b| !(0x80..=0x9f).contains(b))
}

fn windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9f => HIGH[usize::from(b - 0x80)],
            _ => char::from(b),
        })
        .collect()
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|c| read(*c));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Reads a text; `None` for a binary file. `partial`: `bytes` is only the
/// start of the file, possibly cut inside a character.
pub(crate) fn decode(bytes: &[u8], partial: bool) -> Option<(String, Encoding)> {
    if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        return Some((utf16(rest, u16::from_le_bytes), Encoding::Utf16Le));
    }
    if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        return Some((utf16(rest, u16::from_be_bytes), Encoding::Utf16Be));
    }
    if bytes[..bytes.len().min(SNIFFED)].contains(&0) {
        return None;
    }
    let (rest, encoding) = match bytes.strip_prefix(b"\xef\xbb\xbf") {
        Some(rest) => (rest, Encoding::Utf8Bom),
        None => (bytes, Encoding::Utf8),
    };
    match std::str::from_utf8(rest) {
        Ok(text) => Some((text.to_string(), encoding)),
        Err(e) if partial && e.error_len().is_none() => Some((
            String::from_utf8_lossy(&rest[..e.valid_up_to()]).into_owned(),
            encoding,
        )),
        Err(_) => Some((windows_1252(bytes), Encoding::Windows1252)),
    }
}

/// The start of `text` up to its last whole line.
fn whole_lines(mut text: String) -> String {
    if let Some(end) = text.rfind('\n') {
        text.truncate(end + 1);
    }
    text
}

/// What a file that is not a picture holds: its text, the picture of a
/// drawing, or nothing that can be shown.
fn text_content(bytes: &[u8], ext: &str) -> Content {
    let partial = bytes.len() as u64 > MAX_TEXT;
    decode(bytes, partial).map_or(Content::Binary, |(text, encoding)| {
        let picture = (ext == "svg" && !partial).then(|| svg::draw(&text)).flatten();
        match picture {
            Some(bytes) => Content::Image {
                kind: ImageKind::Png,
                bytes,
                source: Some(text),
            },
            None => Content::Text {
                text: if partial { whole_lines(text) } else { text },
                encoding,
                partial,
            },
        }
    })
}

/// What a file that is not on this computer holds, from its `name` and its
/// first `bytes` (one more than [`MAX_IMAGE`] at most).
#[must_use]
pub fn content_of(name: &str, mut bytes: Vec<u8>) -> Content {
    let ext = name
        .rsplit_once('.')
        .map_or_default(|(_, ext)| ext.to_lowercase());
    match image_kind(&bytes, &ext) {
        Some(_) if bytes.len() as u64 > MAX_IMAGE => Content::TooLarge,
        Some(kind) => Content::Image {
            kind,
            bytes,
            source: None,
        },
        None => {
            // One more byte tells whether there is more.
            bytes.truncate(usize::try_from(MAX_TEXT + 1).unwrap_or(usize::MAX));
            text_content(&bytes, &ext)
        }
    }
}

impl Root {
    /// The preview of the file `rel`.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`], `PATH_INVALID` for a folder, `INTERNAL`.
    pub fn preview(&self, rel: &str) -> Result<Preview, AppError> {
        let path = self.resolve(rel)?;
        let mut file = std::fs::File::open(&path).map_err(|e| read_error(rel, &e))?;
        let meta = file.metadata().map_err(|e| read_error(rel, &e))?;
        if !meta.is_file() {
            return Err(AppError::new(ErrorCode::PathInvalid).param("path", rel));
        }
        let ext = path
            .extension()
            .map_or_default(|e| e.to_string_lossy().to_lowercase());
        let mut read = |bytes: &mut Vec<u8>, limit: u64| {
            (&mut file)
                .take(limit - bytes.len() as u64)
                .read_to_end(bytes)
                .map_err(|e| read_error(rel, &e))
        };
        let mut bytes = Vec::new();
        // One more byte tells whether there is more.
        read(&mut bytes, MAX_TEXT + 1)?;
        let content = if let Some(kind) = image_kind(&bytes, &ext) {
            if meta.len() > MAX_IMAGE {
                Content::TooLarge
            } else {
                read(&mut bytes, MAX_IMAGE)?;
                Content::Image {
                    kind,
                    bytes,
                    source: None,
                }
            }
        } else {
            text_content(&bytes, &ext)
        };
        Ok(Preview {
            path: rel.replace('\\', "/"),
            size: meta.len(),
            modified: modified(&meta),
            content,
        })
    }
}
