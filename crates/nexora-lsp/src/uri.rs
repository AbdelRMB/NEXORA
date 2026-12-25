//! Paths as `file:` addresses, and back.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The address of an absolute path.
#[must_use]
pub fn from_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let (host, text) = match text.strip_prefix("//") {
        // \\server\share: the server is the host.
        Some(rest) => {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            (host.to_string(), format!("/{path}"))
        }
        None if text.starts_with('/') => (String::new(), text),
        None => (String::new(), format!("/{text}")),
    };
    let mut out = format!("file://{host}");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The path of a `file:` address; `None` for another one.
#[must_use]
pub fn to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(rest.len());
    let mut left = rest.bytes();
    while let Some(b) = left.next() {
        if b == b'%' {
            let pair = [left.next()?, left.next()?];
            let hex = std::str::from_utf8(&pair).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    if text.contains('\0') {
        return None;
    }
    let drive = text.as_bytes().get(2) == Some(&b':');
    let text = match text.strip_prefix('/') {
        Some(local) if drive => local.to_string(),
        Some(_) if cfg!(windows) => return None,
        Some(_) => text,
        None => format!("//{text}"),
    };
    Some(PathBuf::from(if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text
    }))
}

/// `path` in the folder `root`, with `/`: `None` outside of it.
#[must_use]
pub fn inside(root: &Path, path: &Path) -> Option<String> {
    let mut parts = path.components();
    for part in root.components() {
        let other = parts.next()?;
        let (a, b) = (part.as_os_str(), other.as_os_str());
        // The letter of a drive comes in either case.
        if !(a == b
            || cfg!(windows) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase())
        {
            return None;
        }
    }
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        match part {
            std::path::Component::Normal(name) => out.push(name.to_str()?.to_string()),
            _ => return None,
        }
    }
    (!out.is_empty()).then(|| out.join("/"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn paths_come_back() {
        for (path, uri) in [
            (r"C:\a b\é#1.rs", "file:///C:/a%20b/%C3%A9%231.rs"),
            (r"\\host\share\x.rs", "file://host/share/x.rs"),
        ] {
            assert_eq!(from_path(Path::new(path)), uri);
            assert_eq!(to_path(uri), Some(PathBuf::from(path)));
        }
        assert_eq!(to_path("file:///c%3A/x.rs"), Some(PathBuf::from(r"c:\x.rs")));
        assert_eq!(to_path("untitled:x"), None);
        assert_eq!(to_path("file:///c%3"), None);
        assert_eq!(to_path("file:///tmp/x"), None);
    }

    #[test]
    fn only_the_files_of_the_project_are_inside() {
        let root = Path::new(r"C:\Dev\App");
        assert_eq!(
            inside(root, Path::new(r"c:\dev\app\src\a.rs")).as_deref(),
            Some("src/a.rs")
        );
        assert_eq!(inside(root, Path::new(r"C:\Dev\App2\a.rs")), None);
        assert_eq!(inside(root, Path::new(r"C:\Dev\App\..\a.rs")), None);
        assert_eq!(inside(root, root), None);
    }
}
