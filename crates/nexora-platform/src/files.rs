//! File attributes and identifiers, read without opening the file content:
//! opening a cloud placeholder (`OneDrive`…) would download it.

use std::io;
use std::path::Path;

use nexora_core::{AppError, ErrorCode};

/// File flags read without opening the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent Windows attribute flags"
)]
pub struct FileAttributes {
    /// Hidden file.
    pub hidden: bool,
    /// System file.
    pub system: bool,
    /// Symbolic link, junction, cloud placeholder…
    pub reparse_point: bool,
    /// Data not immediately available.
    pub offline: bool,
    /// Opening the file downloads it.
    pub recall_on_open: bool,
    /// Reading the file downloads it.
    pub recall_on_data_access: bool,
}

impl FileAttributes {
    /// Whether reading the content could trigger a download from a cloud
    /// provider.
    #[must_use]
    pub fn is_placeholder(self) -> bool {
        self.offline || self.recall_on_open || self.recall_on_data_access
    }

    /// Attributes from the raw Windows flags.
    #[must_use]
    pub fn from_flags(flags: u32) -> Self {
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        const REPARSE_POINT: u32 = 0x400;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x4_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
        Self {
            hidden: flags & HIDDEN != 0,
            system: flags & SYSTEM != 0,
            reparse_point: flags & REPARSE_POINT != 0,
            offline: flags & OFFLINE != 0,
            recall_on_open: flags & RECALL_ON_OPEN != 0,
            recall_on_data_access: flags & RECALL_ON_DATA_ACCESS != 0,
        }
    }

    /// Attributes of a directory entry from its metadata. On Windows they
    /// come with the directory listing: the file is never opened.
    #[must_use]
    pub fn from_metadata(metadata: &std::fs::Metadata) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            Self::from_flags(metadata.file_attributes())
        }
        #[cfg(not(windows))]
        {
            let _ = metadata;
            Self::default()
        }
    }
}

/// Maps an I/O error on `path` to an application error.
#[must_use]
pub fn path_error(error: io::Error, path: &Path) -> AppError {
    let code = match error.kind() {
        io::ErrorKind::NotFound => ErrorCode::PathNotFound,
        io::ErrorKind::PermissionDenied => ErrorCode::PathAccessDenied,
        _ => ErrorCode::Internal,
    };
    let err = AppError::new(code).with_cause(error);
    if code == ErrorCode::Internal {
        err
    } else {
        err.param("path", path.to_string_lossy())
    }
}

/// Attributes of `path`, read without opening it (links not followed).
///
/// # Errors
///
/// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED` or `INTERNAL`.
pub fn attributes(path: &Path) -> Result<FileAttributes, AppError> {
    std::fs::symlink_metadata(path)
        .map(|m| FileAttributes::from_metadata(&m))
        .map_err(|e| path_error(e, path))
}

/// Unique identifier of a file or folder on this machine (volume and file
/// index). Two paths with the same identifier are the same object: it
/// detects link loops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId {
    /// Volume serial number.
    pub volume: u64,
    /// File index on the volume.
    pub index: u64,
}

/// The identifier of the file or folder at `path`, links followed. Only
/// attribute access is asked, which does not download cloud placeholders.
///
/// # Errors
///
/// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED` or `INTERNAL`.
#[cfg(windows)]
pub fn identify(path: &Path) -> Result<FileId, AppError> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle, OPEN_EXISTING,
    };
    use windows::core::HSTRING;

    let name = HSTRING::from(path.as_os_str());
    // SAFETY: `name` is a valid wide string for the call; read-attributes
    // access only, no security attributes nor template.
    let handle = unsafe {
        CreateFileW(
            &name,
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(|e| path_error(io::Error::from(e), path))?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is open and `info` is a writable local structure.
    let result = unsafe { GetFileInformationByHandle(handle, &raw mut info) };
    // SAFETY: `handle` was opened above and is closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    result.map_err(|e| path_error(io::Error::from(e), path))?;
    Ok(FileId {
        volume: u64::from(info.dwVolumeSerialNumber),
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::junction;

    #[test]
    fn identify_follows_links_and_attributes_see_them() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let a = identify(&target).unwrap();
        assert_ne!(
            identify(dir.path()).unwrap(),
            a,
            "distinct folders share an identifier"
        );
        let link = dir.path().join("link");
        junction::create(&target, &link).unwrap();
        assert_eq!(
            identify(&link).unwrap(),
            a,
            "a junction has the identifier of its target"
        );
        assert!(attributes(&link).unwrap().reparse_point);
        assert!(!attributes(&target).unwrap().reparse_point);
        let missing = identify(&dir.path().join("missing")).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::PathNotFound);
        assert_eq!(
            attributes(&dir.path().join("missing")).unwrap_err().code(),
            ErrorCode::PathNotFound
        );
    }

    #[test]
    fn placeholder_flags() {
        assert!(FileAttributes::from_flags(0x40_0000).is_placeholder());
        assert!(FileAttributes::from_flags(0x1000).is_placeholder());
        assert!(!FileAttributes::from_flags(0x2 | 0x400).is_placeholder());
        let entry = std::fs::read_dir(std::env::temp_dir()).unwrap().flatten().next();
        if let Some(entry) = entry {
            let _ = FileAttributes::from_metadata(&entry.metadata().unwrap());
        }
    }
}
