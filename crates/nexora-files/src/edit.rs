//! A file opened to be edited, then written back: the whole text, its
//! encoding kept, written at once (a new file takes the place of the old
//! one), and never over a change made meanwhile by another program.

use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};

use nexora_core::{AppError, ErrorCode};

use crate::list::{Root, modified, read_error};
use crate::preview::{Encoding, decode, windows_1252_byte};

/// Above this size a file opens read-only.
pub const MAX_EDITABLE: u64 = 20 << 20;
/// Above this size an `.editorconfig` is not read.
const MAX_EDITORCONFIG: u64 = 64 * 1024;
/// Above this size a file does not open.
pub const MAX_OPENED: u64 = 200 << 20;

/// What tells that a file changed on the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stamp {
    /// Size in bytes.
    pub size: u64,
    /// Last change, Unix milliseconds.
    pub modified: i64,
}

/// A file opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// Its whole text.
    pub text: String,
    /// How it is written.
    pub encoding: Encoding,
    /// Too large, or marked read-only: shown, never written.
    pub read_only: bool,
    /// Its state when read.
    pub stamp: Stamp,
}

/// `text` written in `encoding`; `None` when a character cannot be.
#[must_use]
pub fn encode(text: &str, encoding: Encoding) -> Option<Vec<u8>> {
    Some(match encoding {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf8Bom => [b"\xef\xbb\xbf".as_slice(), text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xff, 0xfe]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Encoding::Utf16Be => [0xfe, 0xff]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
        Encoding::Windows1252 => text.chars().map(windows_1252_byte).collect::<Option<Vec<u8>>>()?,
    })
}

fn stamp_of(meta: &std::fs::Metadata) -> Stamp {
    Stamp {
        size: meta.len(),
        modified: modified(meta),
    }
}

impl Root {
    /// The state of the file `rel` now.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`].
    pub fn stamp(&self, rel: &str) -> Result<Stamp, AppError> {
        let path = self.resolve(rel)?;
        let meta = std::fs::metadata(&path).map_err(|e| read_error(rel, &e))?;
        Ok(stamp_of(&meta))
    }

    /// The `.editorconfig` of the folder `rel` (empty: the project), if
    /// it has one of a reasonable size.
    #[must_use]
    pub fn editorconfig(&self, rel: &str) -> Option<String> {
        let name = if rel.is_empty() {
            ".editorconfig".to_string()
        } else {
            format!("{}/.editorconfig", rel.trim_end_matches('/'))
        };
        let path = self.resolve(&name).ok()?;
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MAX_EDITORCONFIG {
            return None;
        }
        std::fs::read_to_string(path).ok()
    }

    /// Reads the whole text of the file `rel`.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`]; `PATH_INVALID` for a folder;
    /// `INVALID_ARGUMENT` with `field` = `size` above [`MAX_OPENED`], or
    /// `binary` for a file that is not text.
    pub fn open(&self, rel: &str) -> Result<Opened, AppError> {
        let path = self.resolve(rel)?;
        let meta = std::fs::metadata(&path).map_err(|e| read_error(rel, &e))?;
        if !meta.is_file() {
            return Err(AppError::new(ErrorCode::PathInvalid).param("path", rel));
        }
        if meta.len() > MAX_OPENED {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        let bytes = std::fs::read(&path).map_err(|e| read_error(rel, &e))?;
        let (text, encoding) = decode(&bytes, false)
            .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "binary"))?;
        Ok(Opened {
            text,
            encoding,
            read_only: meta.len() > MAX_EDITABLE || meta.permissions().readonly(),
            stamp: stamp_of(&meta),
        })
    }

    /// Writes `text` into the file `rel`, which must exist, in `encoding`.
    /// `expected`: its state when read; another state means another program
    /// changed it, and nothing is written.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`]; `CONFLICT` when the file changed;
    /// `INVALID_ARGUMENT` (`field` = `encoding`) for a character the
    /// encoding cannot write; `PATH_ACCESS_DENIED` for a read-only file;
    /// `INTERNAL`.
    pub fn save(
        &self,
        rel: &str,
        text: &str,
        encoding: Encoding,
        expected: Option<Stamp>,
    ) -> Result<Stamp, AppError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = self.resolve(rel)?;
        let meta = std::fs::metadata(&path).map_err(|e| read_error(rel, &e))?;
        if !meta.is_file() {
            return Err(AppError::new(ErrorCode::PathInvalid).param("path", rel));
        }
        if meta.permissions().readonly() {
            return Err(AppError::new(ErrorCode::PathAccessDenied).param("path", rel));
        }
        if expected.is_some_and(|s| s != stamp_of(&meta)) {
            return Err(AppError::new(ErrorCode::Conflict).param("path", rel));
        }
        let bytes = encode(text, encoding)
            .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", "encoding"))?;
        let folder = path
            .parent()
            .ok_or_else(|| AppError::new(ErrorCode::PathInvalid).param("path", rel))?;
        let name = path
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let tmp = folder.join(format!(
            ".{name}.nexora-{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = (|| {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(read_error(rel, &e));
        }
        self.stamp(rel)
    }
}
