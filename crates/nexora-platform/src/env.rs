//! Environment variables, and the `.env` file of development builds.
//!
//! The process environment is never modified (racy with several threads):
//! [`Environment::get`] reads the process first, then the `.env` values,
//! so a variable already set always wins.

use std::collections::HashMap;
use std::path::Path;

use nexora_core::{AppError, ErrorCode};

/// Whether this is a development build: only they read `.env`.
pub const DEV_BUILD: bool = cfg!(debug_assertions);

/// Reads `KEY=VALUE` lines. Blank lines and lines starting with `#` are
/// ignored, `export ` is accepted, surrounding quotes are removed.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (parameter `line`) for a line that is not a pair.
pub fn parse_dotenv(text: &str) -> Result<HashMap<String, String>, AppError> {
    let mut values = HashMap::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("line", (number + 1).to_string()));
        };
        let key = key.trim().trim_start_matches("export ").trim();
        if key.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("line", (number + 1).to_string()));
        }
        let value = value.trim();
        let quoted = value.len() >= 2
            && (value.starts_with('"') || value.starts_with('\''))
            && value.ends_with(&value[..1]);
        values.insert(
            key.to_string(),
            if quoted {
                value[1..value.len() - 1].to_string()
            } else {
                value.to_string()
            },
        );
    }
    Ok(values)
}

/// The environment of the application.
#[derive(Clone, Debug, Default)]
pub struct Environment {
    dotenv: HashMap<String, String>,
}

impl Environment {
    /// The process environment, plus `dir/.env` in development builds. A
    /// missing file is not an error.
    ///
    /// # Errors
    ///
    /// Errors of [`parse_dotenv`], or `INTERNAL` if the file cannot be read.
    pub fn load(dir: &Path) -> Result<Self, AppError> {
        Self::load_for(dir, DEV_BUILD)
    }

    fn load_for(dir: &Path, dev: bool) -> Result<Self, AppError> {
        if !dev {
            return Ok(Self::default());
        }
        match std::fs::read_to_string(dir.join(".env")) {
            Ok(text) => Ok(Self {
                dotenv: parse_dotenv(&text)?,
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(AppError::internal(e)),
        }
    }

    /// The value of `key`: the process first, then `.env`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().or_else(|| self.dotenv.get(key).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_go_format() {
        let text = "\n# comment\nNEXORA_LOG_LEVEL=debug\nexport NEXORA_DATA_DIR = \"C:\\dev data\"\nEMPTY=\nQUOTED='a=b'\n";
        let values = parse_dotenv(text).unwrap();
        assert_eq!(values.len(), 4);
        assert_eq!(values["NEXORA_LOG_LEVEL"], "debug");
        assert_eq!(values["NEXORA_DATA_DIR"], r"C:\dev data");
        assert_eq!(values["EMPTY"], "");
        assert_eq!(values["QUOTED"], "a=b");
        assert_eq!(parse_dotenv("NOT_A_PAIR").unwrap_err().params()["line"], "1");
        assert!(parse_dotenv("=value").is_err());
    }

    #[test]
    fn process_variables_win_and_release_builds_ignore_the_file() {
        let dir = tempfile::tempdir().unwrap();
        // PATH is always set in the process: the file cannot override it.
        std::fs::write(
            dir.path().join(".env"),
            "PATH=from-file\nNEXORA_TEST_ONLY_IN_FILE=file\n",
        )
        .unwrap();
        let dev = Environment::load_for(dir.path(), true).unwrap();
        assert_ne!(dev.get("PATH").as_deref(), Some("from-file"));
        assert_eq!(dev.get("NEXORA_TEST_ONLY_IN_FILE").as_deref(), Some("file"));
        let release = Environment::load_for(dir.path(), false).unwrap();
        assert_eq!(release.get("NEXORA_TEST_ONLY_IN_FILE"), None);
        let missing = Environment::load_for(&dir.path().join("none"), true).unwrap();
        assert_eq!(missing.get("NEXORA_TEST_ONLY_IN_FILE"), None);
    }

    proptest::proptest! {
        /// Any text gives pairs or the number of the bad line; keys are never
        /// empty and never start with `export `.
        #[test]
        fn fuzz_any_dotenv_is_parsed_or_refused(text in nexora_core::fuzz::text_inputs(
            nexora_core::fuzz::crate_corpus(env!("CARGO_MANIFEST_DIR"), "dotenv"),
            2048,
        )) {
            match parse_dotenv(&text) {
                Ok(values) => {
                    for key in values.keys() {
                        proptest::prop_assert!(!key.is_empty() && !key.starts_with("export "), "{key:?}");
                    }
                }
                Err(e) => proptest::prop_assert_eq!(e.code(), ErrorCode::InvalidArgument),
            }
        }
    }
}
