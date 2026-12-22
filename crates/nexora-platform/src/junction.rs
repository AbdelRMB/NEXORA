//! Junctions (mount points), which Windows lets any user create, unlike
//! symbolic links: a copied folder link becomes one.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_NONE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
use windows::Win32::System::SystemServices::IO_REPARSE_TAG_MOUNT_POINT;
use windows::core::HSTRING;

/// The `REPARSE_DATA_BUFFER` of a mount point: header, then the substitute
/// and print names, each followed by a NUL.
fn mount_point_buffer(substitute: &str, print: &str) -> io::Result<Vec<u8>> {
    let sub: Vec<u16> = substitute.encode_utf16().collect();
    let prn: Vec<u16> = print.encode_utf16().collect();
    let too_long = || io::Error::new(io::ErrorKind::InvalidInput, "path too long for a junction");
    let sub_len = u16::try_from(sub.len() * 2).map_err(|_| too_long())?;
    let prn_len = u16::try_from(prn.len() * 2).map_err(|_| too_long())?;
    // Four u16 offsets and lengths, then both names and their NULs.
    let data_len = u16::try_from(8 + sub.len() * 2 + 2 + prn.len() * 2 + 2).map_err(|_| too_long())?;
    let mut buf = Vec::with_capacity(8 + usize::from(data_len));
    buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf.extend_from_slice(&data_len.to_le_bytes());
    buf.extend_from_slice(&0_u16.to_le_bytes()); // reserved
    buf.extend_from_slice(&0_u16.to_le_bytes()); // substitute name offset
    buf.extend_from_slice(&sub_len.to_le_bytes());
    buf.extend_from_slice(&(sub_len + 2).to_le_bytes()); // print name offset
    buf.extend_from_slice(&prn_len.to_le_bytes());
    for c in sub.iter().chain(&[0]).chain(&prn).chain(&[0]) {
        buf.extend_from_slice(&c.to_le_bytes());
    }
    Ok(buf)
}

/// Creates the folder `link` as a junction to the folder `target`.
///
/// # Errors
///
/// Those of the file system.
pub fn create(target: &Path, link: &Path) -> io::Result<()> {
    std::fs::create_dir(link)?;
    let target = target.to_string_lossy();
    let buf = mount_point_buffer(&format!(r"\??\{target}"), &target)?;
    let size = u32::try_from(buf.len()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: the name is a valid NUL-terminated wide string owned by
    // `HSTRING` for the whole call; no security attributes nor template.
    let handle = unsafe {
        CreateFileW(
            &HSTRING::from(link.as_os_str()),
            GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(io::Error::from)?;
    let mut returned = 0_u32;
    // SAFETY: `handle` is open; `buf` lives during the call and `size` is
    // its exact length; no output buffer and no overlapped operation.
    let result = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_REPARSE_POINT,
            Some(buf.as_ptr().cast()),
            size,
            None,
            0,
            Some(&raw mut returned),
            None,
        )
    };
    // SAFETY: `handle` was opened above and is closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    result.map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn junction_points_to_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("file.txt"), "x").unwrap();
        let link = dir.path().join("link");
        create(&target, &link).unwrap();
        assert_eq!(std::fs::read_to_string(link.join("file.txt")).unwrap(), "x");
    }
}
