//! Windows Credential Manager: generic credentials of the current user.
//!
//! Same format as the Go version (`go-keyring`): target `<service>:<user>`,
//! user name `<user>`, value stored as UTF-8 bytes, persisted on this
//! machine. Secrets of a user of the Go version are kept.

use windows::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows::Win32::Security::Credentials::{
    CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

/// The largest value Windows accepts for a generic credential (bytes).
pub const MAX_BLOB: usize = 2560;

/// Errors of the credential calls.
#[derive(Debug)]
pub enum CredentialError {
    /// No credential with that target.
    NotFound,
    /// The value is larger than [`MAX_BLOB`].
    TooLarge,
    /// The vault refused the call.
    Unavailable(windows::core::Error),
}

fn last_error() -> CredentialError {
    // SAFETY: reads the error of the call just made on this thread.
    if unsafe { GetLastError() } == ERROR_NOT_FOUND {
        CredentialError::NotFound
    } else {
        CredentialError::Unavailable(windows::core::Error::from_thread())
    }
}

/// The value stored under `target`.
///
/// # Errors
///
/// [`CredentialError::NotFound`] or [`CredentialError::Unavailable`].
pub fn read(target: &str) -> Result<Vec<u8>, CredentialError> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` lives during the call; `found` receives a credential
    // allocated by the system, freed below with CredFree.
    if unsafe { CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &raw mut found) }.is_err() {
        return Err(last_error());
    }
    // SAFETY: the call succeeded: `found` points to a valid credential whose
    // blob holds `CredentialBlobSize` bytes (or is null when empty).
    let value = unsafe {
        let cred = &*found;
        let size = usize::try_from(cred.CredentialBlobSize).unwrap_or(0);
        if cred.CredentialBlob.is_null() || size == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(cred.CredentialBlob, size).to_vec()
        }
    };
    // SAFETY: frees the buffer returned by CredReadW exactly once.
    unsafe { CredFree(found.cast()) };
    Ok(value)
}

/// Stores `value` under `target` (user name `user`), replacing any previous
/// value.
///
/// # Errors
///
/// [`CredentialError::TooLarge`] or [`CredentialError::Unavailable`].
pub fn write(target: &str, user: &str, value: &[u8]) -> Result<(), CredentialError> {
    if value.len() > MAX_BLOB {
        return Err(CredentialError::TooLarge);
    }
    let mut target_w: Vec<u16> = target.encode_utf16().chain([0]).collect();
    let mut user_w: Vec<u16> = user.encode_utf16().chain([0]).collect();
    let mut blob = value.to_vec();
    let credential = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target_w.as_mut_ptr()),
        CredentialBlobSize: u32::try_from(blob.len()).unwrap_or(u32::MAX),
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user_w.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: every pointer of `credential` refers to a local buffer that
    // outlives the call; the system copies the data.
    unsafe { CredWriteW(&raw const credential, 0) }.map_err(CredentialError::Unavailable)
}

/// Deletes `target`.
///
/// # Errors
///
/// [`CredentialError::NotFound`] or [`CredentialError::Unavailable`].
pub fn delete(target: &str) -> Result<(), CredentialError> {
    // SAFETY: `target` lives during the call.
    if unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) }.is_err() {
        return Err(last_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_read_delete_round_trip() {
        let target = format!("NEXORA-test:{}", nexora_core::Id::new());
        assert!(matches!(read(&target), Err(CredentialError::NotFound)));
        write(&target, "user", "valeur é".as_bytes()).unwrap();
        assert_eq!(read(&target).unwrap(), "valeur é".as_bytes());
        write(&target, "user", b"second").unwrap();
        assert_eq!(read(&target).unwrap(), b"second");
        assert!(matches!(
            write(&target, "user", &[b'x'; MAX_BLOB + 1]),
            Err(CredentialError::TooLarge)
        ));
        delete(&target).unwrap();
        assert!(matches!(read(&target), Err(CredentialError::NotFound)));
        assert!(matches!(delete(&target), Err(CredentialError::NotFound)));
    }
}
