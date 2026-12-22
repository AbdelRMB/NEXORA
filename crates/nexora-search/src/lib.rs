//! Full text search: the `search_index` table (FTS5, accents ignored,
//! prefixes indexed) that triggers keep in step with the projects, tasks,
//! notes and snippets.
//!
//! What is typed becomes a query of prefixes that must all be found, so
//! nothing typed is read as FTS5 syntax: `ré` finds "Réunion" and
//! "prerequis" does not need its accents.

use std::sync::Arc;

use nexora_core::AppError;
use nexora_db::{Db, DbResultExt};

/// Results returned, at most.
pub const MAX_RESULTS: usize = 50;

/// What a result is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A project.
    Project,
    /// A task.
    Task,
    /// A note.
    Note,
    /// A snippet.
    Snippet,
}

impl Kind {
    /// Its name in the index.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Kind::Project => "project",
            Kind::Task => "task",
            Kind::Note => "note",
            Kind::Snippet => "snippet",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        [Kind::Project, Kind::Task, Kind::Note, Kind::Snippet]
            .into_iter()
            .find(|k| k.key() == key)
    }
}

/// A result.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// What it is.
    pub kind: Kind,
    /// Its identifier.
    pub id: String,
    /// Its project, or empty.
    pub project: String,
    /// Its title.
    pub title: String,
    /// The words around the first match in its text, matches between
    /// `\u{2}` and `\u{3}`; empty when the title matched only.
    pub excerpt: String,
    /// Its rank: lower is better (BM25; title, tags, then text).
    pub rank: f64,
}

/// The FTS5 query of what is typed: every word as a quoted prefix, all
/// needed; `None` when nothing searchable is typed.
#[must_use]
pub fn query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The index.
#[derive(Clone, Debug)]
pub struct Index {
    db: Arc<Db>,
}

impl Index {
    /// The index of `db`.
    #[must_use]
    pub const fn new(db: Arc<Db>) -> Self {
        Self { db }
    }

    /// The best results for `text` among `kinds` (all when empty).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn search(&self, text: &str, kinds: &[Kind], limit: usize) -> Result<Vec<Found>, AppError> {
        let Some(query) = query(text) else {
            return Ok(Vec::new());
        };
        let limit = i64::try_from(limit.min(MAX_RESULTS)).unwrap_or(50);
        self.db.read(|c| {
            let mut statement = c
                .prepare_cached(
                    "SELECT kind, id, project, title, \
                     snippet(search_index, 4, char(2), char(3), '…', 10), \
                     bm25(search_index, 0.0, 0.0, 0.0, 10.0, 1.0, 5.0) AS rank \
                     FROM search_index WHERE search_index MATCH ?1 ORDER BY rank LIMIT ?2",
                )
                .db()?;
            // The kinds are filtered after the match: FTS5 cannot index them.
            let over = if kinds.is_empty() { limit } else { limit * 4 };
            let rows = statement
                .query_map(rusqlite::params![query, over], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        Found {
                            kind: Kind::Project,
                            id: r.get(1)?,
                            project: r.get(2)?,
                            title: r.get(3)?,
                            excerpt: r.get(4)?,
                            rank: r.get(5)?,
                        },
                    ))
                })
                .db()?;
            let mut found = Vec::new();
            for row in rows {
                let (key, mut f) = row.db()?;
                let Some(kind) = Kind::from_key(&key) else {
                    continue;
                };
                if !kinds.is_empty() && !kinds.contains(&kind) {
                    continue;
                }
                f.kind = kind;
                if !f.excerpt.contains('\u{2}') {
                    f.excerpt.clear();
                }
                found.push(f);
                if found.len() >= usize::try_from(limit).unwrap_or(MAX_RESULTS) {
                    break;
                }
            }
            Ok(found)
        })
    }

    /// Rebuilds the whole index (Settings › Data).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn rebuild(&self) -> Result<(), AppError> {
        self.db.with_writer(nexora_db::migrate::rebuild_search_index)
    }
}

#[cfg(test)]
mod tests;
