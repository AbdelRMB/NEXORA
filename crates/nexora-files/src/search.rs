//! A text searched in the files of a project: literal or a regular
//! expression, with filters on the paths. Binary and very large files are
//! skipped; the lines found are given file by file.

use std::ops::Range;

use nexora_core::{AppError, ErrorCode};
use regex::{Regex, RegexBuilder};

use crate::list::Root;

/// Most lines found in one search.
pub const MAX_HITS: usize = 5_000;
/// Larger files are not searched.
pub const MAX_SEARCHED: u64 = 4 * 1024 * 1024;
/// Most characters kept of a line found.
const MAX_LINE: usize = 400;

/// What to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// The text, or the expression.
    pub text: String,
    /// `text` is a regular expression.
    pub regex: bool,
    /// Upper and lower case differ.
    pub case: bool,
    /// Whole words only.
    pub word: bool,
    /// Paths searched (`*.rs, src/**`); empty: every file.
    pub include: String,
    /// Paths left out.
    pub exclude: String,
}

/// A line found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Its number, from 1.
    pub line: usize,
    /// The column of the first match, in characters from 1.
    pub column: usize,
    /// The line, cut when long.
    pub text: String,
    /// The matches in `text`, in bytes.
    pub ranges: Vec<Range<usize>>,
}

/// The lines found in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHits {
    /// Its path in the project.
    pub path: String,
    /// The lines.
    pub hits: Vec<Hit>,
}

/// How a search ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    /// Files with a line found.
    pub files: usize,
    /// Lines found.
    pub hits: usize,
    /// Stopped at [`MAX_HITS`].
    pub truncated: bool,
}

/// Paths matched by patterns separated with commas: `*` stays in a folder,
/// `**` crosses them; a pattern without `/` is matched against each part.
#[derive(Debug, Default)]
struct Globs(Vec<(Regex, bool)>);

impl Globs {
    fn new(patterns: &str) -> Result<Self, AppError> {
        let mut globs = Vec::new();
        for pattern in patterns.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let pattern = pattern.replace('\\', "/");
            let pattern = pattern.trim_start_matches("./").trim_end_matches('/');
            let mut expr = String::from("^");
            let mut chars = pattern.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '*' if chars.peek() == Some(&'*') => {
                        chars.next();
                        if chars.peek() == Some(&'/') {
                            chars.next();
                            expr.push_str("(?:.*/)?");
                        } else {
                            expr.push_str(".*");
                        }
                    }
                    '*' => expr.push_str("[^/]*"),
                    '?' => expr.push_str("[^/]"),
                    c => expr.push_str(&regex::escape(&c.to_string())),
                }
            }
            expr.push('$');
            let regex = RegexBuilder::new(&expr)
                .case_insensitive(true)
                .build()
                .map_err(|_| AppError::new(ErrorCode::InvalidArgument).param("field", "paths"))?;
            globs.push((regex, pattern.contains('/')));
        }
        Ok(Self(globs))
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The path, or one of its folders, matches.
    fn matches(&self, path: &str) -> bool {
        self.0.iter().any(|(regex, whole)| {
            if *whole {
                // The path or a folder of it.
                let mut end = path.len();
                loop {
                    if regex.is_match(&path[..end]) {
                        return true;
                    }
                    match path[..end].rfind('/') {
                        Some(i) => end = i,
                        None => return false,
                    }
                }
            }
            path.split('/').any(|part| regex.is_match(part))
        })
    }
}

/// The expression of `query`.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (`query`) for an empty text or a wrong expression.
pub fn matcher(query: &Query) -> Result<Regex, AppError> {
    let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", "query");
    if query.text.is_empty() {
        return Err(invalid());
    }
    let mut expr = if query.regex {
        query.text.clone()
    } else {
        regex::escape(&query.text)
    };
    if query.word {
        expr = format!(r"\b(?:{expr})\b");
    }
    RegexBuilder::new(&expr)
        .case_insensitive(!query.case)
        .size_limit(1 << 22)
        .build()
        .map_err(|_| invalid())
}

/// The lines of `text` that `regex` matches; at most `room`.
fn hits_in(text: &str, regex: &Regex, room: usize) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if hits.len() >= room {
            break;
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        let mut found = regex.find_iter(line).filter(|m| !m.is_empty()).peekable();
        let Some(first) = found.peek().map(regex::Match::start) else {
            continue;
        };
        // Long lines are cut around the first match.
        let mut start = 0;
        if line.len() > MAX_LINE && first > MAX_LINE / 4 {
            start = first - MAX_LINE / 4;
            while !line.is_char_boundary(start) {
                start -= 1;
            }
        }
        let mut end = (start + MAX_LINE).min(line.len());
        while !line.is_char_boundary(end) {
            end -= 1;
        }
        let ranges = found
            .filter(|m| m.start() >= start && m.end() <= end)
            .map(|m| m.start() - start..m.end() - start)
            .collect();
        hits.push(Hit {
            line: i + 1,
            column: line[..first].chars().count() + 1,
            text: line[start..end].to_string(),
            ranges,
        });
    }
    hits
}

/// What replaces one match: `with`, where an expression may name its
/// groups (`$1`, `${name}`); a literal text is taken as is.
#[must_use]
pub fn replacement(regex: &Regex, query: &Query, matched: &str, with: &str) -> String {
    if query.regex {
        regex.replace(matched, with).into_owned()
    } else {
        with.to_string()
    }
}

/// `text` with every match of `regex` replaced by `with`, line by line as
/// the search finds them; how many were replaced.
#[must_use]
pub fn replaced(text: &str, regex: &Regex, query: &Query, with: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    for line in text.split_inclusive('\n') {
        let body = line.strip_suffix('\n').unwrap_or(line);
        let body = body.strip_suffix('\r').unwrap_or(body);
        let end = &line[body.len()..];
        let mut last = 0;
        for m in regex.find_iter(body).filter(|m| !m.is_empty()) {
            out.push_str(&body[last..m.start()]);
            if query.regex {
                // The groups of this match, read where it was found.
                if let Some(caps) = regex.captures_at(body, m.start()) {
                    caps.expand(with, &mut out);
                }
            } else {
                out.push_str(with);
            }
            last = m.end();
            count += 1;
        }
        out.push_str(&body[last..]);
        out.push_str(end);
    }
    (out, count)
}

impl Root {
    /// Replaces in the file `rel` every match of `query` by `with`, its
    /// encoding kept; how many were replaced.
    ///
    /// # Errors
    ///
    /// Those of [`Root::open`] and [`Root::save`]; `INVALID_ARGUMENT`
    /// (`query`), `PATH_ACCESS_DENIED` for a file shown only.
    pub fn replace(&self, rel: &str, query: &Query, with: &str) -> Result<usize, AppError> {
        let regex = matcher(query)?;
        let opened = self.open(rel)?;
        if opened.read_only {
            return Err(AppError::new(ErrorCode::PathAccessDenied).param("path", rel));
        }
        let (text, count) = replaced(&opened.text, &regex, query, with);
        if count > 0 {
            self.save(rel, &text, opened.encoding, Some(opened.stamp))?;
        }
        Ok(count)
    }

    /// Looks for `query` in `files` (paths of the project), giving the
    /// lines found file by file to `found`. Stops when `cancelled`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`query` or `paths`); a file that cannot be read
    /// is skipped.
    pub fn search(
        &self,
        files: &[String],
        query: &Query,
        cancelled: &dyn Fn() -> bool,
        found: &mut dyn FnMut(FileHits),
    ) -> Result<Searched, AppError> {
        let regex = matcher(query)?;
        let (include, exclude) = (Globs::new(&query.include)?, Globs::new(&query.exclude)?);
        let mut searched = Searched::default();
        for path in files {
            if cancelled() {
                break;
            }
            if (!include.is_empty() && !include.matches(path)) || exclude.matches(path) {
                continue;
            }
            let Ok(full) = self.resolve(path) else {
                continue;
            };
            if std::fs::metadata(&full).map_or(true, |m| !m.is_file() || m.len() > MAX_SEARCHED) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&full) else { continue };
            if bytes[..bytes.len().min(8192)].contains(&0) {
                continue;
            }
            let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
            let text = String::from_utf8_lossy(bytes);
            let hits = hits_in(&text, &regex, MAX_HITS - searched.hits);
            if hits.is_empty() {
                continue;
            }
            searched.files += 1;
            searched.hits += hits.len();
            found(FileHits {
                path: path.clone(),
                hits,
            });
            if searched.hits >= MAX_HITS {
                searched.truncated = true;
                break;
            }
        }
        Ok(searched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str) -> Query {
        Query {
            text: text.into(),
            ..Query::default()
        }
    }

    #[test]
    fn lines_are_found_with_their_matches() {
        let text = "fn main() {\r\n    let Main = 1; // main\r\n}\r\n";
        let hits = hits_in(text, &matcher(&query("main")).unwrap(), 10);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[1].line, hits[1].column), (2, 9));
        assert_eq!(hits[1].text, "    let Main = 1; // main");
        assert_eq!(hits[1].ranges, [8..12, 21..25]);
        let exact = Query {
            case: true,
            word: true,
            ..query("main")
        };
        assert_eq!(hits_in(text, &matcher(&exact).unwrap(), 10).len(), 2);
        let words = hits_in("domain main", &matcher(&exact).unwrap(), 10);
        assert_eq!(words[0].ranges, vec![7..11]);
        let regex = Query {
            regex: true,
            ..query(r"let \w+")
        };
        assert_eq!(hits_in(text, &matcher(&regex).unwrap(), 10)[0].line, 2);
        assert_eq!(hits_in(text, &matcher(&query("main")).unwrap(), 1).len(), 1);
        // A literal text is not an expression.
        assert_eq!(hits_in("a+b", &matcher(&query("a+b")).unwrap(), 10).len(), 1);
        for wrong in ["", "("] {
            let q = Query {
                regex: true,
                ..query(wrong)
            };
            assert_eq!(matcher(&q).unwrap_err().code(), ErrorCode::InvalidArgument);
        }
    }

    #[test]
    fn matches_are_replaced_line_by_line() {
        let text = "let a = 1;\r\nlet bb = 2;\r\nend";
        let literal = query("let");
        let (out, count) = replaced(text, &matcher(&literal).unwrap(), &literal, "var$1");
        assert_eq!((out.as_str(), count), ("var$1 a = 1;\r\nvar$1 bb = 2;\r\nend", 2));
        let groups = Query {
            regex: true,
            ..query(r"let (\w+) = (\d);$")
        };
        let regex = matcher(&groups).unwrap();
        let (out, count) = replaced(text, &regex, &groups, "const ${1}: i32 = $2;");
        assert_eq!(out, "const a: i32 = 1;\r\nconst bb: i32 = 2;\r\nend");
        assert_eq!(count, 2);
        assert_eq!(replacement(&regex, &groups, "let x = 3;", "$1"), "x");
        assert_eq!(replaced("none", &regex, &groups, "x"), ("none".to_string(), 0));
    }

    #[test]
    fn a_long_line_is_cut_around_its_match() {
        let line = format!("{}needle{}", "é".repeat(500), "x".repeat(500));
        let hit = &hits_in(&line, &matcher(&query("needle")).unwrap(), 1)[0];
        assert_eq!(hit.column, 501);
        assert!(hit.text.len() <= MAX_LINE);
        assert_eq!(&hit.text[hit.ranges[0].clone()], "needle");
    }

    #[test]
    fn paths_are_filtered_by_patterns() {
        let globs = Globs::new("*.rs, docs/**, src/ui").unwrap();
        for (path, matched) in [
            ("main.rs", true),
            ("src/deep/lib.RS", true),
            ("docs/a/b.md", true),
            ("src/ui/button.ts", true),
            ("src/view/button.ts", false),
            ("README.md", false),
        ] {
            assert_eq!(globs.matches(path), matched, "{path}");
        }
        let folders = Globs::new("node_modules, target").unwrap();
        assert!(folders.matches("web/node_modules/a/index.js"));
        assert!(!folders.matches("src/targets.rs"));
        assert!(Globs::new(" , ").unwrap().is_empty());
    }
}
