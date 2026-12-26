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

/// A file from this size on reports its progress while it is copied.
#[cfg(windows)]
const LARGE: u64 = 8 * 1024 * 1024;

/// How many bytes `copy` will copy from `dir` (links and folders count for
/// nothing).
///
/// # Errors
///
/// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`, the errors of `gate`.
pub fn size(dir: &Path, gate: &dyn Fn() -> Result<(), AppError>) -> Result<u64, AppError> {
    let mut total = 0;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        gate()?;
        for entry in std::fs::read_dir(&dir).map_err(|e| path_error(e, &dir))? {
            let entry = entry.map_err(|e| path_error(e, &dir))?;
            let kind = entry.file_type().map_err(|e| path_error(e, &entry.path()))?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                total += entry.metadata().map_err(|e| path_error(e, &entry.path()))?.len();
            }
        }
    }
    Ok(total)
}

/// Copies the folder `from` to `to`, which must not exist. A link into
/// `from` points into `home` afterwards, the folder `to` will become.
/// `gate` runs before each file and during the large ones (cancellation);
/// `done` gets the number of bytes copied. What was copied stays after an
/// error: the caller removes it.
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
    done: &dyn Fn(u64),
) -> Result<(), AppError> {
    let mut copied = 0_u64;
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
                let expected = entry.metadata().map_err(|e| path_error(e, &path))?.len();
                let written = copy_file(&path, &dest, expected, gate, &|part| done(copied + part))?;
                if written != expected {
                    return Err(AppError::new(ErrorCode::Internal)
                        .with_cause(format!("{written} bytes copied of {expected}")));
                }
                if let Ok(meta) = entry.metadata() {
                    keep_creation(&meta, &dest);
                }
                copied += written;
                done(copied);
            }
        }
    }
    Ok(())
}

/// Copies the file `path` of `len` bytes to `dest`; returns the bytes
/// copied.
fn copy_file(
    path: &Path,
    dest: &Path,
    len: u64,
    gate: &dyn Fn() -> Result<(), AppError>,
    done: &dyn Fn(u64),
) -> Result<u64, AppError> {
    #[cfg(windows)]
    if len >= LARGE {
        copy_large(path, dest, gate, done)?;
        return dest
            .symlink_metadata()
            .map(|m| m.len())
            .map_err(|e| path_error(e, dest));
    }
    #[cfg(not(windows))]
    let _ = (len, gate, done);
    std::fs::copy(path, dest).map_err(|e| path_error(e, path))
}

/// Gives the copy `dest` the creation time of its original. Git compares it
/// with the one in its index: another one makes it read every file again at
/// each status, for minutes in a large repository. Without it the copy is
/// still good, so a failure is ignored.
#[cfg(windows)]
fn keep_creation(original: &std::fs::Metadata, dest: &Path) {
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    /// Enough to change the times, even of a read-only file.
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    let Ok(created) = original.created() else {
        return;
    };
    let _ = std::fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .open(dest)
        .and_then(|file| file.set_times(std::fs::FileTimes::new().set_created(created)));
}

#[cfg(not(windows))]
fn keep_creation(_: &std::fs::Metadata, _: &Path) {}

/// What the copy of a large file tells, and what stopped it.
#[cfg(windows)]
struct Watch<'a> {
    gate: &'a dyn Fn() -> Result<(), AppError>,
    done: &'a dyn Fn(u64),
    stopped: std::cell::RefCell<Option<AppError>>,
}

/// As `std::fs::copy`, with the progress of the file; Windows removes a
/// copy that `gate` stops.
#[cfg(windows)]
fn copy_large(
    path: &Path,
    dest: &Path,
    gate: &dyn Fn() -> Result<(), AppError>,
    done: &dyn Fn(u64),
) -> Result<(), AppError> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        COPYFILE_FLAGS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, LPPROGRESS_ROUTINE_CALLBACK_REASON,
        PROGRESS_CANCEL, PROGRESS_CONTINUE,
    };
    use windows::core::HSTRING;

    unsafe extern "system" fn step(
        _: i64,
        copied: i64,
        _: i64,
        _: i64,
        _: u32,
        _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _: HANDLE,
        _: HANDLE,
        data: *const core::ffi::c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        // SAFETY: `data` is the `Watch` given to `CopyFileExW` below, which
        // outlives that call; Windows calls back on the same thread.
        let watch = unsafe { &*data.cast::<Watch<'_>>() };
        if let Err(e) = (watch.gate)() {
            *watch.stopped.borrow_mut() = Some(e);
            return PROGRESS_CANCEL;
        }
        (watch.done)(u64::try_from(copied).unwrap_or(0));
        PROGRESS_CONTINUE
    }

    let watch = Watch {
        gate,
        done,
        stopped: std::cell::RefCell::default(),
    };
    let (from, to) = (
        HSTRING::from(pathguard::long_path(path).as_os_str()),
        HSTRING::from(pathguard::long_path(dest).as_os_str()),
    );
    // SAFETY: both names are valid NUL-terminated wide strings, and `watch`
    // lives until the call returns.
    let result = unsafe {
        CopyFileExW(
            &from,
            &to,
            Some(step),
            Some((&raw const watch).cast()),
            None,
            COPYFILE_FLAGS(0),
        )
    };
    if let Some(e) = watch.stopped.into_inner() {
        return Err(e);
    }
    // The Windows code is the low half of the HRESULT.
    result.map_err(|e| path_error(io::Error::from_raw_os_error(e.code().0 & 0xFFFF), path))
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
        std::thread::sleep(std::time::Duration::from_millis(30));
        let done = std::cell::Cell::new(0);
        // "content" and "x": the links count for nothing.
        assert_eq!(size(&from, &|| Ok(())).unwrap(), 8);
        copy(&from, &to, &home, &|| Ok(()), &|n| done.set(n)).unwrap();
        assert_eq!(done.get(), 8);
        std::fs::rename(&to, &home).unwrap();
        // What Git compares with its index.
        for file in ["object", r"a\b\f.txt"] {
            let [old, new] = [&from, &home].map(|d| std::fs::metadata(d.join(file)).unwrap());
            assert_eq!(old.created().unwrap(), new.created().unwrap(), "{file}");
            assert_eq!(old.modified().unwrap(), new.modified().unwrap(), "{file}");
        }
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
    fn a_large_file_tells_its_progress_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        let root = pathguard::clean(&dir.path().to_string_lossy()).unwrap();
        // Past the 260 characters of the old Windows functions.
        let from = root.join("from");
        let deep = from.join("d".repeat(120)).join("e".repeat(120));
        std::fs::create_dir_all(&deep).unwrap();
        let bytes: Vec<u8> = (0..LARGE * 2).map(|i| (i % 251) as u8).collect();
        std::fs::write(deep.join("pack"), &bytes).unwrap();
        let steps = std::cell::RefCell::new(Vec::new());
        let to = root.join("to");
        copy(&from, &to, &to, &|| Ok(()), &|n| steps.borrow_mut().push(n)).unwrap();
        let steps = steps.into_inner();
        assert!(steps.is_sorted());
        assert!(steps.iter().any(|n| *n > 0 && *n < LARGE * 2), "{steps:?}");
        assert_eq!(steps.last(), Some(&(LARGE * 2)));
        let copied = to.join("d".repeat(120)).join("e".repeat(120)).join("pack");
        assert!(std::fs::read(copied).unwrap() == bytes);

        let begun = std::cell::Cell::new(false);
        let gate = || {
            if begun.get() {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            Ok(())
        };
        let other = root.join("other");
        let error = copy(&from, &other, &other, &gate, &|n| begun.set(n > 0)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Cancelled);
        let left = other.join("d".repeat(120)).join("e".repeat(120)).join("pack");
        assert!(!left.exists());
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
