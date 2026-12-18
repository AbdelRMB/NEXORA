//! Starting NEXORA with Windows: a value of the `Run` key of the current
//! user, which the uninstaller removes.

use std::path::Path;

use nexora_core::AppError;

/// Key read by Windows at sign-in.
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Name of the value.
#[cfg(windows)]
const VALUE: &str = "NEXORA";

/// The command line written in the key: the executable, quoted.
#[must_use]
pub fn command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Starts `exe` when the user signs in (`enabled`), or no longer.
///
/// # Errors
///
/// `INTERNAL` if the registry refuses.
#[cfg(windows)]
pub fn set(enabled: bool, exe: &Path) -> Result<(), AppError> {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
    use windows::core::HSTRING;

    let key = HSTRING::from(RUN_KEY);
    let name = HSTRING::from(VALUE);
    let status = if enabled {
        let data: Vec<u16> = command(exe).encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = u32::try_from(data.len() * 2).map_err(AppError::internal)?;
        // SAFETY: `key` and `name` are valid wide strings; `data` is a
        // null-terminated wide string of `bytes` bytes, alive for the call.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                &name,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            )
        }
    } else {
        // SAFETY: `key` and `name` are valid wide strings for the call.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        status
    };
    status
        .ok()
        .map_err(|e| AppError::internal(format!("cannot change the startup entry: {e}")))
}

/// Not available outside Windows.
///
/// # Errors
///
/// Never.
#[cfg(not(windows))]
pub fn set(_enabled: bool, _exe: &Path) -> Result<(), AppError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_quotes_the_path() {
        assert_eq!(
            command(Path::new(r"C:\Program Files\NEXORA\nexora.exe")),
            r#""C:\Program Files\NEXORA\nexora.exe""#
        );
    }

    /// Writes then removes the real entry of the current user: run by hand
    /// (`cargo test -p nexora-platform -- --ignored autostart`).
    #[cfg(windows)]
    #[test]
    #[ignore = "changes the registry of the current user"]
    fn the_entry_is_written_and_removed() {
        let exe = Path::new(r"C:\nexora-test\nexora.exe");
        set(true, exe).unwrap();
        let read = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "NEXORA",
            ])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&read.stdout).contains(r#""C:\nexora-test\nexora.exe""#));
        set(false, exe).unwrap();
        set(false, exe).unwrap();
        let read = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "NEXORA",
            ])
            .output()
            .unwrap();
        assert!(!read.status.success());
    }
}
