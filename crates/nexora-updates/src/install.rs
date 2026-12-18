//! Where this copy of NEXORA is installed, the arguments of the silent
//! installer, and the update in progress across the restart.

use std::fs;
use std::path::{Path, PathBuf};

use nexora_core::AppError;
use serde::{Deserialize, Serialize};

use crate::manifest::{Installer, Installers};

/// How NEXORA is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// For every user, in `Program Files` (the installer asks for elevation).
    Machine,
    /// For the current user, under `%LOCALAPPDATA%`.
    User,
}

impl Scope {
    /// The installer of this mode.
    #[must_use]
    pub fn installer(self, installers: &Installers) -> &Installer {
        match self {
            Self::Machine => &installers.machine,
            Self::User => &installers.user,
        }
    }
}

/// The installation mode of the executable at `exe`, or `None` when it
/// is not an installed copy (no `uninstall.exe` next to it: a build of
/// `target/`, a copied file), which never updates itself.
/// `local_app_data` is `%LOCALAPPDATA%`.
#[must_use]
pub fn scope_of(exe: &Path, local_app_data: Option<&Path>) -> Option<Scope> {
    let dir = exe.parent()?;
    if !dir.join("uninstall.exe").is_file() {
        return None;
    }
    let under = |root: &Path| {
        let dir = dir.to_string_lossy().to_lowercase();
        let root = root.to_string_lossy().to_lowercase();
        dir.starts_with(root.trim_end_matches(['\\', '/']))
    };
    Some(if local_app_data.is_some_and(under) {
        Scope::User
    } else {
        Scope::Machine
    })
}

/// Arguments of the silent installer started by an update: it waits for
/// NEXORA to close, installs, then starts NEXORA again.
#[must_use]
pub fn installer_args() -> Vec<String> {
    vec!["/S".into(), "/UPDATE".into()]
}

/// The update being installed, written before NEXORA closes and read at
/// the next start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// The version expected after the restart.
    pub version: String,
    /// The version that started the update.
    pub from: String,
}

const PENDING_FILE: &str = "pending.json";

impl Pending {
    /// Saves the update in progress in `dir`.
    ///
    /// # Errors
    ///
    /// `INTERNAL` (disk).
    pub fn save(&self, dir: &Path) -> Result<(), AppError> {
        fs::create_dir_all(dir).map_err(AppError::internal)?;
        let text = serde_json::to_string(self).map_err(AppError::internal)?;
        fs::write(dir.join(PENDING_FILE), text).map_err(AppError::internal)
    }

    /// The update in progress saved in `dir`, removed from the disk.
    #[must_use]
    pub fn take(dir: &Path) -> Option<Self> {
        let path = dir.join(PENDING_FILE);
        let text = fs::read_to_string(&path).ok()?;
        let _ = fs::remove_file(&path);
        serde_json::from_str(&text).ok()
    }
}

/// Removes the downloaded installers of `dir` except `keep`.
pub fn clean(dir: &Path, keep: Option<&Path>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let keep: Option<PathBuf> = keep.map(Path::to_path_buf);
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let stem = name.strip_suffix(".part").unwrap_or(&name);
        let installer = Path::new(stem)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if installer && keep.as_ref() != Some(&path) {
            let _ = fs::remove_file(&path);
        }
    }
}
