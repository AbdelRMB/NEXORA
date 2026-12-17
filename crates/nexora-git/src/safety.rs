//! Second looks before a commit, and copies kept before a discard.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::exec::Git;
use crate::paths::repo_file;

/// A staged file worth a second look.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// Path of the file.
    pub path: String,
    /// Why.
    pub reason: WarningReason,
}

/// Why a staged file is worth a second look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WarningReason {
    /// It probably holds credentials.
    Secret,
    /// It is large (size in bytes).
    Large(u64),
}

/// A staged file of at least this size is reported.
pub const LARGE_STAGED_FILE: u64 = 5 << 20;
/// Most warnings returned.
const MAX_WARNINGS: usize = 50;
/// Most bytes copied before a discard.
pub const MAX_BACKUP: u64 = 64 << 20;

const SECRET_NAMES: &[&str] = &[
    ".env",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    "credentials.json",
    ".npmrc",
    ".pypirc",
    ".netrc",
    "_netrc",
];

const SECRET_EXTENSIONS: &[&str] = &["pem", "key", "p12", "pfx", "jks", "keystore", "ppk"];

/// Whether a file name usually holds credentials (`.env`, private keys,
/// certificates, package manager tokens). `.env.example` and the like are
/// not.
#[must_use]
pub fn likely_secret(path: &str) -> bool {
    let base = path.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
    if SECRET_NAMES.contains(&base.as_str()) {
        return true;
    }
    if let Some((_, ext)) = base.rsplit_once('.')
        && SECRET_EXTENSIONS.contains(&ext)
    {
        return true;
    }
    base.strip_prefix(".env.")
        .is_some_and(|rest| !matches!(rest, "example" | "sample" | "template" | "dist"))
}

impl Git {
    /// Lists the staged files worth a second look: likely credentials and
    /// large files.
    ///
    /// # Errors
    ///
    /// The errors of [`Git::status`].
    pub fn commit_warnings(&self, dir: &str, cancel: &CancelToken) -> Result<Vec<Warning>, AppError> {
        let status = self.status(dir, cancel)?;
        let mut out = Vec::new();
        for e in status.entries.iter().filter(|e| e.staged() && e.index != b'D') {
            if out.len() >= MAX_WARNINGS {
                break;
            }
            if likely_secret(&e.path) {
                out.push(Warning {
                    path: e.path.clone(),
                    reason: WarningReason::Secret,
                });
                continue;
            }
            if let Ok(meta) = repo_file(dir, &e.path).and_then(|f| {
                std::fs::metadata(f).map_err(|err| AppError::new(ErrorCode::PathNotFound).with_cause(err))
            }) && meta.is_file()
                && meta.len() >= LARGE_STAGED_FILE
            {
                out.push(Warning {
                    path: e.path.clone(),
                    reason: WarningReason::Large(meta.len()),
                });
            }
        }
        Ok(out)
    }
}

/// Copies the tracked files about to be discarded into `target`
/// (`<data>/discarded/<time>`), [`MAX_BACKUP`] bytes at most. Files missing
/// from the working tree are skipped. Returns the number of files kept.
///
/// # Errors
///
/// `PATH_ACCESS_DENIED` (`path`) when a copy cannot be written.
pub fn backup(dir: &str, paths: &[String], target: &Path) -> Result<usize, AppError> {
    let mut total = 0u64;
    let mut kept = 0;
    for rel in paths {
        let Ok(src) = repo_file(dir, rel) else {
            continue; // deleted from the working tree: nothing to keep
        };
        let Ok(meta) = std::fs::metadata(&src) else {
            continue;
        };
        if !meta.is_file() || total + meta.len() > MAX_BACKUP {
            continue;
        }
        let dst: PathBuf = rel
            .split(['/', '\\'])
            .fold(target.to_path_buf(), |p, part| p.join(part));
        if !dst.starts_with(target) || dst == target {
            continue;
        }
        let denied = |e: std::io::Error| {
            AppError::new(ErrorCode::PathAccessDenied)
                .param("path", target.display().to_string())
                .with_cause(e)
        };
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(denied)?;
        }
        std::fs::copy(&src, &dst).map_err(denied)?;
        total += meta.len();
        kept += 1;
    }
    Ok(kept)
}
