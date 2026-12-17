//! Shell patterns, as Go's `filepath.Match` and `filepath.Glob` read them:
//! `*` (any characters but `/`), `?` (one character but `/`) and classes
//! (`[a-z]`, `[^0-9]`).

use std::path::{Path, PathBuf};

/// Whether `name` matches `pattern` as a whole. A malformed class matches
/// nothing.
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    match_from(&p, &n)
}

fn match_from(p: &[char], n: &[char]) -> bool {
    let Some((&first, rest)) = p.split_first() else {
        return n.is_empty();
    };
    match first {
        '*' => {
            // The star takes 0..k characters, never a separator.
            for k in 0..=n.len() {
                if match_from(rest, &n[k..]) {
                    return true;
                }
                if n.get(k) == Some(&'/') {
                    break;
                }
            }
            false
        }
        '?' => matches!(n.split_first(), Some((c, tail)) if *c != '/' && match_from(rest, tail)),
        '[' => {
            let Some((&c, tail)) = n.split_first() else {
                return false;
            };
            match class(rest, c) {
                Some((true, after)) if c != '/' => match_from(after, tail),
                _ => false,
            }
        }
        literal => matches!(n.split_first(), Some((c, tail)) if *c == literal && match_from(rest, tail)),
    }
}

/// Reads the class after `[`: whether `c` is in it, and the pattern after
/// `]`. `None` when the class is not closed.
fn class(p: &[char], c: char) -> Option<(bool, &[char])> {
    let (negated, mut i) = match p.first() {
        Some('^' | '!') => (true, 1),
        _ => (false, 0),
    };
    let mut found = false;
    let mut first = true;
    loop {
        let &lo = p.get(i)?;
        if lo == ']' && !first {
            return Some((found != negated, &p[i + 1..]));
        }
        first = false;
        if p.get(i + 1) == Some(&'-') && p.get(i + 2).is_some_and(|hi| *hi != ']') {
            let hi = p[i + 2];
            found |= lo <= c && c <= hi;
            i += 3;
        } else {
            found |= lo == c;
            i += 1;
        }
    }
}

/// Whether `s` holds a pattern character.
#[must_use]
pub fn has_meta(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

/// The existing paths under `dir` matching `pattern` (components separated
/// by `/`), sorted. Only directories are walked; the last component may
/// match files too.
#[must_use]
pub fn glob(dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut current = vec![dir.to_path_buf()];
    let parts: Vec<&str> = pattern.split('/').filter(|p| !p.is_empty()).collect();
    for part in parts {
        let mut next = Vec::new();
        for base in &current {
            if has_meta(part) {
                let Ok(entries) = std::fs::read_dir(base) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if matches(part, &name) {
                        next.push(base.join(name));
                    }
                }
            } else {
                let path = base.join(part);
                if std::fs::symlink_metadata(&path).is_ok() {
                    next.push(path);
                }
            }
        }
        current = next;
    }
    current.sort();
    current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_and_marks_stop_at_separators() {
        assert!(matches("*.log", "debug.log"));
        assert!(!matches("*.log", "logs/debug.log"));
        assert!(matches("packages/*", "packages/a"));
        assert!(!matches("packages/*", "packages/a/b"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "a/c"));
        assert!(matches("*", ""));
    }

    #[test]
    fn classes_accept_ranges_and_negation() {
        assert!(matches("v[0-9]", "v7"));
        assert!(!matches("v[0-9]", "vx"));
        assert!(matches("v[^0-9]", "vx"));
        assert!(matches("[]]", "]"));
        assert!(!matches("[a-", "a"));
    }

    #[test]
    fn glob_walks_the_folders() {
        let dir = tempfile::tempdir().unwrap();
        for d in ["packages/a", "packages/b", "apps/web"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        let found = glob(dir.path(), "packages/*");
        assert_eq!(
            found,
            [dir.path().join("packages/a"), dir.path().join("packages/b")]
        );
        assert_eq!(glob(dir.path(), "nothing/*"), Vec::<PathBuf>::new());
    }
}
