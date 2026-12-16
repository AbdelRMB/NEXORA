use super::*;
use nexora_core::{FakeClock, SystemClock};
use serde_json::json;

fn registry() -> Registry {
    Registry::new(
        definitions::all(),
        Box::new(MemoryStore::default()),
        None,
        Arc::new(SystemClock),
    )
    .unwrap()
}

/// Shares a memory store with the test, to read what was stored.
struct Shared(Arc<MemoryStore>);

impl SettingsStore for Shared {
    fn load(&self) -> Result<Vec<(String, String)>, AppError> {
        self.0.load()
    }
    fn save(&self, changes: &[(String, Option<String>)], now: i64) -> Result<(), AppError> {
        self.0.save(changes, now)
    }
}

#[test]
fn defaults_apply_when_nothing_is_stored() {
    let r = registry();
    assert_eq!(r.string(definitions::THEME), "system");
    assert_eq!(r.string(definitions::ACCENT), definitions::DEFAULT_ACCENT);
    assert_eq!(r.int(definitions::TERMINAL_MAX_SESSIONS), 50);
    assert!(r.bool(definitions::BACKUP_DAILY));
    assert_eq!(r.value("no.such"), None);
}

#[test]
fn values_are_validated() {
    let r = registry();
    let refused = [
        (definitions::THEME, json!("blue")),
        (definitions::ACCENT, json!("red")),
        (definitions::TERMINAL_FONT_SIZE, json!(40)),
        (definitions::TERMINAL_FONT_SIZE, json!(13.5)),
        (definitions::TERMINAL_FONT_FAMILY, json!("x; color: red")),
        (definitions::BACKUP_DAILY, json!("yes")),
        (definitions::EDITOR_DEFAULT, json!("x".repeat(65))),
        ("no.such", json!(1)),
    ];
    for (key, value) in refused {
        assert_eq!(
            r.set(&[(key, value.clone())]).unwrap_err().code(),
            ErrorCode::InvalidArgument,
            "{key} = {value}"
        );
    }
    r.set(&[
        (definitions::TERMINAL_FONT_SIZE, json!(15.0)),
        (definitions::ACCENT, json!("#AbCdEf")),
    ])
    .unwrap();
    assert_eq!(r.int(definitions::TERMINAL_FONT_SIZE), 15);
    assert_eq!(r.string(definitions::ACCENT), "#AbCdEf");
}

#[test]
fn a_change_is_atomic_and_defaults_are_not_stored() {
    let store = Arc::new(MemoryStore::default());
    let r = Registry::new(
        definitions::all(),
        Box::new(Shared(store.clone())),
        None,
        Arc::new(SystemClock),
    )
    .unwrap();
    // One invalid value: nothing changes.
    let err = r.set(&[
        (definitions::THEME, json!("dark")),
        (definitions::BACKUP_KEEP, json!(0)),
    ]);
    assert!(err.is_err());
    assert_eq!(r.string(definitions::THEME), "system");
    r.set(&[(definitions::THEME, json!("dark"))]).unwrap();
    assert_eq!(
        store.load().unwrap(),
        [(definitions::THEME.to_string(), "\"dark\"".to_string())]
    );
    r.set(&[(definitions::THEME, json!("system"))]).unwrap();
    assert_eq!(
        store.load().unwrap(),
        Vec::new(),
        "a default value is removed from the storage"
    );
}

#[test]
fn load_ignores_unknown_keys_and_invalid_values() {
    let store = MemoryStore::default();
    store
        .save(
            &[
                (definitions::THEME.into(), Some("\"light\"".into())),
                ("old.removed".into(), Some("true".into())),
                (definitions::TERMINAL_FONT_SIZE.into(), Some("99".into())),
                (definitions::ACCENT.into(), Some("not json".into())),
            ],
            0,
        )
        .unwrap();
    let r = Registry::new(definitions::all(), Box::new(store), None, Arc::new(SystemClock)).unwrap();
    r.load().unwrap();
    assert_eq!(r.string(definitions::THEME), "light");
    assert_eq!(
        r.int(definitions::TERMINAL_FONT_SIZE),
        13,
        "an out-of-bounds stored value falls back to the default"
    );
    assert_eq!(r.string(definitions::ACCENT), definitions::DEFAULT_ACCENT);
}

#[test]
fn changes_are_announced_and_reset_restores_defaults() {
    let bus = Bus::new(Arc::new(FakeClock::new(std::time::SystemTime::UNIX_EPOCH)));
    let events = bus.subscribe(nexora_core::events::names(&[SETTINGS_CHANGED]), 0);
    let r = Registry::new(
        definitions::all(),
        Box::new(MemoryStore::default()),
        Some(bus),
        Arc::new(SystemClock),
    )
    .unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let copy = seen.clone();
    r.on_change(move |keys| copy.lock().unwrap().push(keys.to_vec()));
    r.set(&[
        (definitions::THEME, json!("dark")),
        (definitions::REDUCE_MOTION, json!(true)),
    ])
    .unwrap();
    let event = events.try_recv().unwrap();
    assert_eq!(
        event.payload::<SettingsChanged>().unwrap().keys,
        [definitions::REDUCE_MOTION, definitions::THEME]
    );
    assert_eq!(
        seen.lock().unwrap()[0],
        [definitions::REDUCE_MOTION, definitions::THEME]
    );
    r.reset(&[]).unwrap();
    assert_eq!(r.string(definitions::THEME), "system");
    assert!(!r.bool(definitions::REDUCE_MOTION));
}

#[test]
fn definitions_are_checked() {
    let store = || Box::new(MemoryStore::default());
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let bad_key = Definition::new("NoModule", Kind::Bool, Default::Bool(true), "x");
    assert!(Registry::new(vec![bad_key], store(), None, clock.clone()).is_err());
    let bad_default = Definition::new("a.b", Kind::Int { min: 1, max: 2 }, Default::Int(5), "x");
    assert!(Registry::new(vec![bad_default], store(), None, clock.clone()).is_err());
    let twice = Definition::new("a.b", Kind::Bool, Default::Bool(true), "x");
    assert!(Registry::new(vec![twice, twice], store(), None, clock).is_err());
}

/// While the Go version exists, both registries must declare the same keys.
#[test]
fn keys_match_the_go_version() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../internal/settings");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut go_keys = std::collections::BTreeSet::new();
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().ends_with("_settings.go") {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap();
        for line in text.lines() {
            let line = line.trim().trim_start_matches("const ");
            if line.starts_with("Key")
                && line.contains("= \"")
                && let Some(key) = line.split('"').nth(1)
            {
                go_keys.insert(key.to_string());
            }
        }
    }
    let rust_keys: std::collections::BTreeSet<String> =
        definitions::all().iter().map(|d| d.key.to_string()).collect();
    assert_eq!(rust_keys, go_keys);
}

#[test]
fn values_persist_in_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nexora.db");
    let open = || {
        let db = Arc::new(nexora_db::Db::open(&file).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), std::time::SystemTime::now()).unwrap();
        let r = Registry::new(
            definitions::all(),
            Box::new(DbStore::new(db)),
            None,
            Arc::new(SystemClock),
        )
        .unwrap();
        r.load().unwrap();
        r
    };
    let r = open();
    r.set(&[
        (definitions::THEME, json!("dark")),
        (definitions::TERMINAL_FONT_SIZE, json!(15)),
    ])
    .unwrap();
    r.set(&[(definitions::TERMINAL_FONT_SIZE, json!(13))]).unwrap();
    drop(r);
    let r = open();
    assert_eq!(r.string(definitions::THEME), "dark");
    assert_eq!(
        r.int(definitions::TERMINAL_FONT_SIZE),
        13,
        "the default was removed from the table"
    );
}
