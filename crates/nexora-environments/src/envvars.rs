//! Environment variables of projects: reading a `.env` file, telling keys
//! that probably hold secrets, masking values, and `PATH` checks.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A variable read from a `.env` file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parsed {
    /// Its name.
    pub key: String,
    /// Its value, quotes removed.
    pub value: String,
    /// The name looks like a secret's.
    pub secret: bool,
}

/// Whether a name is a valid variable name.
#[must_use]
pub fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether a name probably holds a secret (`API_KEY`, `DB_PASSWORD`).
#[must_use]
pub fn looks_secret(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    [
        "KEY",
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "PWD",
        "CREDENTIAL",
        "PRIVATE",
    ]
    .iter()
    .any(|word| key == *word || key.ends_with(&format!("_{word}")) || key.contains(&format!("{word}_")))
}

/// The variables of a `.env` text: `KEY=value`, `export KEY=value`,
/// quotes, `#` comments. Lines that are not variables are skipped; a later
/// line replaces an earlier one.
#[must_use]
pub fn parse_dotenv(text: &str) -> Vec<Parsed> {
    let mut out: Vec<Parsed> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !valid_key(key) {
            continue;
        }
        let value = value.trim();
        let value = if let Some(inner) = value
            .strip_prefix('"')
            .and_then(|v| v.rfind('"').map(|end| &v[..end]))
        {
            inner.replace("\\n", "\n").replace("\\\"", "\"")
        } else if let Some(inner) = value
            .strip_prefix('\'')
            .and_then(|v| v.rfind('\'').map(|end| &v[..end]))
        {
            inner.to_string()
        } else {
            // An unquoted value ends at ` #`.
            value.split(" #").next().unwrap_or_default().trim().to_string()
        };
        out.retain(|p| p.key != key);
        out.push(Parsed {
            secret: looks_secret(key),
            key: key.to_string(),
            value,
        });
    }
    out
}

/// A value hidden for display.
#[must_use]
pub fn masked(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        "•".repeat(value.chars().count().clamp(4, 12))
    }
}

/// A variable of the system, for display only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemVar {
    /// Its name.
    pub key: String,
    /// Its value; hidden when it looks like a secret.
    pub shown: String,
    /// The value is hidden.
    pub hidden: bool,
}

/// The variables of the system by name, without `PATH`. A value whose name
/// or content looks like a secret never leaves this function, not even its
/// length.
#[must_use]
pub fn system_vars(vars: impl IntoIterator<Item = (String, String)>) -> Vec<SystemVar> {
    let mut out: Vec<SystemVar> = vars
        .into_iter()
        // `=C:` and the like are kept by Windows for itself.
        .filter(|(key, _)| !key.is_empty() && !key.starts_with('=') && !key.eq_ignore_ascii_case("PATH"))
        .map(|(key, value)| {
            let hidden =
                !value.is_empty() && (looks_secret(&key) || nexora_secrets::redact(&value) != value.as_str());
            SystemVar {
                shown: if hidden { "•".repeat(8) } else { value },
                key,
                hidden,
            }
        })
        .collect();
    out.sort_by_cached_key(|v| v.key.to_lowercase());
    out
}

/// A folder of `PATH` and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathEntry {
    /// The folder as written.
    pub path: PathBuf,
    /// It appears earlier too.
    pub duplicate: bool,
    /// It does not exist.
    pub missing: bool,
}

/// The folders of `path_var`, with duplicates (case ignored on Windows)
/// and missing folders marked.
#[must_use]
pub fn path_entries(path_var: &str) -> Vec<PathEntry> {
    let mut seen: Vec<String> = Vec::new();
    std::env::split_paths(path_var)
        .filter(|p| !p.as_os_str().is_empty())
        .map(|path| {
            let mut key = path.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
            if cfg!(windows) {
                key = key.to_lowercase();
            }
            let duplicate = seen.contains(&key);
            seen.push(key);
            PathEntry {
                missing: !path.is_dir(),
                duplicate,
                path,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dotenv_file_is_read() {
        let text = "# config\nexport PORT=3000\nNAME=\"my app\" \nGREETING='hi # there'\nDB_PASSWORD=s3cret # local\n\nnot a line\n1BAD=x\nPORT=4000\nAPI_KEY=\"a\\nb\"\n";
        let owned: Vec<(String, String, bool)> = parse_dotenv(text)
            .into_iter()
            .map(|p| (p.key, p.value, p.secret))
            .collect();
        let want = [
            ("NAME", "my app", false),
            ("GREETING", "hi # there", false),
            ("DB_PASSWORD", "s3cret", true),
            ("PORT", "4000", false),
            ("API_KEY", "a\nb", true),
        ];
        assert_eq!(owned.len(), want.len());
        for ((k, v, s), (wk, wv, ws)) in owned.iter().zip(want) {
            assert_eq!((k.as_str(), v.as_str(), *s), (wk, wv, ws));
        }
    }

    #[test]
    fn secret_names_are_told() {
        for key in [
            "API_KEY",
            "GITHUB_TOKEN",
            "password",
            "AWS_SECRET_ACCESS_KEY",
            "PRIVATE_KEY_PATH",
        ] {
            assert!(looks_secret(key), "{key}");
        }
        for key in ["PORT", "KEYBOARD", "NODE_ENV", "MONKEY"] {
            assert!(!looks_secret(key), "{key}");
        }
        assert_eq!(masked("abc"), "••••");
        assert_eq!(masked(""), "");
    }

    #[test]
    fn the_secrets_of_the_system_are_hidden() {
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        let vars = system_vars([
            pair("TEMP", "C:\\Temp"),
            pair("Path", "C:\\Windows"),
            pair("=C:", "C:\\"),
            pair("API_KEY", "abc"),
            pair("EMPTY_TOKEN", ""),
            pair("proxy", "http://user:pass@host:80"),
        ]);
        let shown: Vec<_> = vars.iter().map(|v| (v.key.as_str(), v.hidden)).collect();
        assert_eq!(
            shown,
            [
                ("API_KEY", true),
                ("EMPTY_TOKEN", false),
                ("proxy", true),
                ("TEMP", false)
            ]
        );
        assert_eq!(vars[0].shown, vars[2].shown);
    }

    #[test]
    fn path_problems_are_marked() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().to_path_buf();
        let gone = a.join("gone");
        let path = std::env::join_paths([&a, &gone, &a]).unwrap();
        let entries = path_entries(&path.to_string_lossy());
        let flags: Vec<(bool, bool)> = entries.iter().map(|e| (e.duplicate, e.missing)).collect();
        assert_eq!(flags, [(false, false), (false, true), (true, false)]);
    }
}
