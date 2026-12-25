//! The spaces this computer belongs to: its folder and what is known, in
//! the database; its key, in the vault.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id, pathguard};
use nexora_db::queries::sync::{self as q, SyncRecordRow, SyncSpaceRow};
use nexora_db::{Db, DbResultExt};
use nexora_secrets::Store as Vault;
use serde_json::Value as Json;

use crate::folder::{Device, Folder};
use crate::key::Key;
use crate::merge::{Arrival, Known, Local, Record, Seen};

/// Characters of the name of a space at most.
const MAX_NAME: usize = 100;
/// Spaces at most.
const MAX_SPACES: usize = 20;

/// Who a space is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The computers of the user: everything is the same on each. One only.
    Mine,
    /// A team: only what is shared with it.
    Team,
}

impl Role {
    const fn id(self) -> &'static str {
        match self {
            Role::Mine => "mine",
            Role::Team => "team",
        }
    }
}

/// A space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Space {
    /// Its identifier, on this computer only.
    pub id: String,
    /// Who it is for.
    pub role: Role,
    /// Its name.
    pub name: String,
    /// The folder that carries it.
    pub folder: String,
    /// The identifier of this computer in it.
    pub device: String,
    /// The last time it went well, Unix milliseconds; 0: never.
    pub synced_at: i64,
    /// Something changed since the file of this computer was written.
    pub unwritten: bool,
}

/// What a synchronization did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Synced {
    /// Changes of other computers written here.
    pub received: usize,
    /// Those that could not be.
    pub refused: usize,
    /// The other computers.
    pub devices: Vec<Device>,
    /// The kinds of what was written here.
    pub kinds: Vec<String>,
}

/// The spaces of this computer. Every method blocks.
#[derive(Clone)]
pub struct Spaces {
    db: Arc<Db>,
    vault: Arc<Vault>,
    clock: Arc<dyn Clock>,
    /// One synchronization at a time.
    busy: Arc<Mutex<()>>,
}

impl std::fmt::Debug for Spaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spaces").finish_non_exhaustive()
    }
}

fn reference(space: &str) -> String {
    format!("sync:{space}")
}

fn read_space(row: SyncSpaceRow) -> Space {
    Space {
        role: if row.role == Role::Team.id() {
            Role::Team
        } else {
            Role::Mine
        },
        id: row.id,
        name: row.name,
        folder: row.folder,
        device: row.device,
        synced_at: row.synced_at,
        unwritten: row.is_unwritten,
    }
}

impl Spaces {
    /// The spaces of `db`, their keys in `vault`.
    #[must_use]
    pub fn new(db: Arc<Db>, vault: Arc<Vault>, clock: Arc<dyn Clock>) -> Self {
        Self {
            db,
            vault,
            clock,
            busy: Arc::default(),
        }
    }

    /// The spaces, that of the user first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Space>, AppError> {
        let rows = self.db.read(|c| q::list_sync_spaces(c).db())?;
        Ok(rows.into_iter().map(read_space).collect())
    }

    fn get(&self, space: &str) -> Result<Space, AppError> {
        let found = self.list()?.into_iter().find(|s| s.id == space);
        found.ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    /// Joins the space of a folder with its `key`, or makes one with a new
    /// key.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`name`, `folder`), `CONFLICT` (`space`: there is
    /// already one for the user, or for this folder; `limit`), `SYNC_FOLDER`,
    /// `SYNC_KEY` (the folder has files this key does not open, or a new key
    /// was asked for a folder in use), database and vault errors.
    pub fn join(&self, role: Role, name: &str, folder: &Path, key: Option<Key>) -> Result<Space, AppError> {
        let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(invalid("name"));
        }
        let folder = pathguard::clean(&folder.to_string_lossy()).map_err(|_| invalid("folder"))?;
        if !folder.is_dir() {
            return Err(invalid("folder"));
        }
        let folder = folder.to_string_lossy().into_owned();
        let conflict = |what: &str| Err(AppError::new(ErrorCode::Conflict).param("space", what));
        let list = self.list()?;
        if role == Role::Mine && list.iter().any(|s| s.role == Role::Mine) {
            return conflict("mine");
        }
        if list.iter().any(|s| s.folder.eq_ignore_ascii_case(&folder)) {
            return conflict("folder");
        }
        if list.len() >= MAX_SPACES {
            return conflict("limit");
        }
        let fresh = key.is_none();
        let key = key.unwrap_or_default();
        let others = Folder::new(&folder).read(&key, "")?;
        if others.closed > 0 || (fresh && !others.devices.is_empty()) {
            return Err(AppError::new(ErrorCode::SyncKey));
        }
        let row = SyncSpaceRow {
            id: Id::new().to_string(),
            role: role.id().to_string(),
            name: name.to_string(),
            folder,
            device: Id::new().to_string(),
            synced_at: 0,
            is_unwritten: true,
            created_at: unix_millis(self.clock.now()),
        };
        self.vault.set(&reference(&row.id), &key.text())?;
        if let Err(e) = self.db.write(|tx| q::insert_sync_space(tx, &row).db()) {
            // No key without its space.
            let _ = self.vault.delete(&reference(&row.id));
            return Err(e);
        }
        Ok(read_space(row))
    }

    /// The key of a space, to copy it to another computer.
    ///
    /// # Errors
    ///
    /// `SYNC_KEY` when the vault lost it, vault errors.
    pub fn key(&self, space: &str) -> Result<Key, AppError> {
        let text = self.vault.get(&reference(space)).map_err(|e| {
            if e.code() == ErrorCode::SecretNotFound {
                AppError::new(ErrorCode::SyncKey)
            } else {
                e
            }
        })?;
        Key::parse(text.reveal()).map_err(|_| AppError::new(ErrorCode::SyncKey))
    }

    /// Leaves a space. The data stay here and on the other computers; the
    /// file of this one is removed when its folder is there.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database and vault errors.
    pub fn leave(&self, space: &str) -> Result<(), AppError> {
        let _one = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let space = self.get(space)?;
        let _ = Folder::new(&space.folder).forget(&space.device);
        self.db.write(|tx| q::delete_sync_space(tx, &space.id).db())?;
        match self.vault.delete(&reference(&space.id)) {
            Err(e) if e.code() != ErrorCode::SecretNotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Forgets another computer: its file is removed. What it changed stays.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, `SYNC_FOLDER`, database errors.
    pub fn forget(&self, space: &str, device: &str) -> Result<(), AppError> {
        Folder::new(&self.get(space)?.folder).forget(device)
    }

    fn known(&self, space: &str) -> Result<Known, AppError> {
        let rows = self.db.read(|c| q::list_sync_records(c, space).db())?;
        let parse = |text: &str| serde_json::from_str::<Json>(text).map_err(AppError::internal);
        let mut known = Known::default();
        for row in rows {
            let data = row.data.as_deref().map(parse).transpose()?;
            let seen = match &row.seen {
                Some(text) => Some(parse(text)?),
                // The same: written once.
                None if row.is_seen => data.clone(),
                None => None,
            };
            let name = (row.kind, row.id);
            if let Some(data) = seen {
                let unplaced = serde_json::from_str(&row.unplaced).map_err(AppError::internal)?;
                known.seen.insert(name.clone(), Seen { data, unplaced });
            }
            let record = Record {
                kind: name.0.clone(),
                id: name.1.clone(),
                at: row.at,
                data,
            };
            known.records.insert(name, record);
        }
        Ok(known)
    }

    /// Whether a thing is shared with a team, and with which ones.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn shared_with(&self, kind: &str, id: &str) -> Result<Vec<String>, AppError> {
        self.db.read(|c| q::list_sync_spaces_of(c, kind, id).db())
    }

    /// Shares a thing with a team, or stops. The others are told the next
    /// time.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn share(&self, space: &str, kind: &str, id: &str, on: bool) -> Result<(), AppError> {
        let _one = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let space = self.get(space)?;
        let name = (kind.to_string(), id.to_string());
        let before = self.known(&space.id)?.records.remove(&name);
        let now = unix_millis(self.clock.now());
        let at = before.map_or(0, |r| now.max(r.at.saturating_add(1)));
        let row = SyncRecordRow {
            kind: name.0,
            id: name.1,
            at,
            // Read when it is synchronized.
            data: on.then(|| "null".to_string()),
            seen: None,
            is_seen: false,
            unplaced: "[]".to_string(),
        };
        self.db.write(|tx| {
            q::upsert_sync_record(tx, &space.id, &row).db()?;
            q::set_sync_space_unwritten(tx, &space.id, true).db()
        })
    }

    /// Reads what the others changed, writes it here, then tells them what
    /// changed here. `device` is the name of this computer.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `SYNC_FOLDER` (not there now), `SYNC_KEY` (the files of
    /// the others are written with another key), `SYNC_TOO_LARGE`, those of
    /// `local`, database and vault errors.
    pub fn sync(&self, space: &str, device: &str, local: &dyn Local) -> Result<Synced, AppError> {
        let _one = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let space = self.get(space)?;
        let key = self.key(&space.id)?;
        let folder = Folder::new(&space.folder);
        let now = unix_millis(self.clock.now());
        let before = self.known(&space.id)?;
        let mut known = before.clone();
        // First, so that an unreachable folder changes nothing.
        let others = folder.read(&key, &space.device)?;
        if others.closed > 0 && others.devices.is_empty() {
            return Err(AppError::new(ErrorCode::SyncKey));
        }
        known.notice(local.items(&known)?, local.kinds(), now);
        // Kept before anything is written: what changed here is not lost if
        // it stops.
        self.keep(&space.id, &before, &known)?;
        let noticed = known.clone();
        let mut done = Synced {
            devices: others.devices,
            ..Synced::default()
        };
        let news = known.news(others.records, local.kinds(), now);
        let result = receive(&mut known, news, local, &mut done);
        // What was written is kept, even when the rest failed.
        self.keep(&space.id, &noticed, &known)?;
        result?;
        if self.get(&space.id)?.unwritten || !folder.has(&space.device) {
            let me = Device {
                id: space.device.clone(),
                name: device.to_string(),
                at: now,
            };
            folder.write(&key, &me, &known.records())?;
            self.db
                .write(|tx| q::set_sync_space_unwritten(tx, &space.id, false).db())?;
        }
        self.db
            .write(|tx| q::set_sync_space_time(tx, &space.id, now).db())?;
        Ok(done)
    }

    /// Writes what changed in what is known.
    fn keep(&self, space: &str, before: &Known, after: &Known) -> Result<(), AppError> {
        self.db.write(|tx| {
            if before.records != after.records {
                q::set_sync_space_unwritten(tx, space, true).db()?;
            }
            for (name, record) in &after.records {
                let seen = after.seen.get(name);
                if before.records.get(name) == Some(record) && before.seen.get(name) == seen {
                    continue;
                }
                let row = SyncRecordRow {
                    kind: record.kind.clone(),
                    id: record.id.clone(),
                    at: record.at,
                    data: record.data.as_ref().map(ToString::to_string),
                    seen: seen
                        .filter(|s| Some(&s.data) != record.data.as_ref())
                        .map(|s| s.data.to_string()),
                    is_seen: seen.is_some(),
                    unplaced: Json::from(seen.map_or_default(|s| s.unplaced.clone())).to_string(),
                };
                q::upsert_sync_record(tx, space, &row).db()?;
            }
            for (kind, id) in before.records.keys().filter(|n| !after.records.contains_key(*n)) {
                q::delete_sync_record(tx, space, kind, id).db()?;
            }
            Ok(())
        })
    }
}

/// Writes the changes of the others. One whose holder is not here yet is
/// tried again after the others.
fn receive(
    known: &mut Known,
    news: Vec<Record>,
    local: &dyn Local,
    done: &mut Synced,
) -> Result<(), AppError> {
    let mut waiting = news;
    let mut alone = false;
    while !waiting.is_empty() {
        let mut again = Vec::new();
        let count = waiting.len();
        for record in waiting {
            let arrival = Arrival { at: record.at, alone };
            let written = match &record.data {
                Some(data) => local.put(&record.kind, &record.id, data, arrival),
                None => local.remove(&record.kind, &record.id).map(|()| None),
            };
            match written {
                Ok(item) => {
                    done.received += 1;
                    if !done.kinds.contains(&record.kind) {
                        done.kinds.push(record.kind.clone());
                    }
                    known.take(record, item);
                }
                Err(e) if e.code() == ErrorCode::NotFound && !alone => again.push(record),
                Err(e) if matches!(e.code(), ErrorCode::NotFound | ErrorCode::InvalidArgument) => {
                    tracing::warn!(kind = %record.kind, error = %e, "a change of another computer was refused");
                    done.refused += 1;
                }
                Err(e) => return Err(e),
            }
        }
        alone = again.len() == count;
        waiting = again;
    }
    Ok(())
}
