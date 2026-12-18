//! Validation of filesystem paths received from outside the process
//! (interface, plugins, configuration).
//!
//! Every path that reaches a filesystem operation goes through [`clean`]
//! (syntax) and, when it must stay inside a known folder, through a
//! [`Guard`], which also resolves links so that a symbolic link or a
//! junction cannot escape.

use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, ErrorCode};

/// The longest accepted path, in bytes.
pub const MAX_LENGTH: usize = 32_767;

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6",
    "COM7", "COM8", "COM9", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    "COM¹", "COM²", "COM³", "LPT¹", "LPT²", "LPT³",
];

fn invalid(path: &str, reason: &'static str) -> AppError {
    AppError::new(ErrorCode::PathInvalid)
        .param("path", path)
        .with_cause(reason)
}

fn outside(path: &str) -> AppError {
    AppError::new(ErrorCode::PathOutsideRoot).param("path", path)
}

/// Checks that `path` is a syntactically safe absolute path and returns it
/// cleaned (one separator style, `.` and `..` resolved lexically). It does
/// not touch the filesystem.
///
/// Refused: empty or relative paths, NUL bytes, paths longer than
/// [`MAX_LENGTH`] and, on Windows, device paths (`\\.\`, `\\?\`, reserved
/// names such as `CON` or `COM1`), forbidden characters and NTFS alternate
/// data streams (`file:stream`).
///
/// # Errors
///
/// `PATH_INVALID` or `PATH_TOO_LONG` (parameter `path`).
pub fn clean(path: &str) -> Result<PathBuf, AppError> {
    clean_with(path, cfg!(windows))
}

fn clean_with(path: &str, windows: bool) -> Result<PathBuf, AppError> {
    if path.is_empty() {
        return Err(invalid(path, "empty path"));
    }
    if path.contains('\0') {
        return Err(invalid(path, "NUL byte"));
    }
    if path.len() > MAX_LENGTH {
        let start: String = path.chars().take(64).collect();
        return Err(AppError::new(ErrorCode::PathTooLong).param("path", format!("{start}…")));
    }
    if windows {
        check_windows(path)?;
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err(invalid(path, "relative path"));
    }
    Ok(lexical_clean(p))
}

fn check_windows(path: &str) -> Result<(), AppError> {
    let slashed = path.replace('/', "\\");
    if slashed.starts_with(r"\\.\") || slashed.starts_with(r"\\?\") || slashed.starts_with(r"\??\") {
        return Err(invalid(path, "device namespace"));
    }
    let bytes = slashed.as_bytes();
    let rest = if bytes.len() >= 2 && bytes[1] == b':' {
        &slashed[2..]
    } else {
        &slashed[..]
    };
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        if part.contains([':', '*', '?', '"', '<', '>', '|']) {
            return Err(invalid(path, "forbidden character or alternate data stream"));
        }
        let base = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
        if WINDOWS_RESERVED.contains(&base.to_uppercase().as_str()) {
            return Err(invalid(path, "reserved device name"));
        }
        if part.ends_with(' ') || (part.ends_with('.') && part != "." && part != "..") {
            return Err(invalid(path, "trailing space or dot"));
        }
    }
    Ok(())
}

/// Resolves `.` and `..` without touching the filesystem; `..` never goes
/// above the root.
fn lexical_clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut depth = 0_usize;
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if depth > 0 {
                    out.pop();
                    depth -= 1;
                }
            }
            Component::Normal(part) => {
                out.push(part);
                depth += 1;
            }
        }
    }
    out
}

/// The comparison key of a cleaned absolute path: on Windows and macOS,
/// whose filesystems ignore case by default, it is lower-cased with one
/// separator style. Two paths with the same key are the same location
/// (links aside).
#[must_use]
pub fn key(path: &Path) -> String {
    key_for(&path.to_string_lossy(), std::env::consts::OS)
}

fn key_for(path: &str, os: &str) -> String {
    match os {
        "windows" => path
            .replace('/', "\\")
            .to_lowercase()
            .trim_end_matches('\\')
            .to_string(),
        "macos" => path.to_lowercase().trim_end_matches('/').to_string(),
        _ if path == "/" => path.to_string(),
        _ => path.trim_end_matches('/').to_string(),
    }
}

/// Whether `path` is `root` or inside it. Both must be cleaned absolute
/// paths; links are not resolved.
#[must_use]
pub fn within(root: &Path, path: &Path) -> bool {
    within_keys(&key(root), &key(path), std::path::MAIN_SEPARATOR_STR)
}

fn within_keys(root: &str, path: &str, separator: &str) -> bool {
    root == path
        || root == "/"
        || path
            .strip_prefix(root)
            .is_some_and(|rest| rest.starts_with(separator))
}

/// The `\\?\` form of a cleaned absolute path, which lifts the 260-character
/// limit of the Win32 functions. Only for direct system calls: the standard
/// library already handles long paths.
#[must_use]
pub fn long_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if text.starts_with(r"\\?\") {
        path.to_path_buf()
    } else if let Some(unc) = text.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else {
        PathBuf::from(format!(r"\\?\{text}"))
    }
}

/// Removes the `\\?\` prefix that `canonicalize` adds on Windows.
fn simplify(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else if let Some(local) = text.strip_prefix(r"\\?\") {
        PathBuf::from(local)
    } else {
        path
    }
}

/// Cleans `path`, resolves every link in it and returns the target, which
/// must exist.
fn resolve_existing(path: &str) -> Result<PathBuf, AppError> {
    let cleaned = clean(path)?;
    match std::fs::canonicalize(&cleaned) {
        Ok(resolved) => Ok(simplify(resolved)),
        Err(e) => Err(match e.kind() {
            ErrorKind::NotFound => AppError::new(ErrorCode::PathNotFound),
            ErrorKind::PermissionDenied => AppError::new(ErrorCode::PathAccessDenied),
            _ => AppError::new(ErrorCode::PathInvalid),
        }
        .param("path", path)
        .with_cause(e)),
    }
}

/// Confines paths to a set of root folders, after resolving links.
#[derive(Clone, Debug)]
pub struct Guard {
    roots: Vec<PathBuf>,
}

impl Guard {
    /// A guard for the given root folders, which must exist.
    ///
    /// # Errors
    ///
    /// The errors of [`clean`], `PATH_NOT_FOUND` or `PATH_ACCESS_DENIED`.
    pub fn new<S: AsRef<str>>(roots: &[S]) -> Result<Self, AppError> {
        let roots = roots
            .iter()
            .map(|r| resolve_existing(r.as_ref()))
            .collect::<Result<_, _>>()?;
        Ok(Self { roots })
    }

    /// The resolved roots.
    #[must_use]
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Validates `path`, resolves every link in it and checks that the
    /// target is inside one of the roots. `path` must exist.
    ///
    /// # Errors
    ///
    /// The errors of [`clean`], `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED` or
    /// `PATH_OUTSIDE_ROOT`.
    pub fn resolve(&self, path: &str) -> Result<PathBuf, AppError> {
        let resolved = resolve_existing(path)?;
        self.contain(path, resolved)
    }

    /// [`Guard::resolve`] for a path that does not exist yet (a file about to
    /// be created): its parent folder must exist and be inside a root.
    ///
    /// # Errors
    ///
    /// As [`Guard::resolve`], and `PATH_INVALID` without a file name.
    pub fn resolve_new(&self, path: &str) -> Result<PathBuf, AppError> {
        let cleaned = clean(path)?;
        let (Some(name), Some(parent)) = (cleaned.file_name(), cleaned.parent()) else {
            return Err(invalid(path, "no file name"));
        };
        let parent = resolve_existing(&parent.to_string_lossy())?;
        self.contain(path, parent.join(name))
    }

    /// Joins the relative path `rel` to `root` and resolves it with
    /// [`Guard::resolve`]. `rel` must not be absolute nor contain `..`.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID` if `rel` is not relative, `PATH_OUTSIDE_ROOT` if it
    /// contains `..`, and the errors of [`Guard::resolve`].
    pub fn join(&self, root: &Path, rel: &str) -> Result<PathBuf, AppError> {
        let rel_path = Path::new(rel);
        if rel.is_empty()
            || rel_path.is_absolute()
            || rel.starts_with(['\\', '/'])
            || rel_path.components().any(|c| matches!(c, Component::Prefix(_)))
        {
            return Err(invalid(rel, "not a relative path"));
        }
        if rel.split(['/', '\\']).any(|part| part == "..") {
            return Err(outside(rel));
        }
        self.resolve(&root.join(rel).to_string_lossy())
    }

    fn contain(&self, original: &str, resolved: PathBuf) -> Result<PathBuf, AppError> {
        if self.roots.iter().any(|root| within(root, &resolved)) {
            Ok(resolved)
        } else {
            Err(outside(original))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn windows_rules() {
        let refused = [
            "",
            "relative\\path",
            "C:relative",
            r"\\.\PhysicalDrive0",
            r"\\?\C:\x",
            r"C:\dir\CON",
            r"C:\dir\nul.txt",
            r"C:\dir\COM1",
            r"C:\dir\file.txt:stream",
            r"C:\dir\file.txt::$DATA",
            r"C:\dir\a*b",
            r"C:\dir\trailing.",
            r"C:\dir\trailing ",
            "C:\\dir\0x",
        ];
        for path in refused {
            assert!(clean_with(path, true).is_err(), "{path:?} accepted");
        }
        let long = format!(r"C:\{}", "a".repeat(MAX_LENGTH));
        assert_eq!(
            clean_with(&long, true).unwrap_err().code(),
            ErrorCode::PathTooLong
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_are_cleaned() {
        let accepted = [
            (r"C:\Users\dev\project", r"C:\Users\dev\project"),
            ("C:/Users/dev/../dev/x", r"C:\Users\dev\x"),
            (r"\\server\share\repo", r"\\server\share\repo"),
            (r"C:\dir\console.log", r"C:\dir\console.log"),
            (r"C:\dir\.git\config", r"C:\dir\.git\config"),
            (r"C:\..\..\x", r"C:\x"),
        ];
        for (input, expected) in accepted {
            assert_eq!(clean(input).unwrap(), PathBuf::from(expected), "{input}");
        }
    }

    #[test]
    fn keys_and_containment() {
        assert_eq!(key_for("C:/Users/Dev/", "windows"), r"c:\users\dev");
        assert_eq!(key_for("/home/Dev/", "linux"), "/home/Dev");
        assert_eq!(key_for("/", "linux"), "/");
        let cases = [
            (r"c:\a", r"c:\a", true),
            (r"c:\a", r"c:\a\b", true),
            (r"c:\a", r"c:\ab", false),
            ("c:", r"c:\x", true),
            (r"c:\a\b", r"c:\a", false),
        ];
        for (root, path, expected) in cases {
            assert_eq!(within_keys(root, path, "\\"), expected, "{root} / {path}");
        }
    }

    #[test]
    fn long_paths() {
        assert_eq!(long_path(Path::new(r"C:\x")), PathBuf::from(r"\\?\C:\x"));
        assert_eq!(
            long_path(Path::new(r"\\srv\share\x")),
            PathBuf::from(r"\\?\UNC\srv\share\x")
        );
        assert_eq!(
            simplify(PathBuf::from(r"\\?\UNC\srv\share")),
            PathBuf::from(r"\\srv\share")
        );
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        outside: PathBuf,
        guard: Guard,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        let guard = Guard::new(&[root.to_string_lossy()]).unwrap();
        Fixture {
            _dir: dir,
            root,
            outside,
            guard,
        }
    }

    fn text(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn guard_refuses_traversal() {
        let f = fixture();
        assert!(f.guard.resolve(&text(&f.root.join("sub"))).is_ok());
        let traversal = text(&f.root.join("..").join("outside").join("secret.txt"));
        assert_eq!(
            f.guard.resolve(&traversal).unwrap_err().code(),
            ErrorCode::PathOutsideRoot
        );
        assert_eq!(
            f.guard.join(&f.root, "../outside/secret.txt").unwrap_err().code(),
            ErrorCode::PathOutsideRoot
        );
        assert!(
            f.guard.join(&f.root, &text(&f.outside)).is_err(),
            "absolute path accepted by join"
        );
        assert_eq!(
            f.guard
                .resolve(&text(&f.root.join("missing")))
                .unwrap_err()
                .code(),
            ErrorCode::PathNotFound
        );
        let created = f
            .guard
            .resolve_new(&text(&f.root.join("sub").join("new.txt")))
            .unwrap();
        assert!(created.ends_with("new.txt"));
        assert_eq!(
            f.guard
                .resolve_new(&text(&f.outside.join("new.txt")))
                .unwrap_err()
                .code(),
            ErrorCode::PathOutsideRoot
        );
    }

    #[test]
    fn guard_refuses_link_escape() {
        let f = fixture();
        let link = f.root.join("escape");
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(&f.outside, &link);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&f.outside, &link);
        if made.is_err() {
            // Symbolic links need developer mode or elevation on Windows.
            eprintln!("symbolic links unavailable: link escape not tested");
            return;
        }
        assert_eq!(
            f.guard
                .resolve(&text(&link.join("secret.txt")))
                .unwrap_err()
                .code(),
            ErrorCode::PathOutsideRoot
        );
        assert_eq!(
            f.guard.join(&f.root, "escape/secret.txt").unwrap_err().code(),
            ErrorCode::PathOutsideRoot
        );
    }

    fn piece() -> impl Strategy<Value = String> {
        prop_oneof![
            Just("..".to_string()),
            Just(".".to_string()),
            Just("sub".to_string()),
            Just("x".to_string()),
            Just("CON".to_string()),
            Just("a:b".to_string()),
            Just("\0".to_string()),
            Just("..\\..".to_string()),
            "[a-z.:\\\\/ ]{0,6}",
        ]
    }

    proptest! {
        /// Whatever the input, an accepted path stays inside the root.
        #[test]
        fn resolved_paths_never_escape(parts in prop::collection::vec(piece(), 0..6), backslash in any::<bool>()) {
            let f = fixture();
            let rel = parts.join(if backslash { "\\" } else { "/" });
            let root = f.guard.roots()[0].clone();
            for candidate in [text(&f.root.join(&rel)), rel.clone()] {
                if let Ok(got) = f.guard.resolve(&candidate) {
                    prop_assert!(within(&root, &got), "resolve({candidate:?}) escaped: {got:?}");
                }
            }
            if let Ok(got) = f.guard.join(&f.root, &rel) {
                prop_assert!(within(&root, &got), "join({rel:?}) escaped: {got:?}");
            }
        }
    }

    /// Arbitrary paths from the corpus (`fuzz/corpus/path`): a cleaned
    /// path is absolute without `.` nor `..`, and a path joined to the root
    /// never leaves it (absolute paths are not resolved: they would reach
    /// the real disks and network shares).
    /// One folder serves every case (the guard only reads it), hence a
    /// runner of its own rather than `proptest!`; it reads `PROPTEST_CASES`.
    #[test]
    fn fuzz_any_path_is_cleaned_or_refused() {
        let f = fixture();
        let root = f.guard.roots()[0].clone();
        let inputs =
            crate::fuzz::text_inputs(crate::fuzz::crate_corpus(env!("CARGO_MANIFEST_DIR"), "path"), 512);
        let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::default());
        let result = runner.run(&inputs, |path| {
            if let Ok(p) = clean(&path) {
                prop_assert!(p.is_absolute(), "{path:?} -> {p:?}");
                let dots = p
                    .components()
                    .any(|c| matches!(c, Component::ParentDir | Component::CurDir));
                prop_assert!(!dots, "{path:?} -> {p:?}");
            }
            if let Ok(got) = f.guard.join(&f.root, &path) {
                prop_assert!(within(&root, &got), "join({path:?}) escaped: {got:?}");
            }
            Ok(())
        });
        if let Err(e) = result {
            panic!("{e}");
        }
    }
}
