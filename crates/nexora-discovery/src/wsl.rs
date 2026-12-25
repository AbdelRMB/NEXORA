//! The home folders of the WSL distributions, seen as volumes.
//!
//! Only `home` is searched: the rest of a distribution is a whole Linux
//! system, and reading it from Windows is slow.

use std::path::{Path, PathBuf};

use nexora_platform::system::{Volume, VolumeKind};

/// Where Windows shows the files of the distributions.
const SHARE: &str = r"\\wsl.localhost\";

/// The home folders of a distribution, as a volume the user may include.
/// Nothing is read: that would start the distribution.
pub(crate) fn volume(distribution: &str) -> Volume {
    Volume {
        root: PathBuf::from(format!(r"{SHARE}{distribution}\home")),
        // Read through a network protocol: excluded by default, each read
        // with a timeout.
        kind: VolumeKind::Network,
        file_system: String::new(),
        label: String::new(),
        serial: 0,
        total: 0,
        free: 0,
        ready: true,
    }
}

/// The distribution whose home folders are at `root`.
#[must_use]
pub fn distribution(root: &Path) -> Option<&str> {
    root.to_str()?.strip_prefix(SHARE)?.strip_suffix(r"\home")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_distribution_is_a_volume_left_out_by_default() {
        let v = volume("Ubuntu-24.04");
        assert_eq!(v.root, Path::new(r"\\wsl.localhost\Ubuntu-24.04\home"));
        assert_eq!(v.kind, VolumeKind::Network);
        assert_eq!(distribution(&v.root), Some("Ubuntu-24.04"));
        assert_eq!(distribution(Path::new(r"\\server\home")), None);
        assert!(nexora_core::pathguard::clean(&v.root.display().to_string()).is_ok());
    }
}
