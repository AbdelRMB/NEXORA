//! The running system and its storage volumes.

use std::path::{Path, PathBuf};

/// The first Windows build with the pseudo console needed by the terminal
/// (Windows 10 1809).
pub const MIN_CONPTY_BUILD: u32 = 17_763;

/// The first Windows build with the Mica backdrop (Windows 11 22H2).
pub const MIN_MICA_BUILD: u32 = 22_621;

/// The running operating system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsInfo {
    /// `windows`, `linux` or `macos`.
    pub os: &'static str,
    /// `x86_64`, `aarch64`…
    pub arch: &'static str,
    /// `10.0` on Windows.
    pub version: String,
    /// Windows build number, 0 elsewhere.
    pub build: u32,
}

impl OsInfo {
    /// Information about the running system.
    #[must_use]
    pub fn current() -> Self {
        let (version, build) = os_version();
        Self {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            version,
            build,
        }
    }

    /// Whether the Windows pseudo console is available (always true elsewhere).
    #[must_use]
    pub fn supports_conpty(&self) -> bool {
        self.os != "windows" || self.build >= MIN_CONPTY_BUILD
    }

    /// Whether windows can show the Mica backdrop.
    #[must_use]
    pub fn supports_mica(&self) -> bool {
        self.os == "windows" && self.build >= MIN_MICA_BUILD
    }
}

#[cfg(windows)]
fn os_version() -> (String, u32) {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: crate::size32::<OSVERSIONINFOW>(),
        ..Default::default()
    };
    // SAFETY: `info` is a valid OSVERSIONINFOW whose size field is set, as
    // RtlGetVersion requires; it is only written by the call.
    if unsafe { RtlGetVersion(&raw mut info) }.is_err() {
        return (String::new(), 0);
    }
    (
        format!("{}.{}", info.dwMajorVersion, info.dwMinorVersion),
        info.dwBuildNumber,
    )
}

#[cfg(not(windows))]
fn os_version() -> (String, u32) {
    (String::new(), 0)
}

/// The type of a storage volume. Only fixed volumes are scanned by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeKind {
    /// Internal disk.
    Fixed,
    /// USB key, card reader.
    Removable,
    /// Network share mapped to a letter.
    Network,
    /// RAM disk.
    Ram,
    /// CD, DVD.
    Optical,
    /// Anything else.
    Unknown,
}

impl VolumeKind {
    /// Stable text, as stored by the discovery.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Removable => "removable",
            Self::Network => "network",
            Self::Ram => "ram",
            Self::Optical => "optical",
            Self::Unknown => "unknown",
        }
    }
}

/// A mounted storage volume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    /// `C:\` on Windows.
    pub root: PathBuf,
    /// Type of the volume.
    pub kind: VolumeKind,
    /// `NTFS`, `ReFS`, `FAT32`…
    pub file_system: String,
    /// Label given by the user.
    pub label: String,
    /// Windows volume serial number.
    pub serial: u32,
    /// Size in bytes.
    pub total: u64,
    /// Bytes available to the user.
    pub free: u64,
    /// False for an empty card reader or optical drive.
    pub ready: bool,
}

/// The drive letters and their properties.
///
/// # Errors
///
/// `INTERNAL` if the drives cannot be listed.
#[cfg(windows)]
pub fn volumes() -> nexora_core::Result<Vec<Volume>> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;
    // SAFETY: no argument; returns a bit mask of the drive letters.
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return Err(nexora_core::AppError::internal(std::io::Error::last_os_error()));
    }
    Ok((0..26_u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| describe(&PathBuf::from(format!("{}:\\", char::from(b'A' + i)))))
        .collect())
}

#[cfg(windows)]
fn describe(root: &Path) -> Volume {
    use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeInformationW};
    use windows::core::HSTRING;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;

    let name = HSTRING::from(root.as_os_str());
    // SAFETY: `name` is a valid NUL-terminated wide string for the call.
    let kind = match unsafe { GetDriveTypeW(&name) } {
        DRIVE_FIXED => VolumeKind::Fixed,
        DRIVE_REMOVABLE => VolumeKind::Removable,
        DRIVE_REMOTE => VolumeKind::Network,
        DRIVE_RAMDISK => VolumeKind::Ram,
        DRIVE_CDROM => VolumeKind::Optical,
        _ => VolumeKind::Unknown,
    };
    let mut volume = Volume {
        root: root.to_path_buf(),
        kind,
        file_system: String::new(),
        label: String::new(),
        serial: 0,
        total: 0,
        free: 0,
        ready: false,
    };
    let mut label = [0_u16; 261];
    let mut fs = [0_u16; 261];
    let mut serial = 0_u32;
    // SAFETY: the buffers are writable slices whose length the call gets;
    // the other outputs are optional and either valid or absent.
    let info = unsafe {
        GetVolumeInformationW(
            &name,
            Some(&mut label),
            Some(&raw mut serial),
            None,
            None,
            Some(&mut fs),
        )
    };
    if info.is_err() {
        return volume; // no media
    }
    let text =
        |buf: &[u16]| String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]);
    volume.ready = true;
    volume.label = text(&label);
    volume.file_system = text(&fs);
    volume.serial = serial;
    let (mut free, mut total) = (0_u64, 0_u64);
    // SAFETY: both outputs point to local u64 values; the third is absent.
    if unsafe { GetDiskFreeSpaceExW(&name, Some(&raw mut free), Some(&raw mut total), None) }.is_ok() {
        volume.free = free;
        volume.total = total;
    }
    volume
}

/// Whether the volume at `root` (`C:\`) is a solid-state drive, from the
/// seek penalty its driver reports. The volume is opened without any access
/// right, which needs no elevation. `None` when the driver does not answer
/// (network, virtual drives).
#[cfg(windows)]
#[must_use]
pub fn is_ssd(root: &Path) -> Option<bool> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
        STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
    };
    use windows::core::HSTRING;

    let text = root.to_string_lossy();
    let letter = text.get(..2).filter(|l| l.ends_with(':'))?;
    let device = HSTRING::from(format!(r"\\.\{letter}"));
    // SAFETY: `device` is a valid wide string; no access right is asked, no
    // security attributes nor template.
    let handle = unsafe {
        CreateFileW(
            &device,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .ok()?;
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    let mut returned = 0_u32;
    // SAFETY: input and output point to local structures of the given sizes;
    // `handle` is open; no overlapped operation.
    let result = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            crate::size32::<STORAGE_PROPERTY_QUERY>(),
            Some((&raw mut answer).cast()),
            crate::size32::<DEVICE_SEEK_PENALTY_DESCRIPTOR>(),
            Some(&raw mut returned),
            None,
        )
    };
    // SAFETY: `handle` was opened above and is closed exactly once.
    let _ = unsafe { CloseHandle(handle) };
    if result.is_err() || returned < crate::size32::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() {
        return None;
    }
    Some(answer.IncursSeekPenalty == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_os() {
        let info = OsInfo::current();
        assert_eq!(info.os, std::env::consts::OS);
        if cfg!(windows) {
            assert!(info.build > 0, "Windows build number missing");
            assert!(info.supports_conpty());
        }
        let old = OsInfo {
            os: "windows",
            arch: "x86_64",
            version: "10.0".into(),
            build: 17_134,
        };
        assert!(!old.supports_conpty(), "1803 has no ConPTY");
    }

    #[cfg(windows)]
    #[test]
    fn volumes_include_the_temp_folder() {
        let tmp = std::env::temp_dir();
        let letter = tmp.to_string_lossy().chars().next().unwrap().to_ascii_uppercase();
        let volumes = volumes().unwrap();
        let volume = volumes
            .iter()
            .find(|v| v.root.to_string_lossy().starts_with(letter))
            .unwrap_or_else(|| panic!("no volume for {tmp:?} in {volumes:?}"));
        assert!(volume.ready && volume.total > 0, "{volume:?}");
        assert_eq!(volume.kind, VolumeKind::Fixed);
        assert_ne!(volume.file_system, "");
        // The answer depends on the hardware: it must only not fail.
        let _ = is_ssd(&volume.root);
    }
}
