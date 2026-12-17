//! Unified patches (`git diff --patch`, `git show`).

/// Kind of a line of a diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineKind {
    /// In both versions.
    Context,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Deleted,
}

/// One line of a hunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// What the line is.
    pub kind: LineKind,
    /// Its text, without the line break.
    pub text: String,
    /// Line number in the old version (0 when absent there).
    pub old: u32,
    /// Line number in the new version (0 when absent there).
    pub new: u32,
    /// The line ends the file without a line break.
    pub no_newline: bool,
}

/// A block of changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hunk {
    /// `@@ -1,3 +1,4 @@ fn main`.
    pub header: String,
    /// First line in the old version.
    pub old_start: u32,
    /// Number of lines in the old version.
    pub old_lines: u32,
    /// First line in the new version.
    pub new_start: u32,
    /// Number of lines in the new version.
    pub new_lines: u32,
    /// The lines.
    pub lines: Vec<DiffLine>,
}

/// What happened to a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FileStatus {
    /// Changed in place.
    #[default]
    Modified,
    /// New.
    Added,
    /// Removed.
    Deleted,
    /// Moved.
    Renamed,
    /// Copied.
    Copied,
}

impl FileStatus {
    /// The stable name of the status.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Modified => "modified",
            Self::Added => "added",
            Self::Deleted => "deleted",
            Self::Renamed => "renamed",
            Self::Copied => "copied",
        }
    }
}

/// The diff of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDiff {
    /// Path in the new version.
    pub path: String,
    /// Source of a rename or a copy, else `path`.
    pub old_path: String,
    /// What happened to the file.
    pub status: FileStatus,
    /// Mode before (`100644`), when it changed or the file was deleted.
    pub old_mode: String,
    /// Mode after, when it changed or the file was added.
    pub new_mode: String,
    /// No text diff.
    pub binary: bool,
    /// Similarity of a rename or a copy, in percent.
    pub similarity: u32,
    /// Blocks of changes.
    pub hunks: Vec<Hunk>,
    /// Added lines.
    pub additions: u32,
    /// Deleted lines.
    pub deletions: u32,
}

/// Reads a unified patch. It accepts what git prints and ignores unknown
/// extended headers: it never fails.
#[must_use]
pub fn parse_patch(text: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut in_hunk = false;
    let (mut old_line, mut new_line) = (0u32, 0u32);
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for raw in lines {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.starts_with("diff --git ")
            || line.starts_with("diff --cc ")
            || line.starts_with("diff --combined ")
        {
            let (path, old_path) = header_paths(line);
            files.push(FileDiff {
                path,
                old_path,
                ..FileDiff::default()
            });
            in_hunk = false;
            continue;
        }
        let Some(f) = files.last_mut() else {
            continue;
        };
        let first = line.as_bytes().first().copied();
        if in_hunk && matches!(first, Some(b'+' | b'-' | b' ' | b'\\')) {
            let Some(h) = f.hunks.last_mut() else {
                continue;
            };
            let text = line[1..].to_string();
            match first {
                Some(b'+') => {
                    h.lines.push(DiffLine {
                        kind: LineKind::Added,
                        text,
                        old: 0,
                        new: new_line,
                        no_newline: false,
                    });
                    new_line += 1;
                    f.additions += 1;
                }
                Some(b'-') => {
                    h.lines.push(DiffLine {
                        kind: LineKind::Deleted,
                        text,
                        old: old_line,
                        new: 0,
                        no_newline: false,
                    });
                    old_line += 1;
                    f.deletions += 1;
                }
                Some(b' ') => {
                    h.lines.push(DiffLine {
                        kind: LineKind::Context,
                        text,
                        old: old_line,
                        new: new_line,
                        no_newline: false,
                    });
                    old_line += 1;
                    new_line += 1;
                }
                // "\ No newline at end of file"
                _ => {
                    if let Some(last) = h.lines.last_mut() {
                        last.no_newline = true;
                    }
                }
            }
            continue;
        }
        if line.starts_with("@@") {
            let h = parse_hunk_header(line);
            (old_line, new_line) = (h.old_start, h.new_start);
            f.hunks.push(h);
            in_hunk = true;
            continue;
        }
        if in_hunk && line.is_empty() {
            // An empty context line whose leading space was removed.
            if let Some(h) = f.hunks.last_mut() {
                h.lines.push(DiffLine {
                    kind: LineKind::Context,
                    text: String::new(),
                    old: old_line,
                    new: new_line,
                    no_newline: false,
                });
            }
            old_line += 1;
            new_line += 1;
            continue;
        }
        parse_extended_header(f, line);
    }
    files
}

fn parse_extended_header(f: &mut FileDiff, line: &str) {
    let after = |prefix: &str| line.strip_prefix(prefix);
    if let Some(m) = after("new file mode ") {
        f.status = FileStatus::Added;
        f.new_mode = m.to_string();
    } else if let Some(m) = after("deleted file mode ") {
        f.status = FileStatus::Deleted;
        f.old_mode = m.to_string();
    } else if let Some(m) = after("old mode ") {
        f.old_mode = m.to_string();
    } else if let Some(m) = after("new mode ") {
        f.new_mode = m.to_string();
    } else if let Some(p) = after("rename from ") {
        f.status = FileStatus::Renamed;
        f.old_path = unquote(p);
    } else if let Some(p) = after("rename to ") {
        f.path = unquote(p);
    } else if let Some(p) = after("copy from ") {
        f.status = FileStatus::Copied;
        f.old_path = unquote(p);
    } else if let Some(p) = after("copy to ") {
        f.path = unquote(p);
    } else if let Some(s) = after("similarity index ") {
        f.similarity = s.trim_end_matches('%').parse().unwrap_or(0);
    } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
        f.binary = true;
    } else if let Some(p) = after("--- ") {
        if p != "/dev/null" {
            let p = unquote(p);
            f.old_path = p.strip_prefix("a/").unwrap_or(&p).to_string();
        }
    } else if let Some(p) = after("+++ ")
        && p != "/dev/null"
    {
        let p = unquote(p);
        f.path = p.strip_prefix("b/").unwrap_or(&p).to_string();
    }
}

fn strip(p: &str, prefix: &str) -> String {
    p.strip_prefix(prefix).unwrap_or(p).to_string()
}

/// Reads `diff --git a/X b/Y`. Quoted paths are unquoted; when the paths
/// are not quoted and contain spaces, the two equal halves of a non-rename
/// are recognised. Returns the new path and the old one.
fn header_paths(line: &str) -> (String, String) {
    // After "diff --git ".
    let rest = line.splitn(3, ' ').nth(2).unwrap_or_default();
    if let Some(p) = rest
        .strip_prefix("--cc ")
        .or_else(|| rest.strip_prefix("--combined "))
    {
        return (unquote(p), unquote(p));
    }
    if rest.starts_with('"')
        && let Some((a, b)) = split_quoted(rest)
    {
        return (strip(&b, "b/"), strip(&a, "a/"));
    }
    // "a/P b/P": 2 * len(P) + 5 bytes.
    let n = rest.len();
    if n > 5 && (n - 5).is_multiple_of(2) {
        let half = (n - 5) / 2;
        if let (Some(a), Some(b)) = (rest.get(..2 + half), rest.get(3 + half..))
            && a.starts_with("a/")
            && b.starts_with("b/")
            && a[2..] == b[2..]
        {
            return (b[2..].to_string(), a[2..].to_string());
        }
    }
    if let Some(i) = rest.find(" b/")
        && i > 0
    {
        return (rest[i + 3..].to_string(), strip(&rest[..i], "a/"));
    }
    (rest.to_string(), rest.to_string())
}

/// Splits two paths, either of which may be C-quoted.
fn split_quoted(s: &str) -> Option<(String, String)> {
    let (first, rest) = read_path(s)?;
    let (second, _) = read_path(rest.strip_prefix(' ')?)?;
    Some((first, second))
}

fn read_path(s: &str) -> Option<(String, &str)> {
    if !s.starts_with('"') {
        return Some(match s.find(' ') {
            Some(i) => (s[..i].to_string(), &s[i..]),
            None => (s.to_string(), ""),
        });
    }
    let bytes = s.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return Some((unquote(&s[..=i]), &s[i + 1..])),
            _ => i += 1,
        }
    }
    None
}

/// Reads a path that git may have C-quoted (`"a\tb"`, `"\303\251"`).
#[allow(clippy::many_single_char_names, reason = "byte-level decoding, as in git")]
#[must_use]
pub fn unquote(p: &str) -> String {
    let Some(inner) = p
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .filter(|_| p.len() >= 2)
    else {
        return p.to_string();
    };
    let b = inner.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c != b'\\' || i + 1 >= b.len() {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        let e = b[i];
        match e {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'a' => out.push(0x07),
            b'b' => out.push(0x08),
            b'f' => out.push(0x0c),
            b'v' => out.push(0x0b),
            b'0'..=b'3' => {
                let octal = b
                    .get(i..i + 3)
                    .and_then(|d| std::str::from_utf8(d).ok())
                    .and_then(|d| u8::from_str_radix(d, 8).ok());
                if let Some(v) = octal {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(e);
                }
            }
            _ => out.push(e),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Reads `@@ -a,b +c,d @@ section`.
fn parse_hunk_header(line: &str) -> Hunk {
    let mut h = Hunk {
        header: line.to_string(),
        old_lines: 1,
        new_lines: 1,
        ..Hunk::default()
    };
    let Some(end) = line.get(2..).and_then(|r| r.find("@@")) else {
        return h;
    };
    for field in line[2..end + 2].split_whitespace() {
        let Some(body) = field.get(1..) else { continue };
        let (start, count) = match body.split_once(',') {
            Some((s, c)) => (s.parse().unwrap_or(0), c.parse().unwrap_or(0)),
            None => (body.parse().unwrap_or(0), 1),
        };
        match field.as_bytes()[0] {
            b'-' => (h.old_start, h.old_lines) = (start, count),
            b'+' => (h.new_start, h.new_lines) = (start, count),
            _ => {}
        }
    }
    h
}
