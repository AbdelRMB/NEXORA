//! The folders open in the editor without being projects. Each has an
//! identifier, used where the files expect the one of a project; nothing
//! about them goes in the catalogue.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nexora_core::{AppError, Id};

/// A folder open in the editor.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OpenFolder {
    /// Its identifier.
    pub id: String,
    /// Where it is.
    pub path: String,
}

impl OpenFolder {
    /// The name shown: the one of the folder, or the drive.
    #[must_use]
    pub fn name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }
}

/// The folders open, the last one used first, kept in
/// `editor-folders.json`. Clones share the same list.
#[derive(Clone, Debug)]
pub struct Folders {
    file: Arc<PathBuf>,
    known: Arc<Mutex<Vec<OpenFolder>>>,
}

impl Folders {
    /// The folders left open in the data folder `data`; none when the file
    /// is missing or damaged.
    #[must_use]
    pub fn load(data: &Path) -> Self {
        let file = data.join("editor-folders.json");
        let mut known: Vec<OpenFolder> = std::fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        known.retain(|f| Id::parse(&f.id).is_ok() && Path::new(&f.path).is_absolute());
        Self {
            file: Arc::new(file),
            known: Arc::new(Mutex::new(known)),
        }
    }

    fn known(&self) -> MutexGuard<'_, Vec<OpenFolder>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The folders, the last one used first.
    #[must_use]
    pub fn list(&self) -> Vec<OpenFolder> {
        self.known().clone()
    }

    /// Where the folder `id` is; `None` for a project.
    #[must_use]
    pub fn path(&self, id: &str) -> Option<String> {
        self.known().iter().find(|f| f.id == id).map(|f| f.path.clone())
    }

    /// Opens the folder `path`, or brings it first. Gives its identifier.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when the list cannot be written.
    pub fn open(&self, path: &Path) -> Result<String, AppError> {
        let mut known = self.known();
        let folder = match known.iter().position(|f| same(Path::new(&f.path), path)) {
            Some(at) => known.remove(at),
            None => OpenFolder {
                id: Id::new().to_string(),
                path: path.to_string_lossy().into_owned(),
            },
        };
        let id = folder.id.clone();
        known.insert(0, folder);
        self.save(&known)?;
        Ok(id)
    }

    /// Takes a folder out of the list; nothing is touched on the disk.
    ///
    /// # Errors
    ///
    /// Those of [`Folders::open`].
    pub fn close(&self, id: &str) -> Result<(), AppError> {
        let mut known = self.known();
        known.retain(|f| f.id != id);
        self.save(&known)
    }

    fn save(&self, known: &[OpenFolder]) -> Result<(), AppError> {
        let text = serde_json::to_vec_pretty(known).map_err(AppError::internal)?;
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, self.file.as_path()))
            .map_err(AppError::internal)
    }
}

/// Whether two paths are the same, the case ignored as Windows does.
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    let parts = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    parts(a) == parts(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_open_come_back_the_last_one_first() {
        let dir = tempfile::tempdir().unwrap();
        let folders = Folders::load(dir.path());
        assert_eq!(folders.list(), []);
        let (a, b) = (dir.path().join("Notes"), dir.path().join("b"));
        let first = folders.open(&a).unwrap();
        let second = folders.open(&b).unwrap();
        // The same folder, written otherwise.
        assert_eq!(folders.open(&dir.path().join("notes")).unwrap(), first);
        let again = Folders::load(dir.path());
        let ids: Vec<String> = again.list().into_iter().map(|f| f.id).collect();
        assert_eq!(ids, [first.clone(), second.clone()]);
        assert_eq!(again.list()[0].name(), "Notes");
        assert_eq!(again.path(&second), Some(b.to_string_lossy().into_owned()));
        again.close(&first).unwrap();
        assert_eq!(Folders::load(dir.path()).list().len(), 1);
        assert_eq!(again.path(&first), None);
        std::fs::write(dir.path().join("editor-folders.json"), "[{").unwrap();
        assert_eq!(Folders::load(dir.path()).list(), []);
    }
}
