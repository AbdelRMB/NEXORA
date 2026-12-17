//! The Windows shell: showing an item in the file explorer, and the error
//! box shown when the application cannot start.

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
