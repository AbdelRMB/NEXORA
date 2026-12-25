//! Snippets in a file, to keep or to share: a JSON document whose format
//! has a version. The projects are not in it: they are of this computer.

use std::collections::HashMap;

use nexora_core::{AppError, Id};
use nexora_db::DbResultExt;
use nexora_db::queries::snippets::{self as q, SnippetCategoryRow, SnippetRow};
use serde::{Deserialize, Serialize};

use crate::language::{self, TEXT};
use crate::model::{Draft, Snippet};
use crate::repository::{MAX_CATEGORY, Repository, fill, invalid, one_line, write_tags};

/// What the document is.
const FORMAT: &str = "nexora.snippets";
/// Its version: a later one is refused.
const VERSION: u32 = 1;
/// Snippets of a document at most.
const MAX_SNIPPETS: usize = 10_000;
/// Bytes of a document at most.
pub const MAX_FILE: usize = 50_000_000;
/// Characters of the name of a tag at most.
const MAX_TAG: usize = 40;

/// A document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    format: String,
    version: u32,
    /// The categories, in order.
    #[serde(default)]
    categories: Vec<String>,
    snippets: Vec<Entry>,
}

/// A snippet of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Entry {
    title: String,
    language: String,
    description: String,
    code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    tags: Vec<String>,
    favorite: bool,
    uses: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    used_at: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

/// What to do with a snippet that is already there: same title, same
/// language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Duplicates {
    /// Keep the one there.
    #[default]
    Skip,
    /// Put the one of the file in its place.
    Replace,
    /// Keep both.
    Both,
}

/// What a document would bring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Snippets that are not there.
    pub new: usize,
    /// Snippets already there.
    pub duplicates: usize,
}

/// What a document brought.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// Snippets added.
    pub added: usize,
    /// Snippets replaced.
    pub replaced: usize,
}

fn same(title: &str, language: &str) -> (String, String) {
    (title.to_lowercase(), language.to_string())
}

impl Library {
    /// Reads and checks a document: once read, it can be imported.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` with the field: `format` (not this kind of
    /// document), `version` (written by a later version), or what is wrong
    /// in a snippet with its `index`.
    pub fn parse(text: &str) -> Result<Self, AppError> {
        if text.len() > MAX_FILE {
            return Err(invalid("size"));
        }
        let mut library: Self =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid("format"))?;
        if library.format != FORMAT {
            return Err(invalid("format"));
        }
        if library.version > VERSION {
            return Err(invalid("version"));
        }
        if library.snippets.len() > MAX_SNIPPETS || library.categories.len() > MAX_SNIPPETS {
            return Err(invalid("size"));
        }
        for name in &mut library.categories {
            *name = one_line(name, "category", MAX_CATEGORY)?;
        }
        for (index, entry) in library.snippets.iter_mut().enumerate() {
            entry
                .check()
                .map_err(|e| e.param("index", (index + 1).to_string()))?;
        }
        Ok(library)
    }

    /// Snippets that come from elsewhere. Those that cannot be kept (no
    /// text, too long…) are left out; the second value counts them.
    #[must_use]
    pub fn of(drafts: Vec<Draft>) -> (Self, usize) {
        let asked = drafts.len();
        let snippets: Vec<Entry> = drafts
            .into_iter()
            .take(MAX_SNIPPETS)
            .filter_map(|draft| {
                let mut entry = Entry {
                    title: draft.title,
                    language: draft.language,
                    description: draft.description,
                    code: draft.code,
                    // Now, once written: no date is later.
                    created_at: i64::MAX,
                    updated_at: i64::MAX,
                    ..Entry::default()
                };
                entry.check().ok().map(|()| entry)
            })
            .collect();
        let left_out = asked - snippets.len();
        let library = Self {
            format: FORMAT.to_string(),
            version: VERSION,
            categories: Vec::new(),
            snippets,
        };
        (library, left_out)
    }

    /// How many snippets it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.snippets.len()
    }

    /// It has no snippet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.snippets.is_empty()
    }

    /// The names of its tags, each once.
    #[must_use]
    pub fn tags(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.snippets
            .iter()
            .flat_map(|s| &s.tags)
            .filter(|t| seen.insert(t.to_lowercase()))
            .cloned()
            .collect()
    }

    /// What it would bring to these snippets.
    #[must_use]
    pub fn plan(&self, there: &[Snippet]) -> Plan {
        let there: std::collections::HashSet<_> = there.iter().map(|s| same(&s.title, &s.language)).collect();
        let duplicates = self
            .snippets
            .iter()
            .filter(|s| there.contains(&same(&s.title, &s.language)))
            .count();
        Plan {
            new: self.snippets.len() - duplicates,
            duplicates,
        }
    }
}

impl Entry {
    /// Checks what will be written, as if it was typed.
    fn check(&mut self) -> Result<(), AppError> {
        // A language this version does not know is only a colour.
        self.language = language::known(&self.language).unwrap_or(TEXT).to_string();
        let mut row = SnippetRow::default();
        fill(&mut row, &self.draft())?;
        self.title = row.title;
        if let Some(category) = &mut self.category {
            *category = one_line(category, "category", MAX_CATEGORY)?;
        }
        for tag in &mut self.tags {
            *tag = one_line(tag, "tag", MAX_TAG)?;
        }
        self.uses = self.uses.max(0);
        Ok(())
    }

    fn draft(&self) -> Draft {
        Draft {
            title: self.title.clone(),
            language: self.language.clone(),
            description: self.description.clone(),
            code: self.code.clone(),
            ..Draft::default()
        }
    }
}

impl Repository {
    /// Every snippet and category, as a document.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn export(&self) -> Result<String, AppError> {
        let categories = self.categories()?;
        let name = |id: &String| categories.iter().find(|c| c.id == *id).map(|c| c.name.clone());
        let library = Library {
            format: FORMAT.to_string(),
            version: VERSION,
            snippets: self
                .list()?
                .into_iter()
                .map(|s| Entry {
                    category: s.category_id.as_ref().and_then(name),
                    title: s.title,
                    language: s.language,
                    description: s.description,
                    code: s.code,
                    tags: s.tags.into_iter().map(|t| t.name).collect(),
                    favorite: s.favorite,
                    uses: s.uses,
                    used_at: s.used_at,
                    created_at: s.created_at,
                    updated_at: s.updated_at,
                })
                .collect(),
            categories: categories.iter().map(|c| c.name.clone()).collect(),
        };
        serde_json::to_string_pretty(&library).map_err(|_| invalid("format"))
    }

    /// Writes a document, all or nothing. `tags`: the identifiers of its
    /// tags, by name in lower case.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn import(
        &self,
        library: &Library,
        duplicates: Duplicates,
        tags: &HashMap<String, String>,
    ) -> Result<Imported, AppError> {
        let now = self.now();
        self.db.write(|tx| {
            let mut categories: HashMap<String, String> = HashMap::new();
            let mut order = 0;
            for c in q::list_snippet_categories(tx).db()? {
                order = order.max(c.sort_order + 1);
                categories.insert(c.name.to_lowercase(), c.id);
            }
            let named = library.snippets.iter().filter_map(|s| s.category.as_ref());
            for name in library.categories.iter().chain(named) {
                if let std::collections::hash_map::Entry::Vacant(slot) = categories.entry(name.to_lowercase())
                {
                    let row = SnippetCategoryRow {
                        id: Id::new().to_string(),
                        name: name.clone(),
                        sort_order: order,
                    };
                    order += 1;
                    q::put_snippet_category(tx, &row).db()?;
                    slot.insert(row.id);
                }
            }
            let mut there: HashMap<_, SnippetRow> = HashMap::new();
            for row in q::list_snippets(tx).db()? {
                there.entry(same(&row.title, &row.language)).or_insert(row);
            }
            let mut done = Imported::default();
            for entry in &library.snippets {
                let old = there.get(&same(&entry.title, &entry.language));
                let mut row = match (old, duplicates) {
                    (Some(_), Duplicates::Skip) => continue,
                    (Some(old), Duplicates::Replace) => {
                        done.replaced += 1;
                        old.clone()
                    }
                    _ => {
                        done.added += 1;
                        SnippetRow {
                            id: Id::new().to_string(),
                            use_count: entry.uses,
                            used_at: entry.used_at.map(|at| at.clamp(0, now)),
                            created_at: entry.created_at.clamp(0, now),
                            ..SnippetRow::default()
                        }
                    }
                };
                let project = row.project_id.clone();
                fill(&mut row, &entry.draft())?;
                row.project_id = project;
                row.category_id = entry
                    .category
                    .as_ref()
                    .and_then(|c| categories.get(&c.to_lowercase()).cloned());
                row.is_favorite = entry.favorite;
                row.updated_at = entry.updated_at.clamp(0, now);
                q::put_snippet(tx, &row).db()?;
                let ids: Vec<String> = entry
                    .tags
                    .iter()
                    .filter_map(|t| tags.get(&t.to_lowercase()).cloned())
                    .collect();
                write_tags(tx, &row.id, &ids)?;
            }
            Ok(done)
        })
    }
}
