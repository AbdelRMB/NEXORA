//! The `.editorconfig` files of a project: indentation, line endings and
//! clean-up on save. Only display and format settings are read.

use regex::Regex;

use crate::buffer::LineEnding;

/// What `.editorconfig` says of a file; `None`: not said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// Indented with tabs.
    pub tabs: Option<bool>,
    /// Columns of a level.
    pub size: Option<usize>,
    /// The line endings.
    pub ending: Option<LineEnding>,
    /// Removes the spaces at the end of lines on save.
    pub trim: Option<bool>,
    /// Ends the file with a line break on save.
    pub final_newline: Option<bool>,
}

impl Format {
    /// `other` where `self` says nothing.
    fn or(self, other: &Self) -> Self {
        Self {
            tabs: self.tabs.or(other.tabs),
            size: self.size.or(other.size),
            ending: self.ending.or(other.ending),
            trim: self.trim.or(other.trim),
            final_newline: self.final_newline.or(other.final_newline),
        }
    }
}

/// An `.editorconfig` file read.
#[derive(Clone, Debug)]
pub struct Config {
    /// No file further up is read.
    pub root: bool,
    sections: Vec<(Regex, Format)>,
}

/// The expression of a section name, matched against the path of a file
/// relative to the folder of the `.editorconfig` (with `/`).
fn glob(pattern: &str) -> Option<Regex> {
    let pattern = pattern.trim();
    // A name without `/` applies in every folder.
    let (anchored, pattern) = match pattern.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (pattern.contains('/'), pattern),
    };
    let mut out = String::from(if anchored { "^" } else { "^(?:.*/)?" });
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut braces = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' if chars.get(i + 1) == Some(&'*') => {
                out.push_str(".*");
                i += 1;
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            '[' => {
                let end = chars[i..].iter().position(|c| *c == ']')? + i;
                let inner: String = chars[i + 1..end].iter().collect();
                let inner = inner
                    .strip_prefix('!')
                    .map_or_else(|| inner.clone(), |r| format!("^{r}"));
                out.push('[');
                out.push_str(&inner.replace('\\', "\\\\"));
                out.push(']');
                i = end;
            }
            '{' => {
                let end = chars[i..].iter().position(|c| *c == '}')? + i;
                let inner: String = chars[i + 1..end].iter().collect();
                if let Some((a, b)) = inner.split_once("..")
                    && let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>())
                {
                    // A range of numbers: a few hundred at most.
                    let (lo, hi) = (a.min(b), a.max(b));
                    if hi - lo > 1000 {
                        return None;
                    }
                    let all: Vec<String> = (lo..=hi).map(|n| n.to_string()).collect();
                    out.push_str("(?:");
                    out.push_str(&all.join("|"));
                    out.push(')');
                    i = end;
                } else {
                    braces += 1;
                    out.push_str("(?:");
                }
            }
            ',' if braces > 0 => out.push('|'),
            '}' if braces > 0 => {
                braces -= 1;
                out.push(')');
            }
            '\\' if i + 1 < chars.len() => {
                i += 1;
                out.push_str(&regex::escape(&chars[i].to_string()));
            }
            _ => out.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    if braces > 0 {
        return None;
    }
    out.push('$');
    Regex::new(&out).ok()
}

impl Config {
    /// Reads the text of an `.editorconfig`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut root = false;
        let mut sections: Vec<(Regex, Format)> = Vec::new();
        let mut current: Option<(Regex, Format)> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                sections.extend(current.take());
                current = glob(name).map(|g| (g, Format::default()));
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim().to_lowercase(), value.trim().to_lowercase());
            let Some((_, format)) = current.as_mut() else {
                if key == "root" {
                    root = value == "true";
                }
                continue;
            };
            let flag = match value.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            match key.as_str() {
                "indent_style" => {
                    format.tabs = match value.as_str() {
                        "tab" => Some(true),
                        "space" => Some(false),
                        _ => None,
                    };
                }
                "indent_size" | "tab_width" => {
                    let size = value.parse::<usize>().ok().filter(|n| (1..=16).contains(n));
                    if key == "indent_size" || format.size.is_none() {
                        format.size = size.or(format.size);
                    }
                }
                "end_of_line" => {
                    format.ending = match value.as_str() {
                        "lf" => Some(LineEnding::Lf),
                        "crlf" => Some(LineEnding::CrLf),
                        _ => None,
                    };
                }
                "trim_trailing_whitespace" => format.trim = flag,
                "insert_final_newline" => format.final_newline = flag,
                _ => {}
            }
        }
        sections.extend(current);
        Self { root, sections }
    }

    /// What it says of `path`, relative to its folder; the later sections
    /// win.
    #[must_use]
    pub fn format_of(&self, path: &str) -> Format {
        self.sections
            .iter()
            .rev()
            .filter(|(glob, _)| glob.is_match(path))
            .fold(Format::default(), |acc, (_, f)| acc.or(f))
    }
}

/// The format of the file `path` (relative to the project, with `/`), from
/// the `.editorconfig` of its folders: `read(folder)` gives the one of a
/// folder (`""`: the project), if any. Nearest first; a `root` stops.
pub fn format_for(path: &str, read: impl Fn(&str) -> Option<String>) -> Format {
    let mut format = Format::default();
    let mut folder = path.rsplit_once('/').map_or("", |(f, _)| f);
    loop {
        if let Some(text) = read(folder) {
            let config = Config::parse(&text);
            let rel = if folder.is_empty() {
                path
            } else {
                &path[folder.len() + 1..]
            };
            format = format.or(&config.format_of(rel));
            if config.root {
                break;
            }
        }
        if folder.is_empty() {
            break;
        }
        folder = folder.rsplit_once('/').map_or("", |(f, _)| f);
    }
    format
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_match_like_editorconfig() {
        let cases = [
            ("*", "a.rs", true),
            ("*", "src/a.rs", true),
            ("*.rs", "src/deep/a.rs", true),
            ("*.{js,ts}", "x.ts", true),
            ("*.{js,ts}", "x.rs", false),
            ("src/*.rs", "src/a.rs", true),
            ("src/*.rs", "src/b/a.rs", false),
            ("src/**.rs", "src/b/a.rs", true),
            ("/Makefile", "Makefile", true),
            ("/Makefile", "a/Makefile", false),
            ("file[0-9].txt", "file3.txt", true),
            ("file[!0-9].txt", "file3.txt", false),
            ("v{1..3}.md", "v2.md", true),
            ("v{1..3}.md", "v4.md", false),
            ("a?c", "abc", true),
        ];
        for (pattern, path, matches) in cases {
            assert_eq!(glob(pattern).unwrap().is_match(path), matches, "{pattern} {path}");
        }
        assert!(glob("{a,b").is_none());
        assert!(glob("{1..99999}").is_none());
    }

    #[test]
    fn the_nearest_file_wins_up_to_the_root() {
        let files = |folder: &str| {
            match folder {
            "" => Some("root = true\n[*]\nindent_style = space\nindent_size = 2\nend_of_line = lf\n[*.md]\ntrim_trailing_whitespace = false".to_string()),
            "src" => Some("[*.rs]\nindent_size = 4\ninsert_final_newline = true\n".to_string()),
            _ => None,
        }
        };
        let f = format_for("src/main.rs", files);
        assert_eq!(
            f,
            Format {
                tabs: Some(false),
                size: Some(4),
                ending: Some(LineEnding::Lf),
                trim: None,
                final_newline: Some(true),
            }
        );
        assert_eq!(format_for("README.md", files).trim, Some(false));
        let stop = |folder: &str| (folder == "a").then(|| "root = true\n[*]\nindent_size = 8".to_string());
        assert_eq!(format_for("a/x.c", stop).size, Some(8));
        let rules = Config::parse("[*]\nindent_style = tab\ntab_width = 3\n");
        assert_eq!(rules.format_of("x").size, Some(3));
    }
}
