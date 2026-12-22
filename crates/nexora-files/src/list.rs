//! The content of a folder.

use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use nexora_core::pathguard::{self, Guard};
use nexora_core::{AppError, ErrorCode};

/// Most entries given for a folder.
pub const MAX_ENTRIES: usize = 20_000;

/// Folders of dependencies and builds: never searched, shown pale.
const HEAVY: &[&str] = &[
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".gradle",
    ".next",
    ".nuxt",
    "bower_components",
    ".terraform",
];

/// Extensions Windows runs when the file is opened.
const PROGRAMS: &[&str] = &[
    "exe",
    "com",
    "scr",
    "pif",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "ws",
    "wsf",
    "wsh",
    "wsc",
    "hta",
    "msi",
    "msp",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appinstaller",
    "msc",
    "cpl",
    "gadget",
    "application",
    "appref-ms",
    "jar",
    "jnlp",
    "reg",
    "inf",
    "lnk",
    "url",
    "scf",
    "library-ms",
    "settingcontent-ms",
    "chm",
    "hlp",
    "sct",
    "shb",
    "shs",
    "py",
    "pyw",
    "pyz",
    "rb",
    "pl",
    "sh",
    "bash",
    "diagcab",
    "xll",
    "docm",
    "xlsm",
    "pptm",
    "iso",
    "img",
    "vhd",
    "vhdx",
];

/// What an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A folder, or a link to one inside the project.
    Folder,
    /// Anything else.
    File,
}

/// Where a link leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    /// Inside the project: followed.
    Inside,
    /// Outside of it: shown, never followed.
    Outside,
    /// Nowhere.
    Broken,
}

/// An entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// Its path in the project, `/`-separated.
    pub path: String,
    /// Folder or file.
    pub kind: Kind,
    /// Size of a file, in bytes.
    pub size: u64,
    /// Last change, Unix milliseconds (0: unknown).
    pub modified: i64,
    /// Hidden by Windows, or named with a leading dot.
    pub hidden: bool,
    /// Set for a symbolic link or a junction.
    pub link: Option<Link>,
}

/// The content of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Folders first, then by name.
    pub entries: Vec<Entry>,
    /// There were more than [`MAX_ENTRIES`].
    pub truncated: bool,
}

/// The folder of a project: the only door to its files.
#[derive(Clone, Debug)]
pub struct Root {
    pub(crate) guard: Guard,
    pub(crate) path: PathBuf,
}

/// Whether `name` is a folder of dependencies or builds.
#[must_use]
pub fn is_heavy(name: &str) -> bool {
    HEAVY.iter().any(|h| h.eq_ignore_ascii_case(name))
}

/// Whether opening `name` with its default application may run it.
#[must_use]
pub fn is_program(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PROGRAMS.iter().any(|p| p.eq_ignore_ascii_case(e)))
}

/// The folder of a path, empty at the root of the project.
#[must_use]
pub fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

pub(crate) fn modified(meta: &Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(windows)]
fn hidden_by_system(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    meta.file_attributes() & HIDDEN != 0
}

#[cfg(not(windows))]
fn hidden_by_system(_: &Metadata) -> bool {
    false
}

pub(crate) fn read_error(path: &str, e: &std::io::Error) -> AppError {
    let code = match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => ErrorCode::PathNotFound,
        std::io::ErrorKind::PermissionDenied => ErrorCode::PathAccessDenied,
        _ => ErrorCode::Internal,
    };
    AppError::new(code).param("path", path)
}

/// Whether a link leads to a network share, straight or through other links:
/// only looking at such a target would connect to its server.
fn leads_to_network(link: &Path) -> bool {
    let mut at = link.to_path_buf();
    for _ in 0..16 {
        let Ok(target) = std::fs::read_link(&at) else {
            return false;
        };
        let text = target.to_string_lossy().replace('/', r"\");
        let local = text.strip_prefix(r"\\?\").or_else(|| text.strip_prefix(r"\??\"));
        if text.starts_with(r"\\") && local.is_none_or(|l| l.as_bytes().get(1) != Some(&b':')) {
            return true;
        }
        at = at.parent().unwrap_or(&at).join(target);
    }
    false
}

impl Root {
    /// The project whose folder is `path`.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`.
    pub fn new(path: &str) -> Result<Self, AppError> {
        let guard = Guard::new(&[path])?;
        let path = guard.roots().first().cloned().unwrap_or_default();
        Ok(Self { guard, path })
    }

    /// Its folder, links resolved.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The real path of `rel` (empty: the project), which must exist.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `PATH_OUTSIDE_ROOT` (`..`, a link that leaves the
    /// project), `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`.
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, AppError> {
        if rel.is_empty() {
            return Ok(self.path.clone());
        }
        self.guard.join(&self.path, rel)
    }

    /// Where `rel` is, its own links kept: the path to show and to copy.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`].
    pub fn shown_path(&self, rel: &str) -> Result<PathBuf, AppError> {
        self.resolve(rel)?;
        pathguard::clean(&self.path.join(rel).to_string_lossy())
    }

    fn link_of(&self, path: &Path) -> (Link, Option<Metadata>) {
        if leads_to_network(path) {
            return (Link::Outside, None);
        }
        match self.guard.resolve(&path.to_string_lossy()) {
            Ok(target) => (Link::Inside, std::fs::metadata(target).ok()),
            Err(e) if e.code() == ErrorCode::PathOutsideRoot => (Link::Outside, None),
            Err(_) => (Link::Broken, None),
        }
    }

    /// The content of the folder `rel` (empty: the project). The `.git`
    /// folder is left out.
    ///
    /// # Errors
    ///
    /// Those of [`Root::resolve`], `INTERNAL`.
    pub fn list(&self, rel: &str) -> Result<Listing, AppError> {
        let dir = self.resolve(rel)?;
        let rel = rel.replace('\\', "/");
        let rel = rel.trim_end_matches('/');
        let mut listing = Listing::default();
        for item in std::fs::read_dir(&dir).map_err(|e| read_error(rel, &e))? {
            let Ok(item) = item else { continue };
            // A name that is not text cannot be given back.
            let Ok(name) = item.file_name().into_string() else {
                continue;
            };
            if name.eq_ignore_ascii_case(".git") {
                continue;
            }
            if listing.entries.len() == MAX_ENTRIES {
                listing.truncated = true;
                break;
            }
            // On Windows, read with the folder: no access per file.
            let Ok(own) = item.metadata() else { continue };
            let (link, target) = if own.is_symlink() {
                let (link, target) = self.link_of(&item.path());
                (Some(link), target)
            } else {
                (None, None)
            };
            let meta = target.as_ref().unwrap_or(&own);
            let folder = meta.is_dir() && !meta.is_symlink();
            listing.entries.push(Entry {
                path: if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                },
                kind: if folder { Kind::Folder } else { Kind::File },
                size: if folder { 0 } else { meta.len() },
                modified: modified(meta),
                hidden: name.starts_with('.') || hidden_by_system(&own),
                link,
                name,
            });
        }
        listing
            .entries
            .sort_by_cached_key(|e| (e.kind, e.name.to_lowercase(), e.name.clone()));
        Ok(listing)
    }
}
