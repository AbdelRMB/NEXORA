//! Which change of a thing wins.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexora_core::AppError;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// A deletion is told to the others for this long.
const KEEP_DELETIONS: i64 = 365 * 24 * 3600 * 1000;

/// What identifies a thing: its kind and its identifier.
pub(crate) type Name = (String, String);

/// A thing of this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// `note`, `task`…
    pub kind: &'static str,
    /// Its identifier, the same on every computer.
    pub id: String,
    /// All that is shared of it.
    pub data: Json,
    /// Its last change, Unix milliseconds: used the first time it is seen.
    pub changed: i64,
    /// The projects `data` names that are not on this computer.
    pub unplaced: Vec<String>,
}

/// How a thing looked on this computer the last time. What this computer
/// says of a thing can differ from what it received (the case of the name
/// of a tag): that is not a change to tell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seen {
    pub data: Json,
    pub unplaced: Vec<String>,
}

/// The last change known of a thing.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Record {
    /// Its kind.
    pub kind: String,
    /// Its identifier.
    pub id: String,
    /// When it was changed, Unix milliseconds.
    pub at: i64,
    /// What it became; nothing: it was deleted.
    pub data: Option<Json>,
}

/// What is known, from here and from the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub(crate) records: HashMap<Name, Record>,
    pub(crate) seen: HashMap<Name, Seen>,
}

/// When a thing is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// When it was changed, Unix milliseconds.
    pub at: i64,
    /// What it is in did not come: it is written without it.
    pub alone: bool,
}

/// The data of this computer.
pub trait Local {
    /// Everything that is shared. `known` helps with what this computer
    /// cannot say itself, like a project it does not have.
    ///
    /// # Errors
    ///
    /// Those of the data.
    fn items(&self, known: &Known) -> Result<Vec<Item>, AppError>;

    /// The order in which the kinds are written; the others are ignored.
    fn kinds(&self) -> &'static [&'static str];

    /// Writes a thing that comes from another computer, checked like what a
    /// file would bring, and tells how it looks here.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`; `NOT_FOUND` when what it is in is not here yet,
    /// never when it is written `alone`; those of the data.
    fn put(&self, kind: &str, id: &str, data: &Json, arrival: Arrival) -> Result<Option<Item>, AppError>;

    /// Removes a thing another computer removed.
    ///
    /// # Errors
    ///
    /// Those of the data.
    fn remove(&self, kind: &str, id: &str) -> Result<(), AppError>;
}

fn name(kind: &str, id: &str) -> Name {
    (kind.to_string(), id.to_string())
}

/// Whether a change wins over another. At the same time, any of the two
/// does, as long as every computer chooses the same.
fn wins(new: &Record, old: &Record) -> bool {
    let text = |r: &Record| r.data.as_ref().map(ToString::to_string);
    new.at > old.at || (new.at == old.at && new.data != old.data && text(new) > text(old))
}

impl Known {
    /// What is known of a thing that still exists.
    #[must_use]
    pub fn data(&self, kind: &str, id: &str) -> Option<&Json> {
        self.records.get(&name(kind, id)).and_then(|r| r.data.as_ref())
    }

    /// The projects of a thing that were not on this computer the last
    /// time.
    #[must_use]
    pub fn unplaced(&self, kind: &str, id: &str) -> &[String] {
        self.seen.get(&name(kind, id)).map_or(&[], |s| &s.unplaced)
    }

    /// The identifiers of the things of a kind that still exist.
    pub fn alive<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a str> {
        self.records
            .values()
            .filter(move |r| r.kind == kind && r.data.is_some())
            .map(|r| r.id.as_str())
    }

    /// Notes what changed on this computer since the last time.
    pub(crate) fn notice(&mut self, items: Vec<Item>, kinds: &[&str], now: i64) {
        let mut gone: HashSet<Name> = self
            .records
            .iter()
            .filter(|(_, r)| r.data.is_some() && kinds.contains(&r.kind.as_str()))
            .map(|(name, _)| name.clone())
            .collect();
        for item in items {
            let name = name(item.kind, &item.id);
            gone.remove(&name);
            let seen = self.seen.insert(
                name.clone(),
                Seen {
                    data: item.data.clone(),
                    unplaced: item.unplaced,
                },
            );
            let at = match self.records.get(&name) {
                Some(known) if known.data.is_some() && seen.is_some_and(|s| s.data == item.data) => continue,
                // After what it replaces, whatever the clocks say.
                Some(known) => now.max(known.at.saturating_add(1)),
                None => item.changed.min(now),
            };
            let record = Record {
                kind: name.0.clone(),
                id: name.1.clone(),
                at,
                data: Some(item.data),
            };
            self.records.insert(name, record);
        }
        for name in gone {
            self.seen.remove(&name);
            if let Some(record) = self.records.get_mut(&name) {
                record.at = now.max(record.at.saturating_add(1));
                record.data = None;
            }
        }
        self.records
            .retain(|_, r| r.data.is_some() || now.saturating_sub(r.at) < KEEP_DELETIONS);
    }

    /// The changes of the others that win over what is known, in the order
    /// they are to be written: what holds others first, deletions last.
    pub(crate) fn news(&self, others: Vec<Record>, kinds: &[&str], now: i64) -> Vec<Record> {
        let mut best: BTreeMap<Name, Record> = BTreeMap::new();
        for record in others {
            let expired = record.data.is_none() && now.saturating_sub(record.at) >= KEEP_DELETIONS;
            if expired || !kinds.contains(&record.kind.as_str()) {
                continue;
            }
            let name = name(&record.kind, &record.id);
            let known = self.records.get(&name);
            // Never heard of, and already gone.
            if known.is_none() && record.data.is_none() {
                continue;
            }
            let newer = |r: &Record| wins(&record, r);
            if known.is_none_or(newer) && best.get(&name).is_none_or(newer) {
                best.insert(name, record);
            }
        }
        let place = |r: &Record| {
            let kind = kinds.iter().position(|k| *k == r.kind).unwrap_or(kinds.len());
            match r.data {
                Some(_) => (0, kind),
                None => (1, kinds.len() - kind),
            }
        };
        let mut news: Vec<Record> = best.into_values().collect();
        news.sort_by_key(place);
        news
    }

    /// A change of another computer was written; it looks like `item` here.
    pub(crate) fn take(&mut self, record: Record, item: Option<Item>) {
        let name = name(&record.kind, &record.id);
        match item {
            Some(item) => self.seen.insert(
                name.clone(),
                Seen {
                    data: item.data,
                    unplaced: item.unplaced,
                },
            ),
            None => self.seen.remove(&name),
        };
        self.records.insert(name, record);
    }

    /// Everything, always in the same order.
    pub(crate) fn records(&self) -> Vec<&Record> {
        let mut all: Vec<&Record> = self.records.values().collect();
        all.sort_by(|a, b| (&a.kind, &a.id).cmp(&(&b.kind, &b.id)));
        all
    }
}
