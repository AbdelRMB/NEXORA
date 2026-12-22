//! What is kept in the database: the tools found (a cache, renewed once a
//! day or when `PATH` changes) and the variables of projects by profile.
//! Secret values live in the system vault; the database keeps only their
//! reference.

use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::environments::{self as q, ProfileRow, ToolRow, VarRow};
use nexora_db::{Db, DbResultExt};
use nexora_secrets::{Secret, Store as Vault};
use serde::{Deserialize, Serialize};

use crate::detect::Detected;
use crate::envvars::{Parsed, valid_key};

/// How long the tools found stay fresh.
pub const FRESH_FOR_MS: i64 = 24 * 60 * 60 * 1000;
/// The profile made for a project that has none.
pub const DEFAULT_PROFILE: &str = "dev";
/// Characters of a value at most.
pub const MAX_VALUE: usize = 32 * 1024;

/// A short fingerprint of `PATH`, to tell when it changed.
#[must_use]
pub fn path_hash(path_var: &str) -> String {
    // FNV-1a: stable between runs, enough to notice a change.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path_var.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// A profile of variables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Its id.
    pub id: String,
    /// Its name (`dev`).
    pub name: String,
    /// The profile used by default.
    pub is_default: bool,
}

/// A variable of a profile. The value of a secret is never here: see
/// [`Environments::reveal`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Var {
    /// Its name.
    pub key: String,
    /// Its value; empty for a secret.
    pub value: String,
    /// Kept in the vault.
    pub secret: bool,
}

/// The environments in the database.
#[derive(Clone)]
pub struct Environments {
    db: Arc<Db>,
    vault: Arc<Vault>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Environments {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Environments").finish_non_exhaustive()
    }
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

fn secret_ref(profile_id: &str, key: &str) -> String {
    format!("env:{profile_id}:{key}")
}

impl Environments {
    /// The environments of `db`, secrets in `vault`.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>, clock: Arc<dyn Clock>) -> Self {
        Self { db, vault, clock }
    }

    fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// The tools found last time, if they are still fresh for `path_var`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn cached_tools(&self, path_var: &str) -> Result<Option<Vec<Detected>>, AppError> {
        let rows = self.db.read(|c| q::list_tools(c).db())?;
        let hash = path_hash(path_var);
        let now = self.now();
        if rows.is_empty()
            || rows
                .iter()
                .any(|r| r.path_hash != hash || now - r.checked_at > FRESH_FOR_MS)
        {
            return Ok(None);
        }
        let mut tools: Vec<Detected> = rows
            .iter()
            .filter_map(|r| serde_json::from_str(&r.data_json).ok())
            .collect();
        // A tool added to the catalog since: not fresh.
        if crate::catalog::TOOLS
            .iter()
            .any(|t| !tools.iter().any(|d| d.id == t.id))
        {
            return Ok(None);
        }
        let order = |id: &str| {
            crate::catalog::TOOLS
                .iter()
                .position(|t| t.id == id)
                .unwrap_or(usize::MAX)
        };
        tools.retain(|d| order(&d.id) != usize::MAX);
        tools.sort_by_key(|d| order(&d.id));
        Ok(Some(tools))
    }

    /// Keeps what was found, for `path_var`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn keep_tools(&self, tools: &[Detected], path_var: &str) -> Result<(), AppError> {
        let hash = path_hash(path_var);
        self.db.write(|tx| {
            q::clear_tools(tx).db()?;
            for tool in tools {
                let data_json = serde_json::to_string(tool)
                    .map_err(|e| AppError::new(ErrorCode::Internal).with_cause(e))?;
                q::put_tool(
                    tx,
                    &ToolRow {
                        tool_id: tool.id.clone(),
                        data_json,
                        path_hash: hash.clone(),
                        checked_at: tool.checked_at,
                    },
                )
                .db()?;
            }
            Ok(())
        })
    }

    /// The profiles of a project, the default first; a `dev` profile is
    /// made for a project that has none.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn profiles(&self, project_id: &str) -> Result<Vec<Profile>, AppError> {
        let rows = self.db.read(|c| q::list_profiles(c, project_id).db())?;
        if rows.is_empty() {
            self.add_profile(project_id, DEFAULT_PROFILE)?;
            return self.profiles(project_id);
        }
        Ok(rows
            .into_iter()
            .map(|r| Profile {
                id: r.id,
                name: r.name,
                is_default: r.is_default,
            })
            .collect())
    }

    /// Adds a profile; the first of a project is its default.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (empty or used name), database errors.
    pub fn add_profile(&self, project_id: &str, name: &str) -> Result<String, AppError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(invalid("name"));
        }
        let id = Id::new().to_string();
        let now = self.now();
        self.db.write(|tx| {
            let existing = q::list_profiles(tx, project_id).db()?;
            if existing.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
                return Err(invalid("name"));
            }
            q::insert_profile(
                tx,
                &ProfileRow {
                    id: id.clone(),
                    project_id: project_id.to_string(),
                    name: name.to_string(),
                    is_default: existing.is_empty(),
                    created_at: now,
                },
            )
            .db()?;
            Ok(())
        })?;
        Ok(id)
    }

    /// Makes `profile_id` the default of its project.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn set_default(&self, project_id: &str, profile_id: &str) -> Result<(), AppError> {
        self.db
            .write(|tx| q::set_default_profile(tx, project_id, profile_id).db().map(drop))
    }

    /// Removes a profile, its variables and their secrets. The default
    /// profile cannot be removed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for the default profile, database and vault errors.
    pub fn delete_profile(&self, project_id: &str, profile_id: &str) -> Result<(), AppError> {
        let profiles = self.profiles(project_id)?;
        let Some(profile) = profiles.iter().find(|p| p.id == profile_id) else {
            return Ok(());
        };
        if profile.is_default {
            return Err(invalid("profile"));
        }
        for var in self.vars(profile_id)? {
            if var.secret {
                self.forget_secret(profile_id, &var.key)?;
            }
        }
        self.db
            .write(|tx| q::delete_profile(tx, profile_id).db().map(drop))
    }

    /// The variables of a profile, by name; secrets without their value.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn vars(&self, profile_id: &str) -> Result<Vec<Var>, AppError> {
        let rows = self.db.read(|c| q::list_vars(c, profile_id).db())?;
        Ok(rows
            .into_iter()
            .map(|r| Var {
                key: r.key,
                secret: r.secret_ref.is_some(),
                value: if r.secret_ref.is_some() {
                    String::new()
                } else {
                    r.value
                },
            })
            .collect())
    }

    /// Writes a variable. A secret goes to the vault; a variable that stops
    /// being secret has its secret removed.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (name or value), database and vault errors.
    pub fn set_var(&self, profile_id: &str, key: &str, value: &str, secret: bool) -> Result<(), AppError> {
        let key = key.trim();
        if !valid_key(key) || key.len() > 200 {
            return Err(invalid("key"));
        }
        if value.chars().count() > MAX_VALUE {
            return Err(invalid("value"));
        }
        let was = self.db.read(|c| q::var_secret_ref(c, profile_id, key).db())?;
        let reference = secret.then(|| secret_ref(profile_id, key));
        if let Some(reference) = &reference {
            self.vault.set(reference, &Secret::new(value))?;
        } else if matches!(was, Some(Some(_))) {
            self.forget_secret(profile_id, key)?;
        }
        let row = VarRow {
            profile_id: profile_id.to_string(),
            key: key.to_string(),
            value: if secret { String::new() } else { value.to_string() },
            secret_ref: reference,
            updated_at: self.now(),
        };
        self.db.write(|tx| q::put_var(tx, &row).db().map(drop))
    }

    /// Removes a variable and its secret.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn delete_var(&self, profile_id: &str, key: &str) -> Result<(), AppError> {
        let was = self.db.read(|c| q::var_secret_ref(c, profile_id, key).db())?;
        if matches!(was, Some(Some(_))) {
            self.forget_secret(profile_id, key)?;
        }
        self.db
            .write(|tx| q::delete_var(tx, profile_id, key).db().map(drop))
    }

    fn forget_secret(&self, profile_id: &str, key: &str) -> Result<(), AppError> {
        match self.vault.delete(&secret_ref(profile_id, key)) {
            Err(e) if e.code() != ErrorCode::SecretNotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The value of a variable, a secret's read from the vault.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database and vault errors.
    pub fn reveal(&self, profile_id: &str, key: &str) -> Result<Secret, AppError> {
        let rows = self.db.read(|c| q::list_vars(c, profile_id).db())?;
        let row = rows
            .into_iter()
            .find(|r| r.key == key)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound).param("field", "key"))?;
        match row.secret_ref {
            Some(reference) => self.vault.get(&reference),
            None => Ok(Secret::new(row.value)),
        }
    }

    /// Every variable of a profile with its value, for a terminal or a
    /// command. Never logged.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn resolved(&self, profile_id: &str) -> Result<Vec<(String, Secret)>, AppError> {
        let rows = self.db.read(|c| q::list_vars(c, profile_id).db())?;
        rows.into_iter()
            .map(|r| {
                let value = match r.secret_ref {
                    Some(reference) => self.vault.get(&reference)?,
                    None => Secret::new(r.value),
                };
                Ok((r.key, value))
            })
            .collect()
    }

    /// The variables of the default profile of a project, with values.
    ///
    /// # Errors
    ///
    /// Database and vault errors.
    pub fn resolved_default(&self, project_id: &str) -> Result<Vec<(String, Secret)>, AppError> {
        let rows = self.db.read(|c| q::list_profiles(c, project_id).db())?;
        match rows.into_iter().find(|p| p.is_default) {
            Some(profile) => self.resolved(&profile.id),
            None => Ok(Vec::new()),
        }
    }

    /// Adds the variables read from a `.env` file; the existing ones of the
    /// same name are replaced. Returns how many.
    ///
    /// # Errors
    ///
    /// The errors of [`Environments::set_var`].
    pub fn import(&self, profile_id: &str, parsed: &[(Parsed, bool)]) -> Result<usize, AppError> {
        for (var, secret) in parsed {
            self.set_var(profile_id, &var.key, &var.value, *secret)?;
        }
        Ok(parsed.len())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use nexora_core::clock::FakeClock;

    use super::*;
    use crate::detect::State;

    struct Fixture {
        envs: Environments,
        clock: Arc<FakeClock>,
        vault: Arc<Vault>,
        _dir: tempfile::TempDir,
    }

    fn open() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
        nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
        db.write(|tx| {
            tx.execute(
                "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at) VALUES ('p', 'p', 'C:/p', 'c:/p', 'manual', 1, 1)",
                [],
            )
            .db()
            .map(drop)
        })
        .unwrap();
        let clock = Arc::new(FakeClock::new(
            SystemTime::UNIX_EPOCH + Duration::from_hours(500_000),
        ));
        let vault = Arc::new(Vault::memory());
        Fixture {
            envs: Environments::new(db, vault.clone(), clock.clone()),
            clock,
            vault,
            _dir: dir,
        }
    }

    fn tool(id: &str, now: i64) -> Detected {
        Detected {
            id: id.to_string(),
            state: State::Installed,
            version: Some("1.0.0".into()),
            installs: Vec::new(),
            error: None,
            checked_at: now,
        }
    }

    #[test]
    fn tools_stay_cached_a_day_for_the_same_path() {
        let f = open();
        assert_eq!(f.envs.cached_tools("A").unwrap(), None);
        let now = unix_millis(f.clock.now());
        let all: Vec<Detected> = crate::catalog::TOOLS.iter().map(|t| tool(t.id, now)).collect();
        f.envs.keep_tools(&all, "A").unwrap();
        assert_eq!(f.envs.cached_tools("A").unwrap().unwrap().len(), all.len());
        assert_eq!(f.envs.cached_tools("B").unwrap(), None, "PATH changed");
        f.clock.advance(Duration::from_hours(25));
        assert_eq!(f.envs.cached_tools("A").unwrap(), None, "a day later");
    }

    #[test]
    fn secrets_go_to_the_vault_and_values_to_the_database() {
        let f = open();
        let profiles = f.envs.profiles("p").unwrap();
        assert_eq!(profiles.len(), 1);
        assert!(profiles[0].is_default && profiles[0].name == DEFAULT_PROFILE);
        let dev = profiles[0].id.clone();
        f.envs.set_var(&dev, "PORT", "3000", false).unwrap();
        f.envs.set_var(&dev, "API_KEY", "abc", true).unwrap();
        let vars = f.envs.vars(&dev).unwrap();
        assert_eq!(
            vars.iter()
                .map(|v| (v.key.as_str(), v.value.as_str(), v.secret))
                .collect::<Vec<_>>(),
            [("API_KEY", "", true), ("PORT", "3000", false)]
        );
        assert_eq!(f.envs.reveal(&dev, "API_KEY").unwrap().reveal(), "abc");
        assert_eq!(f.vault.get(&secret_ref(&dev, "API_KEY")).unwrap().reveal(), "abc");
        let resolved = f.envs.resolved_default("p").unwrap();
        assert_eq!(resolved.len(), 2);
        // No longer secret: the vault forgets it.
        f.envs.set_var(&dev, "API_KEY", "plain", false).unwrap();
        assert_eq!(
            f.vault.get(&secret_ref(&dev, "API_KEY")).unwrap_err().code(),
            ErrorCode::SecretNotFound
        );
        assert_eq!(
            f.envs.set_var(&dev, "1BAD", "x", false).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        // Profiles.
        let test = f.envs.add_profile("p", "test").unwrap();
        assert!(f.envs.add_profile("p", "TEST").is_err());
        f.envs.set_var(&test, "TOKEN", "t", true).unwrap();
        assert!(f.envs.delete_profile("p", &dev).is_err(), "the default stays");
        f.envs.delete_profile("p", &test).unwrap();
        assert_eq!(
            f.vault.get(&secret_ref(&test, "TOKEN")).unwrap_err().code(),
            ErrorCode::SecretNotFound
        );
        f.envs.delete_var(&dev, "PORT").unwrap();
        assert_eq!(f.envs.vars(&dev).unwrap().len(), 1);
    }
}
