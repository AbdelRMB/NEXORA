//! The Windows shell: showing an item in the file explorer.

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
