//! The Windows shell: showing an item in the file explorer, moving it to
//! the Recycle Bin, and the error box shown when the application cannot
//! start.

use std::path::Path;

use nexora_core::AppError;

/// Opens the folder that contains `path` in the file explorer, with `path`
/// selected. Nothing is opened nor run: the item is only shown.
///
/// # Errors
///
/// `INTERNAL` if the shell refuses (the path is not checked here: callers
/// pass a path validated by `pathguard`).
#[cfg(windows)]
pub fn reveal(path: &Path) -> Result<(), AppError> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    use windows::core::HSTRING;

    let name = HSTRING::from(path.as_os_str());
    // SAFETY: initialises COM on this thread; balanced below when it succeeded.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    // SAFETY: `name` is a valid wide string for the call; the result is
    // checked for null before use.
    let pidl = unsafe { ILCreateFromPathW(&name) };
    let result = if pidl.is_null() {
        Err(AppError::internal(format!("cannot resolve {}", path.display())))
    } else {
        // SAFETY: `pidl` is a valid item list; no child selection, no flag.
        let shown = unsafe { SHOpenFolderAndSelectItems(pidl, None, 0) };
        // SAFETY: `pidl` was allocated by ILCreateFromPathW and is freed once.
        unsafe { ILFree(Some(pidl)) };
        shown.map_err(AppError::internal)
    };
    if com {
        // SAFETY: balances the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    result
}

/// Opens the file `path` with the application Windows has for it, as a
/// double click would. A program or a script runs: callers ask first.
///
/// # Errors
///
/// `CANCELLED` when the user declined, `PROCESS_FAILED` (`program`) when
/// Windows refuses (no application for it). The path is not checked here: callers pass a path validated by
/// `pathguard`.
#[cfg(windows)]
pub fn open_default(path: &Path) -> Result<(), AppError> {
    shell_execute(path, "", path.parent())
}

/// Opening needs Windows.
///
/// # Errors
///
/// Always `UNSUPPORTED_PLATFORM`.
#[cfg(not(windows))]
pub fn open_default(_: &Path) -> Result<(), AppError> {
    Err(AppError::new(nexora_core::ErrorCode::UnsupportedPlatform))
}

/// Shows a modal error box with an already translated `title` and `message`
/// and waits for it to be closed. Used only when the window cannot exist
/// (startup failed).
#[cfg(windows)]
pub fn error_box(title: &str, message: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;

    let (title, message) = (HSTRING::from(title), HSTRING::from(message));
    // SAFETY: both strings are valid, null-terminated wide strings for the call;
    // no owner window.
    unsafe { MessageBoxW(None, &message, &title, MB_OK | MB_ICONERROR) };
}

/// Moves a file or folder to the Recycle Bin. When the item cannot be
/// recycled (too large, network drive), Windows asks the user before
/// destroying it.
///
/// # Errors
///
/// `CANCELLED` when the user declined, `TRASH_FAILED` (`path`) otherwise.
/// The path is not checked here: callers pass a path validated by
/// `pathguard` and their own guards.
#[cfg(windows)]
pub fn move_to_trash(path: &Path) -> Result<(), AppError> {
    use nexora_core::ErrorCode;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NO_UI, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    use windows::core::PCWSTR;

    // The list of paths ends with two NUL characters.
    let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        // FOF_NO_UI is silent, without confirmation nor error box; the
        // warning before a permanent deletion is kept.
        #[allow(clippy::cast_possible_truncation, reason = "the flags fit in 16 bits")]
        fFlags: (FOF_ALLOWUNDO.0 | FOF_NO_UI.0 | FOF_WANTNUKEWARNING.0) as u16,
        ..SHFILEOPSTRUCTW::default()
    };
    // SAFETY: `op` and the double-NUL-terminated `from` outlive the call.
    let code = unsafe { SHFileOperationW(&raw mut op) };
    if op.fAnyOperationsAborted.as_bool() {
        return Err(AppError::new(ErrorCode::Cancelled));
    }
    if code != 0 {
        return Err(AppError::new(ErrorCode::TrashFailed)
            .param("path", path.display().to_string())
            .with_cause(format!("shell error {code:#x}")));
    }
    Ok(())
}

/// Starts `program` with `parameters` through the shell, so that Windows
/// asks for elevation when the program requires it (an installer for every
/// user). Not waited for.
///
/// # Errors
///
/// `CANCELLED` when the user refused the elevation, `PROCESS_FAILED`
/// (`program`) otherwise. Callers validate the program and the parameters
/// (`nexora-process`).
#[cfg(windows)]
pub fn shell_start(program: &Path, parameters: &str) -> Result<(), AppError> {
    shell_execute(program, parameters, None)
}

/// Opens `file`, `folder` as its working folder (none: the one of NEXORA).
#[cfg(windows)]
fn shell_execute(file: &Path, parameters: &str, folder: Option<&Path>) -> Result<(), AppError> {
    use nexora_core::ErrorCode;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    const ERROR_CANCELLED: isize = 1223;
    let (name, params) = (HSTRING::from(file.as_os_str()), HSTRING::from(parameters));
    let folder = folder.map(|f| HSTRING::from(f.as_os_str()));
    let dir = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    // SAFETY: the wide strings outlive the call; no owner window.
    let result = unsafe { ShellExecuteW(None, w!("open"), &name, &params, dir, SW_SHOWNORMAL) };
    // Values above 32 mean success; below are error codes.
    let code = result.0 as isize;
    if code > 32 {
        return Ok(());
    }
    // SAFETY: reads the error of the call above on this thread.
    let last = unsafe { windows::Win32::Foundation::GetLastError() }.0;
    if code == ERROR_CANCELLED || last == 1223 {
        return Err(AppError::new(ErrorCode::Cancelled));
    }
    Err(AppError::new(ErrorCode::ProcessFailed)
        .param(
            "program",
            file.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        )
        .with_cause(format!("shell error {code}, {last}")))
}

/// Starting through the shell exists only on Windows.
///
/// # Errors
///
/// Always `UNSUPPORTED_PLATFORM`.
#[cfg(not(windows))]
pub fn shell_start(_program: &Path, _parameters: &str) -> Result<(), AppError> {
    Err(AppError::new(nexora_core::ErrorCode::UnsupportedPlatform))
}

/// The Recycle Bin is only used on Windows for now.
///
/// # Errors
///
/// Always `UNSUPPORTED_PLATFORM`.
#[cfg(not(windows))]
pub fn move_to_trash(_path: &Path) -> Result<(), AppError> {
    Err(AppError::new(nexora_core::ErrorCode::UnsupportedPlatform))
}

#[cfg(all(test, windows))]
mod tests {
    /// Leaves a small folder in the Recycle Bin, so it only runs when
    /// `NEXORA_TEST_TRASH=1`.
    #[test]
    fn a_folder_moved_to_the_recycle_bin_is_gone() {
        if std::env::var("NEXORA_TEST_TRASH").as_deref() != Ok("1") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("nexora-trash-test");
        std::fs::create_dir_all(folder.join("sub")).unwrap();
        std::fs::write(folder.join("sub").join("f.txt"), "x").unwrap();
        super::move_to_trash(&folder).unwrap();
        assert!(!folder.exists());
    }
}
