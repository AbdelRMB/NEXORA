//! Changes to the tree of a project: a new file or folder, a new name, a
//! copy, the recycle bin. Every name is checked as Windows would, every
//! path stays inside the project, and nothing is ever written over.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};

use crate::list::{Root, parent_of, read_error};

/// Most files and folders copied with a folder.
pub const MAX_COPIED: usize = 10_000;

fn invalid(rel: &str) -> AppError {
    AppError::new(ErrorCode::PathInvalid).param("path", rel)
}

fn exists(rel: &str) -> AppError {
    AppError::new(ErrorCode::PathExists).param("path", rel)
}

/// `name` in the folder `folder` (empty: the project).
fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// The name of the `n`-th copy of `name`: `a (2).txt`, `src (3)`.
fn copy_name(name: &str, n: usize) -> String {
    // A leading dot starts a name, not an extension (`.env`).
    match name.rfind('.').filter(|&at| at > 0) {
        Some(at) => format!("{} ({n}){}", &name[..at], &name[at..]),
        None => format!("{name} ({n})"),
    }
}

impl Root {
    /// Where a new item named `name` goes in the folder `folder`: a single
    /// part, valid on Windows, not taken.
    fn new_item(&self, folder: &str, name: &str) -> Result<(PathBuf, String), AppError> {
        let rel = join(folder, name);
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains(['/', '\\'])
            || name.trim() != name
            || name.eq_ignore_ascii_case(".git")
        {
            return Err(invalid(&rel));
        }
        let parent = self.resolve(folder)?;
        if !parent.is_dir() {
            return Err(invalid(folder));
        }
        // The characters and the names Windows refuses, the folder inside.
        let path = self.guard.resolve_new(&parent.join(name).to_string_lossy())?;
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(exists(&rel));
        }
        Ok((path, rel))
    }

    /// The item `rel` itself, its links not followed: what a new name or
    /// the recycle bin acts on. Its folder is inside the project.
    fn item(&self, rel: &str) -> Result<PathBuf, AppError> {
        let rel = rel.trim_end_matches('/');
        let name = rel.rsplit('/').next().unwrap_or_default();
        if rel.is_empty() || name.is_empty() || name == "." || name == ".." || name.contains('\\') {
            return Err(invalid(rel));
        }
        let path = self.resolve(parent_of(rel))?.join(name);
        std::fs::symlink_metadata(&path).map_err(|e| read_error(rel, &e))?;
        if path == self.path {
            return Err(invalid(rel));
        }
        Ok(path)
    }

    /// Creates the empty file `name` in the folder `folder` (empty: the
    /// project); its path.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID` for a name Windows refuses, `PATH_EXISTS`, those of
    /// [`Root::resolve`].
    pub fn create_file(&self, folder: &str, name: &str) -> Result<String, AppError> {
        let (path, rel) = self.new_item(folder, name)?;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| written_error(&rel, &e))?;
        Ok(rel)
    }

    /// Creates the folder `name` in the folder `folder`; its path.
    ///
    /// # Errors
    ///
    /// As [`Root::create_file`].
    pub fn create_folder(&self, folder: &str, name: &str) -> Result<String, AppError> {
        let (path, rel) = self.new_item(folder, name)?;
        std::fs::create_dir(&path).map_err(|e| written_error(&rel, &e))?;
        Ok(rel)
    }

    /// Creates a file, or a folder, at `path` in the folder `folder`: the
    /// folders before its last name are created when they are missing
    /// (`src/ui/button.ts`). Its path.
    ///
    /// # Errors
    ///
    /// As [`Root::create_file`].
    pub fn create_at(&self, folder: &str, path: &str, is_folder: bool) -> Result<String, AppError> {
        let path = path.replace('\\', "/");
        let (parents, name) = path
            .rsplit_once('/')
            .map_or((None, path.as_str()), |(parents, name)| (Some(parents), name));
        // The last name is checked first: nothing is left behind for it.
        if name.is_empty() || matches!(name, "." | "..") {
            return Err(invalid(&join(folder, &path)));
        }
        let mut at = folder.to_string();
        for part in parents.iter().flat_map(|p| p.split('/')) {
            at = match self.new_item(&at, part) {
                Ok(_) => self.create_folder(&at, part)?,
                Err(e) if e.code() == ErrorCode::PathExists => join(&at, part),
                Err(e) => return Err(e),
            };
        }
        if is_folder {
            self.create_folder(&at, name)
        } else {
            self.create_file(&at, name)
        }
    }

    /// Moves the file or folder `rel` into the folder `folder` (empty: the
    /// project), under the same name; its new path. A link is moved, not its
    /// target.
    ///
    /// # Errors
    ///
    /// `PATH_EXISTS`, `PATH_INVALID` for a folder moved into itself, those
    /// of [`Root::resolve`].
    pub fn move_into(&self, rel: &str, folder: &str) -> Result<String, AppError> {
        let from = self.item(rel)?;
        let rel = rel.trim_end_matches('/');
        if parent_of(rel) == folder {
            return Ok(rel.to_string());
        }
        self.refuse_inside(&from, folder)?;
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let (to, new_rel) = self.new_item(folder, name)?;
        std::fs::rename(&from, &to).map_err(|e| written_error(rel, &e))?;
        Ok(new_rel)
    }

    /// Copies the file or folder `rel` into the folder `folder`, as
    /// `name (2)` when its name is taken; the path of the copy.
    ///
    /// # Errors
    ///
    /// Those of [`Root::duplicate`], `PATH_INVALID` for a folder copied into
    /// itself.
    pub fn copy_into(&self, rel: &str, folder: &str) -> Result<String, AppError> {
        let source = self.resolve(rel)?;
        let name = rel.trim_end_matches('/').rsplit('/').next().unwrap_or(rel);
        self.copy_as(&source, folder, name)
    }

    /// Copies a file or a folder of the computer, chosen by the user, into
    /// the folder `folder`; the path of the copy.
    ///
    /// # Errors
    ///
    /// Those of [`Root::copy_into`].
    pub fn import(&self, source: &Path, folder: &str) -> Result<String, AppError> {
        let shown = source.to_string_lossy();
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| invalid(&shown))?;
        std::fs::metadata(source).map_err(|e| read_error(&shown, &e))?;
        self.copy_as(source, folder, name)
    }

    fn copy_as(&self, source: &Path, folder: &str, name: &str) -> Result<String, AppError> {
        self.refuse_inside(source, folder)?;
        let (to, rel) = match self.new_item(folder, name) {
            Err(e) if e.code() == ErrorCode::PathExists => self.free_name(folder, name)?,
            other => other?,
        };
        copy_item(source, &to, &rel)?;
        Ok(rel)
    }

    /// Refuses the folder `source` when `folder` is it, or is inside it.
    fn refuse_inside(&self, source: &Path, folder: &str) -> Result<(), AppError> {
        let real = |path: &Path| std::fs::canonicalize(path).map_err(|e| read_error(folder, &e));
        if source.is_dir() && real(&self.resolve(folder)?)?.starts_with(real(source)?) {
            return Err(invalid(folder));
        }
        Ok(())
    }

    /// The next free name for a copy of `name` in `folder`.
    fn free_name(&self, folder: &str, name: &str) -> Result<(PathBuf, String), AppError> {
        (2..1000)
            .find_map(|n| match self.new_item(folder, &copy_name(name, n)) {
                Err(e) if e.code() == ErrorCode::PathExists => None,
                other => Some(other),
            })
            .unwrap_or_else(|| Err(exists(&join(folder, name))))
    }

    /// Gives the file or folder `rel` the name `name`, in the same folder;
    /// its new path. A link is renamed, not its target.
    ///
    /// # Errors
    ///
    /// As [`Root::create_file`]; `PATH_INVALID` for the project itself.
    pub fn rename(&self, rel: &str, name: &str) -> Result<String, AppError> {
        let from = self.item(rel)?;
        let folder = parent_of(rel.trim_end_matches('/'));
        let old = from.file_name().map(|n| n.to_string_lossy().into_owned());
        if old.as_deref() == Some(name) {
            return Ok(join(folder, name));
        }
        // Only the case changes: the same item on Windows.
        let (to, new_rel) = if old
            .as_deref()
            .is_some_and(|o| o.to_lowercase() == name.to_lowercase())
        {
            match self.new_item(folder, name) {
                Ok(found) => found,
                Err(e) if e.code() == ErrorCode::PathExists => {
                    (from.with_file_name(name), join(folder, name))
                }
                Err(e) => return Err(e),
            }
        } else {
            self.new_item(folder, name)?
        };
        std::fs::rename(&from, &to).map_err(|e| written_error(rel, &e))?;
        Ok(new_rel)
    }

    /// Copies the file or folder `rel` beside it, as `name (2)`; the path
    /// of the copy. The links inside a folder are not copied.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`], `INVALID_ARGUMENT` (`field`: `size`)
    /// above [`MAX_COPIED`] items, `PATH_EXISTS` when no name is free.
    pub fn duplicate(&self, rel: &str) -> Result<String, AppError> {
        let source = self.resolve(rel)?;
        let rel = rel.trim_end_matches('/');
        let folder = parent_of(rel);
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let (to, new_rel) = self.free_name(folder, name)?;
        copy_item(&source, &to, rel)?;
        Ok(new_rel)
    }

    /// Hands the file or folder `rel` to `trash`, which moves it to the
    /// recycle bin. A link goes, not its target.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID` for the project itself, those of [`Root::resolve`]
    /// and of `trash`.
    pub fn trash(
        &self,
        rel: &str,
        trash: impl FnOnce(&Path) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        trash(&self.item(rel)?)
    }
}

/// Copies a file or a folder to `to`, which is free; a folder copied in part
/// is removed.
fn copy_item(source: &Path, to: &Path, rel: &str) -> Result<(), AppError> {
    if source.is_dir() {
        let mut count = 0;
        copy_folder(source, to, &mut count).map_err(|e| {
            let _ = std::fs::remove_dir_all(to);
            e.param("path", rel)
        })
    } else {
        std::fs::copy(source, to)
            .map(|_| ())
            .map_err(|e| written_error(rel, &e))
    }
}

/// Copies the content of `from` into the new folder `to`.
fn copy_folder(from: &Path, to: &Path, count: &mut usize) -> Result<(), AppError> {
    let failed = |e: std::io::Error| AppError::new(ErrorCode::Internal).with_cause(e);
    std::fs::create_dir(to).map_err(failed)?;
    for item in std::fs::read_dir(from).map_err(failed)? {
        let item = item.map_err(failed)?;
        *count += 1;
        if *count > MAX_COPIED {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        let kind = item.file_type().map_err(failed)?;
        let target = to.join(item.file_name());
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            copy_folder(&item.path(), &target, count)?;
        } else {
            std::fs::copy(item.path(), &target).map_err(failed)?;
        }
    }
    Ok(())
}

fn written_error(rel: &str, e: &std::io::Error) -> AppError {
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        return exists(rel);
    }
    read_error(rel, e)
}

#[cfg(test)]
mod tests {
    use super::copy_name;

    #[test]
    fn copies_are_numbered_before_the_extension() {
        assert_eq!(copy_name("a.txt", 2), "a (2).txt");
        assert_eq!(copy_name("a.tar.gz", 3), "a.tar (3).gz");
        assert_eq!(copy_name(".env", 2), ".env (2)");
        assert_eq!(copy_name("src", 2), "src (2)");
    }
}
