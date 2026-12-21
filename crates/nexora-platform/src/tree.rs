//! Copies of whole folders, for a move to another drive: files, hidden
//! folders and links, which are made again and never followed.

use std::io;
use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode, pathguard};

use crate::files::path_error;

/// `path` once the folder `old` that holds it became `new`; unchanged when
/// it is elsewhere.
#[must_use]
pub fn rebase(path: &Path, old: &Path, new: &Path) -> PathBuf {
    if !pathguard::within(old, path) {
        return path.to_path_buf();
    }
    let mut out = new.to_path_buf();
    out.extend(path.components().skip(old.components().count()));
    out
}

/// How many files `copy` will copy from `dir` (links count, folders do not).
///
/// # Errors
///
/// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`, the errors of `gate`.
pub fn count(dir: &Path, gate: &dyn Fn() -> Result<(), AppError>) -> Result<i64, AppError> {
    let mut total = 0;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        gate()?;
        for entry in std::fs::read_dir(&dir).map_err(|e| path_error(e, &dir))? {
            let entry = entry.map_err(|e| path_error(e, &dir))?;
            let kind = entry.file_type().map_err(|e| path_error(e, &entry.path()))?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else {
                total += 1;
            }
        }
    }
    Ok(total)
}

/// Copies the folder `from` to `to`, which must not exist. A link into
/// `from` points into `home` afterwards, the folder `to` will become.
/// `gate` runs before each file (cancellation); `done` gets the number of
/// files copied. What was copied stays after an error: the caller removes
/// it.
///
/// # Errors
///
/// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`, `INTERNAL` (disk full, file
/// changed during the copy), the errors of `gate`.
pub fn copy(
    from: &Path,
    to: &Path,
    home: &Path,
    gate: &dyn Fn() -> Result<(), AppError>,
    done: &dyn Fn(i64),
) -> Result<(), AppError> {
    let mut copied = 0;
    let mut pending = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((source, target)) = pending.pop() {
        std::fs::create_dir(&target).map_err(|e| path_error(e, &target))?;
        copy_attributes(&source, &target);
        for entry in std::fs::read_dir(&source).map_err(|e| path_error(e, &source))? {
            gate()?;
            let entry = entry.map_err(|e| path_error(e, &source))?;
            let (path, dest) = (entry.path(), target.join(entry.file_name()));
            let kind = entry.file_type().map_err(|e| path_error(e, &path))?;
            if kind.is_dir() {
                pending.push((path, dest));
                continue;
            }
            if kind.is_symlink() {
                copy_link(&path, &dest, from, home).map_err(|e| path_error(e, &path))?;
            } else {
                let written = std::fs::copy(&path, &dest).map_err(|e| path_error(e, &path))?;
                let expected = entry.metadata().map_err(|e| path_error(e, &path))?.len();
                if written != expected {
                    return Err(AppError::new(ErrorCode::Internal)
                        .with_cause(format!("{written} bytes copied of {expected}")));
                }
            }
            copied += 1;
            done(copied);
        }
    }
    Ok(())
}

/// Makes the link `path` again at `dest`.
fn copy_link(path: &Path, dest: &Path, from: &Path, home: &Path) -> io::Result<()> {
    let target = std::fs::read_link(path)?;
    // A relative target keeps its meaning: both ends move together, unless
    // it leaves the folder.
    let absolute = if target.is_absolute() {
        target.clone()
    } else {
        let joined = path.parent().unwrap_or(from).join(&target);
        pathguard::clean(&joined.to_string_lossy())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?
    };
    let moved = if target.is_relative() && pathguard::within(from, &absolute) {
        target
    } else {
        rebase(&absolute, from, home)
    };
    make_link(path, &moved, &rebase(&absolute, from, home), dest)
}

#[cfg(windows)]
fn make_link(path: &Path, target: &Path, absolute: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::fs::{FileTypeExt, symlink_dir, symlink_file};
    // Symbolic links need a privilege most users lack: a folder falls back
    // to a junction, a file to its content.
    if std::fs::symlink_metadata(path)?.file_type().is_symlink_dir() {
        if target.is_relative() && symlink_dir(target, dest).is_ok() {
            return Ok(());
        }
        return crate::junction::create(absolute, dest);
    }
    symlink_file(target, dest).or_else(|_| std::fs::copy(path, dest).map(drop))
}

#[cfg(not(windows))]
fn make_link(_: &Path, target: &Path, _: &Path, dest: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, dest)
}

/// Gives `to` the attributes of the folder `from`: `.git` stays hidden.
#[cfg(windows)]
fn copy_attributes(from: &Path, to: &Path) {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, SetFileAttributesW};
    use windows::core::HSTRING;

    /// Read-only, hidden, system: what a folder keeps.
    const KEPT: u32 = 0x1 | 0x2 | 0x4;
    let Ok(meta) = std::fs::symlink_metadata(from) else {
        return;
    };
    let flags = meta.file_attributes() & KEPT;
    if flags != 0 {
        // SAFETY: the name is a valid NUL-terminated wide string owned by
        // `HSTRING` for the whole call.
        let _ =
            unsafe { SetFileAttributesW(&HSTRING::from(to.as_os_str()), FILE_FLAGS_AND_ATTRIBUTES(flags)) };
    }
}

#[cfg(not(windows))]
fn copy_attributes(_: &Path, _: &Path) {}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::files::attributes;
    use crate::junction;

    #[test]
    fn a_path_follows_its_folder() {
        let (old, new) = (Path::new(r"C:\Dev\app"), Path::new(r"D:\repos\app"));
        assert_eq!(
            rebase(Path::new(r"c:\dev\APP\src\a.rs"), old, new),
            new.join(r"src\a.rs")
        );
        assert_eq!(rebase(old, old, new), new);
        let other = Path::new(r"C:\Dev\app2");
        assert_eq!(rebase(other, old, new), other);
    }

    #[test]
    fn a_folder_is_copied_with_its_links_and_attributes() {
        let dir = tempfile::tempdir().unwrap();
        let root = pathguard::clean(&dir.path().to_string_lossy()).unwrap();
        let (from, to, home) = (root.join("from"), root.join("tmp"), root.join("home"));
        std::fs::create_dir_all(from.join("a").join("b")).unwrap();
        std::fs::create_dir_all(root.join("outside")).unwrap();
        std::fs::write(from.join("a").join("b").join("f.txt"), "content").unwrap();
        // Read-only, as the objects of Git.
        let object = from.join("object");
        std::fs::write(&object, "x").unwrap();
        let mut rights = std::fs::metadata(&object).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&object, rights).unwrap();
        junction::create(&from.join("a"), &from.join("inside")).unwrap();
        junction::create(&root.join("outside"), &from.join("away")).unwrap();
        let done = std::cell::Cell::new(0);
        assert_eq!(count(&from, &|| Ok(())).unwrap(), 4);
        copy(&from, &to, &home, &|| Ok(()), &|n| done.set(n)).unwrap();
        assert_eq!(done.get(), 4);
        std::fs::rename(&to, &home).unwrap();
        let text = std::fs::read_to_string(home.join("inside").join("b").join("f.txt")).unwrap();
        assert_eq!(text, "content");
        assert!(attributes(&home.join("inside")).unwrap().reparse_point);
        assert_eq!(std::fs::read_link(home.join("inside")).unwrap(), home.join("a"));
        assert_eq!(
            std::fs::read_link(home.join("away")).unwrap(),
            root.join("outside")
        );
        assert!(
            std::fs::metadata(home.join("object"))
                .unwrap()
                .permissions()
                .readonly()
        );
    }

    #[test]
    fn a_cancelled_copy_stops() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("from");
        std::fs::create_dir(&from).unwrap();
        std::fs::write(from.join("f"), "x").unwrap();
        let to = dir.path().join("to");
        let stop = || Err(AppError::new(ErrorCode::Cancelled));
        let error = copy(&from, &to, &to, &stop, &|_| ()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Cancelled);
        assert!(!to.join("f").exists());
    }
}
