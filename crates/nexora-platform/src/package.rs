//! The copy installed by the Microsoft Store. Windows gives it an identity,
//! a folder for its data that it removes with it, and its own way to start
//! with the session: what a program writes in the registry stays private.

use std::path::PathBuf;
use std::sync::LazyLock;

use nexora_core::AppError;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Storage::ApplicationData;
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackagePath;
use windows::core::{HSTRING, PWSTR};

/// The startup task declared by the package (`xtask/src/msix.rs`).
const STARTUP_TASK: &str = "NexoraStartup";

/// Whether this program was installed as a package.
#[must_use]
pub fn is_packaged() -> bool {
    static PACKAGED: LazyLock<bool> = LazyLock::new(|| {
        // A program started by another package can share its identity: only
        // one that is in the package is meant.
        let exe = std::env::current_exe().ok();
        path().is_some_and(|folder| exe.is_some_and(|exe| exe.starts_with(folder)))
    });
    *PACKAGED
}

/// The folder of the package of this process.
fn path() -> Option<PathBuf> {
    let mut len = 0u32;
    // SAFETY: without a buffer, the call only writes the length it needs.
    let status = unsafe { GetCurrentPackagePath(&raw mut len, None) };
    if status != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    let mut buffer = vec![0u16; usize::try_from(len).ok()?];
    // SAFETY: `buffer` holds the `len` characters asked for just above and
    // lives for the call.
    let status = unsafe { GetCurrentPackagePath(&raw mut len, Some(PWSTR(buffer.as_mut_ptr()))) };
    status.ok().ok()?;
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..end])))
}

/// Where the package keeps its data. Windows removes it with the package.
///
/// # Errors
///
/// `INTERNAL` outside of a package.
pub fn data_dir() -> Result<PathBuf, AppError> {
    let folder = ApplicationData::Current()
        .and_then(|data| data.LocalFolder())
        .and_then(|folder| folder.Path())
        .map_err(AppError::internal)?;
    Ok(PathBuf::from(folder.to_string_lossy()))
}

/// Starts the package when the user signs in (`enabled`), or no longer.
/// Waits for Windows: never on the thread of the interface.
///
/// # Errors
///
/// `INTERNAL` if Windows refuses, or if the user turned it off in the
/// settings of Windows, which only they can undo.
pub fn set_autostart(enabled: bool) -> Result<(), AppError> {
    let task = StartupTask::GetAsync(&HSTRING::from(STARTUP_TASK))
        .and_then(|task| task.join())
        .map_err(AppError::internal)?;
    if !enabled {
        return task.Disable().map_err(AppError::internal);
    }
    let state = task
        .RequestEnableAsync()
        .and_then(|state| state.join())
        .map_err(AppError::internal)?;
    if state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy {
        Ok(())
    } else {
        Err(AppError::internal("turned off in the settings of Windows"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_is_not_a_package() {
        assert!(!is_packaged());
        assert!(data_dir().is_err());
    }
}
