//! The settings written to a file, and read from one. Paths and command
//! lines stay on the computer: they name its folders and its user, and one
//! taken from a file would choose a program to run.

use std::collections::BTreeMap;

use nexora_core::{AppError, ErrorCode};
use serde_json::{Value as Json, json};

use crate::{Registry, Value, definitions};

/// Largest file read.
pub const MAX_FILE: u64 = 1 << 20;
const FORMAT: &str = "nexora-settings";
const VERSION: u64 = 1;

/// The settings that never leave the computer nor come from a file: paths,
/// command lines, and what the user agreed to send.
const LOCAL: &[&str] = &[
    definitions::CHECK_DEPENDENCIES,
    definitions::EDITOR_CUSTOM,
    definitions::EDITOR_LANGUAGE_SERVERS,
    definitions::EDITOR_TRUSTED,
    definitions::GIT_PATH,
    definitions::GITHUB_FOLDER,
    definitions::TERMINAL_CUSTOM_SHELL_PATH,
    definitions::TERMINAL_CUSTOM_SHELL_ARGS,
];

/// A setting a file would change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Its key.
    pub key: &'static str,
    /// Its value now.
    pub from: Value,
    /// That of the file.
    pub to: Value,
}

/// What a file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Import {
    /// The settings it would change, by key.
    pub changes: Vec<Change>,
    /// How many are left out: unknown, invalid, or kept for this computer.
    pub left_out: usize,
}

/// Whether a setting can leave the computer, or come from another one.
#[must_use]
pub fn is_shared(key: &str) -> bool {
    !LOCAL.contains(&key)
}

/// The settings changed by the user, but those of this computer only.
#[must_use]
pub fn changed(settings: &Registry) -> BTreeMap<&'static str, Json> {
    settings
        .schema()
        .filter(|d| settings.is_modified(d.key) && is_shared(d.key))
        .filter_map(|d| Some((d.key, settings.value(d.key)?.to_json())))
        .collect()
}

/// The settings changed by the user, as a file.
#[must_use]
pub fn export(settings: &Registry) -> String {
    let changed = changed(settings);
    let document = json!({ "format": FORMAT, "version": VERSION, "settings": changed });
    format!("{document:#}\n")
}

/// What the file `text` would change. Nothing is written.
///
/// # Errors
///
/// `INVALID_ARGUMENT` when it is not a file of [`export`], or one of a newer
/// version.
pub fn read(settings: &Registry, text: &str) -> Result<Import, AppError> {
    let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
    let document: Json = serde_json::from_str(text).map_err(|_| invalid("file"))?;
    if document["format"] != FORMAT {
        return Err(invalid("format"));
    }
    if document["version"] != VERSION {
        return Err(invalid("version"));
    }
    let values = document["settings"]
        .as_object()
        .ok_or_else(|| invalid("settings"))?;
    let mut import = Import::default();
    for (key, raw) in values {
        let known = settings
            .definition(key)
            .filter(|d| !LOCAL.contains(&d.key))
            .and_then(|d| Some((d.key, settings.value(d.key)?, d.normalize(raw).ok()?)));
        match known {
            Some((key, from, to)) if from != to => import.changes.push(Change { key, from, to }),
            Some(_) => {}
            None => import.left_out += 1,
        }
    }
    import.changes.sort_by_key(|c| c.key);
    Ok(import)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn registry() -> (tempfile::TempDir, Registry) {
        let dir = tempfile::tempdir().unwrap();
        let db = nexora_db::Db::open(&dir.path().join("s.db")).unwrap();
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), std::time::SystemTime::now()).unwrap();
        let settings = Registry::new(
            definitions::all(),
            Box::new(crate::DbStore::new(Arc::new(db))),
            None,
            Arc::new(nexora_core::SystemClock),
        )
        .unwrap();
        (dir, settings)
    }

    #[test]
    fn a_file_brings_back_the_changes_without_paths() {
        let (_a, from) = registry();
        from.set(&[
            (definitions::THEME, json!("light")),
            (definitions::FONT_SIZE, json!(15)),
            (definitions::GIT_PATH, json!("C:/tools/git.exe")),
        ])
        .unwrap();
        let text = export(&from);
        assert!(!text.contains("tools"), "{text}");
        let (_b, to) = registry();
        to.set(&[(definitions::FONT_SIZE, json!(15))]).unwrap();
        let import = read(&to, &text).unwrap();
        assert_eq!(
            import,
            Import {
                changes: vec![Change {
                    key: definitions::THEME,
                    from: Value::String("system".into()),
                    to: Value::String("light".into()),
                }],
                left_out: 0,
            }
        );
    }

    #[test]
    fn what_does_not_fit_is_left_out_and_other_files_are_refused() {
        let (_a, settings) = registry();
        let text = json!({ "format": FORMAT, "version": 1, "settings": {
            "appearance.theme": "pink",
            "appearance.fontSize": 900,
            "future.setting": true,
            "terminal.customShellPath": "C:/evil.exe",
            "git.path": "C:/evil.exe",
            "appearance.reduceMotion": true,
        }})
        .to_string();
        let import = read(&settings, &text).unwrap();
        assert_eq!(import.changes.len(), 1);
        assert_eq!(import.changes[0].key, definitions::REDUCE_MOTION);
        assert_eq!(import.left_out, 5);
        for (text, field) in [
            ("nothing", "file"),
            ("{}", "format"),
            (r#"{"format":"nexora-settings","version":2}"#, "version"),
            (r#"{"format":"nexora-settings","version":1}"#, "settings"),
        ] {
            let e = read(&settings, text).unwrap_err();
            assert_eq!(e.code(), ErrorCode::InvalidArgument);
            assert_eq!(e.params().get("field").unwrap(), field);
        }
    }
}
