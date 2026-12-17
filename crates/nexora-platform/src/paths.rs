//! The folders the application writes to.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};

/// Folder name under the user's data and cache folders.
pub const APP_DIR_NAME: &str = "NEXORA";

/// Overrides every application folder when set: isolates development data
/// from the installed application.
pub const ENV_DATA_DIR: &str = "NEXORA_DATA_DIR";

/// The application folders (the same as the Go version: data is kept).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    /// Database and window state.
    pub data: PathBuf,
    /// Automatic database backups.
    pub backups: PathBuf,
    /// Rotating log files.
    pub logs: PathBuf,
    /// Disposable data (API cache, scan checkpoints).
    pub cache: PathBuf,
}

impl AppPaths {
    /// The application folders. `getenv` is injected so that tests do not
    /// depend on the real environment.
    ///
    /// On Windows: `%APPDATA%\NEXORA` for data and backups,
    /// `%LOCALAPPDATA%\NEXORA` for logs and cache.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if a folder of the user cannot be located.
    pub fn resolve(getenv: impl Fn(&str) -> Option<String>) -> Result<Self, AppError> {
        if let Some(dir) = getenv(ENV_DATA_DIR).filter(|d| !d.is_empty()) {
            let root = std::path::absolute(&dir).map_err(AppError::internal)?;
            return Ok(Self::under(&root, &root));
        }
        let (config, cache) = if cfg!(windows) {
            (getenv("APPDATA"), getenv("LOCALAPPDATA"))
        } else {
            let home = getenv("HOME");
            (
                getenv("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| format!("{h}/.config"))),
                getenv("XDG_CACHE_HOME").or_else(|| home.as_ref().map(|h| format!("{h}/.cache"))),
            )
        };
        let missing = |name: &str| AppError::new(ErrorCode::Internal).with_cause(format!("{name} not set"));
        let config = PathBuf::from(config.ok_or_else(|| missing("user data folder"))?).join(APP_DIR_NAME);
        let cache = PathBuf::from(cache.ok_or_else(|| missing("user cache folder"))?).join(APP_DIR_NAME);
        Ok(Self::under(&config, &cache))
    }

    fn under(config: &Path, cache: &Path) -> Self {
        Self {
            data: config.join("data"),
            backups: config.join("backups"),
            logs: cache.join("logs"),
            cache: cache.join("cache"),
        }
    }

    /// The SQLite database.
    #[must_use]
    pub fn database_file(&self) -> PathBuf {
        self.data.join("nexora.db")
    }

    /// The saved state of the main window.
    #[must_use]
    pub fn window_state_file(&self) -> PathBuf {
        self.data.join("window.json")
    }

    /// The layout of the main window (sidebar, panels, last route).
    #[must_use]
    pub fn layout_file(&self) -> PathBuf {
        self.data.join("layout.json")
    }

    /// Creates every folder.
    ///
    /// # Errors
    ///
    /// `PATH_ACCESS_DENIED` or `INTERNAL` for the first folder that cannot be
    /// created.
    pub fn ensure(&self) -> Result<(), AppError> {
        for dir in [&self.data, &self.backups, &self.logs, &self.cache] {
            std::fs::create_dir_all(dir).map_err(|e| crate::files::path_error(e, dir))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: std::collections::HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[cfg(windows)]
    #[test]
    fn windows_folders_match_the_go_version() {
        let paths = AppPaths::resolve(env(&[
            ("APPDATA", r"C:\U\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\U\AppData\Local"),
        ]))
        .unwrap();
        assert_eq!(paths.data, PathBuf::from(r"C:\U\AppData\Roaming\NEXORA\data"));
        assert_eq!(
            paths.backups,
            PathBuf::from(r"C:\U\AppData\Roaming\NEXORA\backups")
        );
        assert_eq!(paths.logs, PathBuf::from(r"C:\U\AppData\Local\NEXORA\logs"));
        assert_eq!(paths.cache, PathBuf::from(r"C:\U\AppData\Local\NEXORA\cache"));
        assert_eq!(
            paths.database_file(),
            PathBuf::from(r"C:\U\AppData\Roaming\NEXORA\data\nexora.db")
        );
    }

    #[test]
    fn the_override_isolates_every_folder_and_ensure_creates_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("dev");
        let paths = AppPaths::resolve(env(&[(ENV_DATA_DIR, &root.to_string_lossy())])).unwrap();
        assert_eq!(paths.data, root.join("data"));
        assert_eq!(paths.logs, root.join("logs"));
        paths.ensure().unwrap();
        assert!(paths.backups.is_dir() && paths.cache.is_dir());
        assert!(AppPaths::resolve(env(&[])).is_err());
    }
}
