//! Paths of a repository received from the user.

use std::path::{Component, Path, PathBuf};

use nexora_core::pathguard::Guard;
use nexora_core::{AppError, ErrorCode};

/// Most paths of one operation.
pub const MAX_PATHS: usize = 10_000;

/// Refuses a path that is not relative to the repository: empty, absolute,
/// with a drive or a root, with `..`, or with a NUL character.
///
/// # Errors
///
/// `PATH_INVALID`.
pub fn check_relative(p: &str) -> Result<(), AppError> {
    let path = Path::new(p);
    let bad = p.is_empty()
        || p.contains('\0')
        || p.starts_with(['/', '\\'])
        || path.is_absolute()
        || path.components().any(|c| {
            matches!(
                c,
                Component::Prefix(_) | Component::RootDir | Component::ParentDir
            )
        })
        || p.split(['/', '\\']).any(|part| part == "..");
    if bad {
        return Err(AppError::new(ErrorCode::PathInvalid));
    }
    Ok(())
}

/// Checks a list of user paths: 1 to [`MAX_PATHS`], each relative.
pub(crate) fn check_paths(paths: &[String]) -> Result<(), AppError> {
    if paths.is_empty() || paths.len() > MAX_PATHS {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "paths"));
    }
    paths.iter().try_for_each(|p| check_relative(p))
}

/// Resolves a path of the repository at `dir`, links included: the result
/// is always inside the repository, and must exist.
///
/// # Errors
///
/// `PATH_INVALID`, `PATH_OUTSIDE_ROOT`, `PATH_NOT_FOUND` and the other
/// errors of `pathguard`.
pub fn repo_file(dir: &str, rel: &str) -> Result<PathBuf, AppError> {
    check_relative(rel)?;
    let guard = Guard::new(&[dir])?;
    let root = guard.roots().first().cloned().unwrap_or_default();
    guard.join(&root, rel)
}
