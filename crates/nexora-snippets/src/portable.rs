//! A snippet as another computer reads it: nothing in it is an identifier
//! of this one.

use std::collections::HashMap;

use nexora_core::{AppError, Id};
use nexora_db::queries::snippets::{self as q, SnippetCategoryRow, SnippetRow};
use nexora_db::{DbResultExt, Transaction, tags};
use serde::{Deserialize, Serialize};

use crate::model::Draft;
use crate::repository::{MAX_CATEGORY, Repository, fill, one_line};

/// What a snippet says, and where it is filed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct Portable {
    /// Title.
    pub title: String,
    /// Language.
    pub language: String,
    /// What it is for.
    #[serde(default)]
    pub description: String,
    /// The code.
    pub code: String,
    /// The name of its category; empty: none.
    #[serde(default)]
    pub category: String,
    /// Favorite.
    #[serde(default)]
    pub favorite: bool,
    /// Name and color of its tags, by name.
    #[serde(default)]
    pub tags: Vec<(String, String)>,
    /// Creation, Unix milliseconds.
    #[serde(default)]
    pub created_at: i64,
}

/// A snippet of this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    /// Identifier.
    pub id: String,
    /// Its project, on this computer.
    pub project_id: Option<String>,
    /// Last change, Unix milliseconds.
    pub updated_at: i64,
    /// What the others get.
    pub snippet: Portable,
}

/// The category of that name, made when it is not there.
fn category(tx: &Transaction<'_>, name: &str) -> Result<Option<String>, AppError> {
    if name.is_empty() {
        return Ok(None);
    }
    let name = one_line(name, "category", MAX_CATEGORY)?;
    let all = q::list_snippet_categories(tx).db()?;
    let wanted = name.to_lowercase();
    if let Some(found) = all.iter().find(|c| c.name.to_lowercase() == wanted) {
        return Ok(Some(found.id.clone()));
    }
    let row = SnippetCategoryRow {
        id: Id::new().to_string(),
        name,
        sort_order: all.last().map_or(0, |c| c.sort_order + 1),
    };
    q::put_snippet_category(tx, &row).db()?;
    Ok(Some(row.id))
}

impl Repository {
    /// Every snippet, or the one asked.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn outgoing(&self, only: Option<&str>) -> Result<Vec<Outgoing>, AppError> {
        let categories: HashMap<String, String> =
            self.categories()?.into_iter().map(|c| (c.id, c.name)).collect();
        let out = |s: crate::Snippet| {
            let mut tags: Vec<_> = s.tags.into_iter().map(|t| (t.name, t.color)).collect();
            tags.sort();
            Outgoing {
                id: s.id,
                project_id: s.project_id,
                updated_at: s.updated_at,
                snippet: Portable {
                    title: s.title,
                    language: s.language,
                    description: s.description,
                    code: s.code,
                    category: s
                        .category_id
                        .and_then(|c| categories.get(&c).cloned())
                        .unwrap_or_default(),
                    favorite: s.favorite,
                    tags,
                    created_at: s.created_at,
                },
            }
        };
        Ok(self
            .list()?
            .into_iter()
            .filter(|s| only.is_none_or(|id| s.id == id))
            .map(out)
            .collect())
    }

    /// Writes a snippet that comes from another computer, changed there
    /// `at`. How often it was used here is kept.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), database errors.
    pub fn receive(
        &self,
        id: &str,
        project: Option<&str>,
        snippet: &Portable,
        at: i64,
    ) -> Result<(), AppError> {
        let id = Id::parse(id)?.to_string();
        let draft = Draft {
            title: snippet.title.clone(),
            language: snippet.language.clone(),
            description: snippet.description.clone(),
            code: snippet.code.clone(),
            project_id: project.map(ToString::to_string),
            ..Draft::default()
        };
        self.db.write(|tx| {
            let before = match q::get_snippet(tx, &id) {
                Err(rusqlite::Error::QueryReturnedNoRows) => SnippetRow {
                    id: id.clone(),
                    ..SnippetRow::default()
                },
                other => other.db()?,
            };
            let left = before.category_id.clone();
            let mut row = SnippetRow {
                created_at: snippet.created_at,
                updated_at: at,
                is_favorite: snippet.favorite,
                ..before
            };
            fill(&mut row, &draft)?;
            row.category_id = category(tx, &snippet.category)?;
            q::put_snippet(tx, &row).db()?;
            q::clear_snippet_tags(tx, &row.id).db()?;
            for tag in tags::named(tx, &snippet.tags)? {
                q::add_snippet_tag(tx, &row.id, &tag).db()?;
            }
            // A category whose last snippet left was renamed or removed.
            if let Some(left) = left.filter(|l| Some(l) != row.category_id.as_ref())
                && !q::list_snippets(tx)
                    .db()?
                    .iter()
                    .any(|s| s.category_id.as_ref() == Some(&left))
            {
                q::delete_snippet_category(tx, &left).db()?;
            }
            Ok(())
        })
    }

    /// Deletes a snippet another computer deleted.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn forget(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| q::delete_snippet(tx, id).db().map(drop))
    }
}
