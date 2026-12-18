//! File paths printed in a terminal, made clickable: absolute Windows
//! paths, and relative paths with a folder and an extension, with their
//! line and column (`main.go:12:5`, `MSBuild`'s `File.cs(12,5)`). URLs are
//! links of their own. Whether the file exists is checked when clicked.

use std::sync::LazyLock;

use regex::Regex;

/// A file path found in a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathMatch {
    /// Byte offset of the clickable text in the line.
    pub start: usize,
    /// End of the clickable text (excluded).
    pub end: usize,
    /// The path, without its location.
    pub path: String,
    /// Line, 0 when not printed.
    pub line: u32,
    /// Column, 0 when not printed.
    pub column: u32,
}

/// A path at the start of the text: optional drive or `./` prefix, then
/// segments; spaces end it. Then an optional location.
static PATH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"^((?:[A-Za-z]:[\\/]|\.{1,2}[\\/])?(?:[\w.@+-]+[\\/])*[\w.@+-]+)(?::(\d+)(?::(\d+))?|\((\d+)(?:,\s*(\d+))?\))?",
    )
    .ok()
});
static URL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)\b[a-z][a-z0-9+.-]*://\S+").ok());

fn absolute(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

fn has_extension(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        (1..=12).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// A character after which a path cannot start.
fn joins(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '/' | '\\' | '.' | ':' | '-')
}

/// The web links of a line (`http` and `https` only), byte ranges without
/// the trailing punctuation of the sentence.
#[must_use]
pub fn find_urls(text: &str) -> Vec<(usize, usize, String)> {
    let Some(url_re) = URL.as_ref() else {
        return Vec::new();
    };
    url_re
        .find_iter(text)
        .filter_map(|m| {
            let url = m
                .as_str()
                .trim_end_matches(['.', ',', ';', ':', ')', ']', '"', '\'', '>']);
            let lower = url.to_ascii_lowercase();
            (lower.starts_with("http://") || lower.starts_with("https://"))
                .then(|| (m.start(), m.start() + url.len(), url.to_string()))
        })
        .collect()
}

/// The file paths of a line.
#[must_use]
pub fn find_paths(text: &str) -> Vec<PathMatch> {
    let (Some(path_re), Some(url_re)) = (PATH.as_ref(), URL.as_ref()) else {
        return Vec::new();
    };
    let urls: Vec<(usize, usize)> = url_re.find_iter(text).map(|m| (m.start(), m.end())).collect();
    let mut out = Vec::new();
    let mut previous: Option<char> = None;
    let mut skip_to = 0;
    for (start, c) in text.char_indices() {
        let after = previous.replace(c);
        if start < skip_to || after.is_some_and(joins) {
            continue;
        }
        let Some(caps) = path_re.captures(&text[start..]) else {
            continue;
        };
        let whole = caps.get(0).map_or(0, |m| m.end());
        skip_to = start + whole;
        let path = caps
            .get(1)
            .map_or("", |m| m.as_str())
            .trim_end_matches(['.', ',', ';']);
        let location = caps.get(2).or_else(|| caps.get(4));
        let end = if location.is_some() {
            start + whole
        } else {
            start + path.len()
        };
        if urls.iter().any(|&(a, b)| start < b && end > a) {
            continue;
        }
        let relative = path.contains(['\\', '/']) && has_extension(path);
        if !absolute(path) && !relative {
            continue;
        }
        let number = |i: usize| caps.get(i).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
        out.push(PathMatch {
            start,
            end,
            path: path.to_string(),
            line: location.and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
            column: if caps.get(3).is_some() {
                number(3)
            } else {
                number(5)
            },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{find_paths, find_urls};

    fn found(line: &str) -> Vec<(String, String, u32, u32)> {
        find_paths(line)
            .into_iter()
            .map(|m| (line[m.start..m.end].to_string(), m.path, m.line, m.column))
            .collect()
    }

    fn one(text: &str, path: &str, line: u32, column: u32) -> (String, String, u32, u32) {
        (text.into(), path.into(), line, column)
    }

    #[test]
    fn absolute_and_relative_paths_are_found_with_their_location() {
        assert_eq!(
            found(r"error at C:\code\app\main.go:12:5: undefined"),
            [one(r"C:\code\app\main.go:12:5", r"C:\code\app\main.go", 12, 5)]
        );
        assert_eq!(
            found("src/app/App.tsx:40 warning"),
            [one("src/app/App.tsx:40", "src/app/App.tsx", 40, 0)]
        );
        assert_eq!(found(r"Program.cs(7,13): error CS1002"), []);
        assert_eq!(
            found(r"src\Program.cs(7,13): error CS1002"),
            [one(r"src\Program.cs(7,13)", r"src\Program.cs", 7, 13)]
        );
        assert_eq!(
            found(r"run .\build.ps1 then D:\data"),
            [
                one(r".\build.ps1", r".\build.ps1", 0, 0),
                one(r"D:\data", r"D:\data", 0, 0)
            ]
        );
    }

    #[test]
    fn web_links_are_found_without_trailing_punctuation() {
        let line = "see https://example.com/a?b=1). or ftp://host/x and http://x.org";
        let urls: Vec<String> = find_urls(line).into_iter().map(|u| u.2).collect();
        assert_eq!(urls, ["https://example.com/a?b=1", "http://x.org"]);
    }

    #[test]
    fn urls_bare_words_and_trailing_punctuation_are_ignored() {
        assert_eq!(
            found("see https://github.com/owner/repo/blob/main/a.ts for details"),
            []
        );
        assert_eq!(found("version 1.2.3 and file.txt and a/b"), []);
        assert_eq!(
            found(r"Saved to C:\out\report.pdf."),
            [one(r"C:\out\report.pdf", r"C:\out\report.pdf", 0, 0)]
        );
        assert_eq!(found("é/ü.rs: ok"), [one("é/ü.rs", "é/ü.rs", 0, 0)]);
    }

    /// Terminal output: any text, and text shaped like links and paths.
    fn output() -> impl proptest::strategy::Strategy<Value = String> {
        use proptest::prelude::*;
        prop_oneof![
            any::<String>(),
            "(https?://|[A-Za-z]:\\\\|\\./|/)?[ -~é漢🙂]{0,80}(:[0-9]{1,4}){0,2}",
        ]
    }

    proptest::proptest! {
        #[test]
        fn fuzz_links_are_found_inside_any_line(line in output()) {
            for (start, end, url) in find_urls(&line) {
                proptest::prop_assert!(start < end && end <= line.len());
                proptest::prop_assert!(line.is_char_boundary(start) && line.is_char_boundary(end));
                let lower = url.to_ascii_lowercase();
                proptest::prop_assert!(lower.starts_with("http://") || lower.starts_with("https://"));
            }
            for p in find_paths(&line) {
                proptest::prop_assert!(p.start < p.end && p.end <= line.len());
                proptest::prop_assert!(line.is_char_boundary(p.start) && line.is_char_boundary(p.end));
                proptest::prop_assert!(!p.path.is_empty());
            }
        }
    }
}
