//! Typed settings registry: keys, defaults, bounds and validation.
//!
//! Only values that differ from the default are stored; storing a value
//! equal to the default removes it. A value that no longer validates (after
//! a definition change) is ignored: the default applies.

pub mod definitions;
pub mod exchange;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use nexora_core::events::SETTINGS_CHANGED;
use nexora_core::{AppError, Bus, Clock, ErrorCode};
use regex::Regex;
use serde_json::Value as Json;

/// A setting value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `Kind::Bool`.
    Bool(bool),
    /// `Kind::Int`.
    Int(i64),
    /// `Kind::String` and `Kind::Enum`.
    String(String),
}

impl Value {
    /// The value, as it is stored.
    #[must_use]
    pub fn to_json(&self) -> Json {
        match self {
            Value::Bool(b) => Json::Bool(*b),
            Value::Int(n) => Json::from(*n),
            Value::String(s) => Json::String(s.clone()),
        }
    }
}

/// The default value of a definition (constant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Default {
    /// A boolean.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A string or a choice.
    String(&'static str),
}

impl Default {
    /// The value it stands for.
    #[must_use]
    pub fn value(self) -> Value {
        match self {
            Default::Bool(b) => Value::Bool(b),
            Default::Int(n) => Value::Int(n),
            Default::String(s) => Value::String(s.to_string()),
        }
    }
}

/// The type and constraints of a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `true` or `false`.
    Bool,
    /// An integer between `min` and `max` included (both 0: unbounded).
    Int {
        /// Smallest value.
        min: i64,
        /// Largest value.
        max: i64,
    },
    /// A string of at most `max_length` bytes, matching `pattern`.
    String {
        /// Largest length in bytes.
        max_length: usize,
        /// Regular expression the value must match.
        pattern: Option<&'static str>,
    },
    /// One of `options`.
    Enum {
        /// Allowed values.
        options: &'static [&'static str],
    },
}

/// A setting, declared by its module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    /// `<module>.<name>`, such as `appearance.theme`.
    pub key: &'static str,
    /// Type and constraints.
    pub kind: Kind,
    /// Value when nothing is stored.
    pub default: Default,
    /// Group of the settings screen.
    pub category: &'static str,
    /// Not shown in the generated settings screen.
    pub hidden: bool,
    /// The change applies after a restart.
    pub requires_restart: bool,
}

impl Definition {
    /// A visible definition that applies at once.
    #[must_use]
    pub const fn new(key: &'static str, kind: Kind, default: Default, category: &'static str) -> Self {
        Self {
            key,
            kind,
            default,
            category,
            hidden: false,
            requires_restart: false,
        }
    }

    /// Checks `value` against the definition and returns it in canonical form.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (parameter `field` = the key).
    pub fn normalize(&self, value: &Json) -> Result<Value, AppError> {
        let invalid = || AppError::new(ErrorCode::InvalidArgument).param("field", self.key);
        match (self.kind, value) {
            (Kind::Bool, Json::Bool(b)) => Ok(Value::Bool(*b)),
            (Kind::Int { min, max }, Json::Number(n)) => {
                let n = n
                    .as_i64()
                    .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(f64_to_i64))
                    .ok_or_else(invalid)?;
                if (min != 0 || max != 0) && !(min..=max).contains(&n) {
                    return Err(invalid());
                }
                Ok(Value::Int(n))
            }
            (Kind::String { max_length, pattern }, Json::String(s)) => {
                let limit = if max_length == 0 { 256 } else { max_length };
                let matches = pattern.is_none_or(|p| Regex::new(p).is_ok_and(|re| re.is_match(s)));
                if s.len() <= limit && matches {
                    Ok(Value::String(s.clone()))
                } else {
                    Err(invalid())
                }
            }
            (Kind::Enum { options }, Json::String(s)) if options.contains(&s.as_str()) => {
                Ok(Value::String(s.clone()))
            }
            _ => Err(invalid()),
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "a whole number already checked by the caller"
)]
fn f64_to_i64(f: f64) -> i64 {
    f as i64
}

/// Payload of the `settings.changed` event: the changed keys, sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsChanged {
    /// The changed keys, sorted.
    pub keys: Vec<String>,
}

/// Where the values are kept: the database (R03), or memory in tests.
pub trait SettingsStore: Send + Sync {
    /// Every stored key and its value as JSON text.
    ///
    /// # Errors
    ///
    /// Errors of the storage.
    fn load(&self) -> Result<Vec<(String, String)>, AppError>;
    /// Applies the changes atomically: `Some(json)` stores, `None` removes.
    ///
    /// # Errors
    ///
    /// Errors of the storage; nothing is changed then.
    fn save(&self, changes: &[(String, Option<String>)], now_millis: i64) -> Result<(), AppError>;
}

/// A store kept in memory, for tests.
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: Mutex<BTreeMap<String, String>>,
}

impl SettingsStore for MemoryStore {
    fn load(&self) -> Result<Vec<(String, String)>, AppError> {
        Ok(self
            .values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect())
    }

    fn save(&self, changes: &[(String, Option<String>)], _: i64) -> Result<(), AppError> {
        let mut values = self.values.lock().unwrap_or_else(PoisonError::into_inner);
        for (key, value) in changes {
            match value {
                Some(json) => values.insert(key.clone(), json.clone()),
                None => values.remove(key),
            };
        }
        Ok(())
    }
}

/// The `settings` table of the application database.
#[derive(Debug)]
pub struct DbStore {
    db: Arc<nexora_db::Db>,
}

impl DbStore {
    /// A store in `db`, which must be migrated.
    #[must_use]
    pub fn new(db: Arc<nexora_db::Db>) -> Self {
        Self { db }
    }
}

impl SettingsStore for DbStore {
    fn load(&self) -> Result<Vec<(String, String)>, AppError> {
        use nexora_db::DbResultExt;
        let rows = self
            .db
            .read(|c| nexora_db::queries::settings::list_settings(c).db())?;
        Ok(rows.into_iter().map(|row| (row.key, row.value_json)).collect())
    }

    fn save(&self, changes: &[(String, Option<String>)], now_millis: i64) -> Result<(), AppError> {
        use nexora_db::DbResultExt;
        use nexora_db::queries::settings::{UpsertSettingParams, delete_setting, upsert_setting};
        self.db.write(|tx| {
            for (key, value) in changes {
                match value {
                    Some(json) => {
                        let row = UpsertSettingParams {
                            key: key.clone(),
                            value_json: json.clone(),
                            updated_at: now_millis,
                        };
                        upsert_setting(tx, &row).db()?;
                    }
                    None => delete_setting(tx, key).db()?,
                }
            }
            Ok(())
        })
    }
}

type Listener = Box<dyn Fn(&[String]) + Send + Sync>;

/// The setting definitions and their current values.
pub struct Registry {
    store: Box<dyn SettingsStore>,
    bus: Option<Bus>,
    clock: Arc<dyn Clock>,
    defs: BTreeMap<&'static str, Definition>,
    values: RwLock<HashMap<&'static str, Value>>,
    listeners: Mutex<Vec<Arc<Listener>>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("settings", &self.defs.len())
            .finish_non_exhaustive()
    }
}

fn valid_key(key: &str) -> bool {
    let mut parts = key.split('.');
    let ok = |p: &str| {
        p.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && p.chars().all(|c| c.is_ascii_alphanumeric())
    };
    parts.next().is_some_and(ok) && {
        let rest: Vec<&str> = parts.collect();
        !rest.is_empty() && rest.into_iter().all(ok)
    }
}

impl Registry {
    /// A registry of `definitions`, persisted in `store`; changes are
    /// published on `bus`.
    ///
    /// # Errors
    ///
    /// `INTERNAL` for an invalid key, a duplicate key or an invalid default:
    /// programming errors.
    pub fn new(
        definitions: Vec<Definition>,
        store: Box<dyn SettingsStore>,
        bus: Option<Bus>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, AppError> {
        let mut defs = BTreeMap::new();
        for def in definitions {
            let error = |why: &str| AppError::internal(format!("setting {}: {why}", def.key));
            if !valid_key(def.key) {
                return Err(error("invalid key"));
            }
            if def.normalize(&def.default.value().to_json()).is_err() {
                return Err(error("invalid default"));
            }
            if defs.insert(def.key, def).is_some() {
                return Err(error("defined twice"));
            }
        }
        Ok(Self {
            store,
            bus,
            clock,
            defs,
            values: RwLock::new(HashMap::new()),
            listeners: Mutex::new(Vec::new()),
        })
    }

    /// Reads the stored values. Unknown keys and values that no longer
    /// validate are ignored.
    ///
    /// # Errors
    ///
    /// Errors of the storage.
    pub fn load(&self) -> Result<(), AppError> {
        let rows = self.store.load()?;
        let mut values = self.values.write().unwrap_or_else(PoisonError::into_inner);
        values.clear();
        for (key, raw) in rows {
            let Some((&key, def)) = self.defs.get_key_value(key.as_str()) else {
                continue;
            };
            if let Ok(value) = serde_json::from_str::<Json>(&raw)
                .map_err(AppError::internal)
                .and_then(|j| def.normalize(&j))
            {
                values.insert(key, value);
            }
        }
        Ok(())
    }

    /// The definition of `key`.
    #[must_use]
    pub fn definition(&self, key: &str) -> Option<&Definition> {
        self.defs.get(key)
    }

    /// Every definition, sorted by key.
    pub fn schema(&self) -> impl Iterator<Item = &Definition> {
        self.defs.values()
    }

    /// The current value of `key` (its default when nothing is stored);
    /// `None` for an unknown key.
    #[must_use]
    pub fn value(&self, key: &str) -> Option<Value> {
        let def = self.defs.get(key)?;
        let values = self.values.read().unwrap_or_else(PoisonError::into_inner);
        Some(values.get(key).cloned().unwrap_or_else(|| def.default.value()))
    }

    /// The boolean `key` (`false` if unknown or of another type).
    #[must_use]
    pub fn bool(&self, key: &str) -> bool {
        matches!(self.value(key), Some(Value::Bool(true)))
    }

    /// The integer `key` (0 if unknown or of another type).
    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        match self.value(key) {
            Some(Value::Int(n)) => n,
            _ => 0,
        }
    }

    /// The string or choice `key` (empty if unknown or of another type).
    #[must_use]
    pub fn string(&self, key: &str) -> String {
        match self.value(key) {
            Some(Value::String(s)) => s,
            _ => String::new(),
        }
    }

    /// Validates and stores several values atomically. Storing a value equal
    /// to the default removes it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (unknown key or invalid value: nothing is changed),
    /// and the errors of the storage.
    pub fn set(&self, changes: &[(&str, Json)]) -> Result<(), AppError> {
        let mut list: Vec<(&'static str, Value, bool)> = Vec::with_capacity(changes.len());
        for (key, raw) in changes {
            let Some((&known, def)) = self.defs.get_key_value(*key) else {
                return Err(AppError::new(ErrorCode::InvalidArgument).param("field", *key));
            };
            let value = def.normalize(raw)?;
            let is_default = value == def.default.value();
            list.push((known, value, is_default));
        }
        if list.is_empty() {
            return Ok(());
        }
        let stored: Vec<(String, Option<String>)> = list
            .iter()
            .map(|(key, value, is_default)| {
                (
                    (*key).to_string(),
                    (!is_default).then(|| value.to_json().to_string()),
                )
            })
            .collect();
        self.store
            .save(&stored, nexora_core::clock::unix_millis(self.clock.now()))?;
        {
            let mut values = self.values.write().unwrap_or_else(PoisonError::into_inner);
            for (key, value, is_default) in &list {
                if *is_default {
                    values.remove(key);
                } else {
                    values.insert(key, value.clone());
                }
            }
        }
        let mut keys: Vec<String> = list.iter().map(|(k, _, _)| (*k).to_string()).collect();
        keys.sort();
        keys.dedup();
        let listeners: Vec<Arc<Listener>> = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for listener in listeners {
            listener(&keys);
        }
        if let Some(bus) = &self.bus {
            bus.publish(SETTINGS_CHANGED, SettingsChanged { keys });
        }
        Ok(())
    }

    /// Restores the default value of `keys` (every setting when empty).
    ///
    /// # Errors
    ///
    /// As [`Registry::set`].
    pub fn reset(&self, keys: &[&str]) -> Result<(), AppError> {
        let keys: Vec<&str> = if keys.is_empty() {
            self.defs.keys().copied().collect()
        } else {
            keys.to_vec()
        };
        let mut changes = Vec::with_capacity(keys.len());
        for key in keys {
            let def = self
                .defs
                .get(key)
                .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument).param("field", key))?;
            changes.push((key, def.default.value().to_json()));
        }
        self.set(&changes)
    }

    /// Whether `key` differs from its default.
    #[must_use]
    pub fn is_modified(&self, key: &str) -> bool {
        self.defs
            .get(key)
            .is_some_and(|def| self.value(key).is_some_and(|v| v != def.default.value()))
    }

    /// Calls `listener` after every successful change, with the sorted keys.
    pub fn on_change(&self, listener: impl Fn(&[String]) + Send + Sync + 'static) {
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Arc::new(Box::new(listener)));
    }
}

#[cfg(test)]
mod tests;
