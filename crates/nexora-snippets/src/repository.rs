//! The snippets in the database.

use std::collections::HashMap;
use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::queries::snippets::{self as q, SnippetCategoryRow, SnippetRow};
use nexora_db::{Db, DbResultExt, Transaction};

use crate::language::{self, detect};
use crate::model::{Category, Draft, Snippet, Tag};

/// Characters of a title at most.
pub const MAX_TITLE: usize = 200;
/// Characters of a description at most.
pub const MAX_DESCRIPTION: usize = 2000;
/// Bytes of a code at most.
pub const MAX_CODE: usize = 500_000;
/// Characters of the name of a category at most.
pub const MAX_CATEGORY: usize = 60;

/// The snippets of a database.
#[derive(Clone, Debug)]
pub struct Repository {
    pub(crate) db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

pub(crate) fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// `text` on one line, `max` characters at most.
pub(crate) fn one_line(text: &str, field: &str, max: usize) -> Result<String, AppError> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().count() > max {
        return Err(invalid(field));
    }
    Ok(text)
}

/// Writes what was typed in `row`, once checked.
pub(crate) fn fill(row: &mut SnippetRow, draft: &Draft) -> Result<(), AppError> {
    row.title = one_line(&draft.title, "title", MAX_TITLE)?;
    let description = draft.description.trim();
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(invalid("description"));
    }
    row.description = description.to_string();
    if draft.code.trim().is_empty() || draft.code.len() > MAX_CODE {
        return Err(invalid("code"));
    }
    row.code.clone_from(&draft.code);
    row.language = if draft.language.is_empty() {
        detect(&draft.code)
    } else {
        language::known(&draft.language).ok_or_else(|| invalid("language"))?
    }
    .to_string();
    let known = |id: Option<&String>| {
        id.map(|i| Id::parse(i))
            .transpose()
            .map(|i| i.map(|i| i.to_string()))
    };
    row.project_id = known(draft.project_id.as_ref())?;
    row.category_id = known(draft.category_id.as_ref())?;
    Ok(())
}

pub(crate) fn write_tags(tx: &Transaction<'_>, id: &str, tags: &[String]) -> Result<(), AppError> {
    q::clear_snippet_tags(tx, id).db()?;
    for tag in tags {
        q::add_snippet_tag(tx, id, Id::parse(tag)?.as_str()).db()?;
    }
    Ok(())
}

fn read(tx: &Transaction<'_>, id: &str) -> Result<SnippetRow, AppError> {
    match q::get_snippet(tx, id) {
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            Err(AppError::new(ErrorCode::NotFound).param("snippet", id))
        }
        other => other.db(),
    }
}

/// Two categories have different names.
fn check_name(all: &[SnippetCategoryRow], id: &str, name: &str) -> Result<(), AppError> {
    let wanted = name.to_lowercase();
    if all.iter().any(|c| c.id != id && c.name.to_lowercase() == wanted) {
        return Err(AppError::new(ErrorCode::Conflict).param("name", name));
    }
    Ok(())
}

fn position(all: &[SnippetCategoryRow], id: &str) -> Result<usize, AppError> {
    all.iter()
        .position(|c| c.id == id)
        .ok_or_else(|| AppError::new(ErrorCode::NotFound).param("category", id))
}

impl Repository {
    /// The snippets of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    pub(crate) fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// Every snippet, by title.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Snippet>, AppError> {
        let (rows, tags) = self
            .db
            .read(|c| Ok((q::list_snippets(c).db()?, q::list_snippet_tags(c).db()?)))?;
        let mut by_snippet: HashMap<String, Vec<Tag>> = HashMap::new();
        for t in tags {
            by_snippet.entry(t.snippet_id).or_default().push(Tag {
                id: t.tag_id,
                name: t.name,
                color: t.color,
            });
        }
        Ok(rows
            .into_iter()
            .map(|r| Snippet {
                tags: by_snippet.remove(&r.id).unwrap_or_default(),
                id: r.id,
                project_id: r.project_id,
                category_id: r.category_id,
                title: r.title,
                language: r.language,
                description: r.description,
                code: r.code,
                favorite: r.is_favorite,
                uses: r.use_count,
                used_at: r.used_at,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect())
    }

    /// Creates a snippet and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), database errors.
    pub fn create(&self, draft: &Draft) -> Result<String, AppError> {
        let now = self.now();
        let mut row = SnippetRow {
            id: Id::new().to_string(),
            created_at: now,
            updated_at: now,
            ..SnippetRow::default()
        };
        fill(&mut row, draft)?;
        self.db.write(|tx| {
            q::put_snippet(tx, &row).db()?;
            write_tags(tx, &row.id, &draft.tags)
        })?;
        Ok(row.id)
    }

    /// Changes a snippet.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `NOT_FOUND`, database errors.
    pub fn update(&self, id: &str, draft: &Draft) -> Result<(), AppError> {
        let now = self.now();
        self.db.write(|tx| {
            let mut row = read(tx, id)?;
            fill(&mut row, draft)?;
            row.updated_at = now;
            q::put_snippet(tx, &row).db()?;
            write_tags(tx, id, &draft.tags)
        })
    }

    /// Keeps a snippet at hand, or not.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<(), AppError> {
        self.db.write(|tx| {
            let mut row = read(tx, id)?;
            row.is_favorite = favorite;
            q::put_snippet(tx, &row).db()
        })
    }

    /// Files a snippet in a category, or in none.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, database errors.
    pub fn file(&self, id: &str, category: Option<&str>) -> Result<(), AppError> {
        let category = category.map(Id::parse).transpose()?.map(|i| i.to_string());
        self.db.write(|tx| {
            let mut row = read(tx, id)?;
            row.category_id = category;
            q::put_snippet(tx, &row).db()
        })
    }

    /// A snippet was copied: one more use.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn used(&self, id: &str) -> Result<(), AppError> {
        let now = self.now();
        self.db
            .write(|tx| q::count_snippet_use(tx, id, now).db().map(drop))
    }

    /// Deletes a snippet for good.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        self.db.write(|tx| match q::delete_snippet(tx, id).db()? {
            0 => Err(AppError::new(ErrorCode::NotFound).param("snippet", id)),
            _ => Ok(()),
        })
    }

    /// The categories, in order.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn categories(&self) -> Result<Vec<Category>, AppError> {
        Ok(self
            .db
            .read(|c| q::list_snippet_categories(c).db())?
            .into_iter()
            .map(|c| Category {
                id: c.id,
                name: c.name,
            })
            .collect())
    }

    /// Creates a category, the last one, and returns its identifier.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT` (name taken), database errors.
    pub fn create_category(&self, name: &str) -> Result<String, AppError> {
        let name = one_line(name, "name", MAX_CATEGORY)?;
        self.db.write(|tx| {
            let all = q::list_snippet_categories(tx).db()?;
            check_name(&all, "", &name)?;
            let row = SnippetCategoryRow {
                id: Id::new().to_string(),
                name,
                sort_order: all.last().map_or(0, |c| c.sort_order + 1),
            };
            q::put_snippet_category(tx, &row).db()?;
            Ok(row.id)
        })
    }

    /// Renames a category.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (field), `CONFLICT` (name taken), `NOT_FOUND`,
    /// database errors.
    pub fn rename_category(&self, id: &str, name: &str) -> Result<(), AppError> {
        let name = one_line(name, "name", MAX_CATEGORY)?;
        self.db.write(|tx| {
            let mut all = q::list_snippet_categories(tx).db()?;
            let at = position(&all, id)?;
            check_name(&all, id, &name)?;
            all[at].name = name;
            q::put_snippet_category(tx, &all[at]).db()
        })
    }

    /// Moves a category up or down by one place; nothing at the ends.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn move_category(&self, id: &str, up: bool) -> Result<(), AppError> {
        self.db.write(|tx| {
            let mut all = q::list_snippet_categories(tx).db()?;
            let at = position(&all, id)?;
            let to = if up { at.checked_sub(1) } else { Some(at + 1) };
            let Some(to) = to.filter(|to| *to < all.len()) else {
                return Ok(());
            };
            all.swap(at, to);
            for (order, row) in (0..).zip(&mut all) {
                row.sort_order = order;
                q::put_snippet_category(tx, row).db()?;
            }
            Ok(())
        })
    }

    /// Deletes a category; its snippets have none any more.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn delete_category(&self, id: &str) -> Result<(), AppError> {
        self.db
            .write(|tx| match q::delete_snippet_category(tx, id).db()? {
                0 => Err(AppError::new(ErrorCode::NotFound).param("category", id)),
                _ => Ok(()),
            })
    }
}
