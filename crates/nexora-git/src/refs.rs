//! Validation of reference names received from the user.

use nexora_core::{AppError, ErrorCode};

/// Checks a reference or branch name with the rules of
/// `git check-ref-format`, without running git, and refuses any value that
/// git could read as an option. Every name received from the user goes
/// through it before reaching the command line.
///
/// # Errors
///
/// `GIT_REF_INVALID` (parameter `ref`).
pub fn validate_ref(name: &str) -> Result<(), AppError> {
    if valid_ref(name) {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::GitRefInvalid).param("ref", name))
    }
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "git refuses \".lock\" components case-sensitively"
)]
fn valid_ref(name: &str) -> bool {
    if name.is_empty() || name == "@" || name.len() > 1024 {
        return false;
    }
    if name.starts_with(['-', '/']) || name.ends_with(['/', '.']) {
        return false;
    }
    if name.contains("..") || name.contains("//") || name.contains("@{") {
        return false;
    }
    if name
        .chars()
        .any(|c| c < '\u{20}' || c == '\u{7f}' || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
    {
        return false;
    }
    name.split('/')
        .all(|component| !component.starts_with('.') && !component.ends_with(".lock"))
}
