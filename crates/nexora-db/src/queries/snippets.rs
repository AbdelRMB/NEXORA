//! Queries of the `snippets` domain.

use rusqlite::{Connection, Row, params};

/// A row of `snippets`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnippetRow {
    pub id: String,
    pub project_id: Option<String>,
    pub category_id: Option<String>,
    pub title: String,
    pub language: String,
    pub description: String,
    pub code: String,
    pub is_favorite: bool,
    pub use_count: i64,
    pub used_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A row of `snippet_categories`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnippetCategoryRow {
    pub id: String,
    pub name: String,
    pub sort_order: i64,
}

/// A tag of a snippet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnippetTagRow {
    pub snippet_id: String,
    pub tag_id: String,
    pub name: String,
    pub color: String,
}

fn snippet(r: &Row<'_>) -> rusqlite::Result<SnippetRow> {
    Ok(SnippetRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        category_id: r.get(2)?,
        title: r.get(3)?,
        language: r.get(4)?,
        description: r.get(5)?,
        code: r.get(6)?,
        is_favorite: r.get(7)?,
        use_count: r.get(8)?,
        used_at: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

const LIST_SNIPPETS: &str = r"SELECT id, project_id, category_id, title, language, description, code, is_favorite, use_count, used_at, created_at, updated_at FROM snippets
ORDER BY title COLLATE NOCASE, id";

/// Every snippet, by title.
///
/// # Errors
///
/// SQLite errors.
pub fn list_snippets(conn: &Connection) -> rusqlite::Result<Vec<SnippetRow>> {
    let mut stmt = conn.prepare_cached(LIST_SNIPPETS)?;
    stmt.query_map([], snippet)?.collect()
}

const GET_SNIPPET: &str = r"SELECT id, project_id, category_id, title, language, description, code, is_favorite, use_count, used_at, created_at, updated_at FROM snippets WHERE id = ?";

/// A snippet.
///
/// # Errors
///
/// SQLite errors; `QueryReturnedNoRows` for an unknown one.
pub fn get_snippet(conn: &Connection, id: &str) -> rusqlite::Result<SnippetRow> {
    let mut stmt = conn.prepare_cached(GET_SNIPPET)?;
    stmt.query_row(params![id], snippet)
}

const PUT_SNIPPET: &str = r"INSERT INTO snippets (id, project_id, category_id, title, language, description, code, is_favorite, use_count, used_at, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET project_id = excluded.project_id, category_id = excluded.category_id, title = excluded.title,
    language = excluded.language, description = excluded.description, code = excluded.code, is_favorite = excluded.is_favorite,
    use_count = excluded.use_count, used_at = excluded.used_at, updated_at = excluded.updated_at";

/// Creates a snippet, or writes it again.
///
/// # Errors
///
/// SQLite errors.
pub fn put_snippet(conn: &Connection, s: &SnippetRow) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PUT_SNIPPET)?;
    stmt.execute(params![
        s.id,
        s.project_id,
        s.category_id,
        s.title,
        s.language,
        s.description,
        s.code,
        s.is_favorite,
        s.use_count,
        s.used_at,
        s.created_at,
        s.updated_at
    ])?;
    Ok(())
}

const COUNT_SNIPPET_USE: &str = r"UPDATE snippets SET use_count = use_count + 1, used_at = ? WHERE id = ?";

/// Counts one more use of a snippet.
///
/// # Errors
///
/// SQLite errors.
pub fn count_snippet_use(conn: &Connection, id: &str, now: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(COUNT_SNIPPET_USE)?;
    stmt.execute(params![now, id])
}

const DELETE_SNIPPET: &str = r"DELETE FROM snippets WHERE id = ?";

/// Deletes a snippet.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_snippet(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_SNIPPET)?;
    stmt.execute(params![id])
}

const LIST_SNIPPET_TAGS: &str = r"SELECT st.snippet_id, t.id, t.name, COALESCE(t.color, '') FROM snippet_tags st JOIN tags t ON t.id = st.tag_id
ORDER BY t.name COLLATE NOCASE";

/// The tags of every snippet.
///
/// # Errors
///
/// SQLite errors.
pub fn list_snippet_tags(conn: &Connection) -> rusqlite::Result<Vec<SnippetTagRow>> {
    let mut stmt = conn.prepare_cached(LIST_SNIPPET_TAGS)?;
    stmt.query_map([], |r| {
        Ok(SnippetTagRow {
            snippet_id: r.get(0)?,
            tag_id: r.get(1)?,
            name: r.get(2)?,
            color: r.get(3)?,
        })
    })?
    .collect()
}

const ADD_SNIPPET_TAG: &str = r"INSERT OR IGNORE INTO snippet_tags (snippet_id, tag_id) VALUES (?, ?)";

/// Gives a tag to a snippet.
///
/// # Errors
///
/// SQLite errors.
pub fn add_snippet_tag(conn: &Connection, snippet: &str, tag: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(ADD_SNIPPET_TAG)?;
    stmt.execute(params![snippet, tag])?;
    Ok(())
}

const CLEAR_SNIPPET_TAGS: &str = r"DELETE FROM snippet_tags WHERE snippet_id = ?";

/// Takes every tag off a snippet.
///
/// # Errors
///
/// SQLite errors.
pub fn clear_snippet_tags(conn: &Connection, snippet: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(CLEAR_SNIPPET_TAGS)?;
    stmt.execute(params![snippet])?;
    Ok(())
}

const MOVE_TAG_SNIPPETS: &str = r"INSERT OR IGNORE INTO snippet_tags (snippet_id, tag_id) SELECT snippet_id, ? FROM snippet_tags WHERE tag_id = ?";

/// Gives the tag `target` to the snippets that have `source`.
///
/// # Errors
///
/// SQLite errors.
pub fn move_tag_snippets(conn: &Connection, target: &str, source: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(MOVE_TAG_SNIPPETS)?;
    stmt.execute(params![target, source])?;
    Ok(())
}

const LIST_SNIPPET_CATEGORIES: &str =
    r"SELECT id, name, sort_order FROM snippet_categories ORDER BY sort_order, name COLLATE NOCASE, id";

/// Every category, in order.
///
/// # Errors
///
/// SQLite errors.
pub fn list_snippet_categories(conn: &Connection) -> rusqlite::Result<Vec<SnippetCategoryRow>> {
    let mut stmt = conn.prepare_cached(LIST_SNIPPET_CATEGORIES)?;
    stmt.query_map([], |r| {
        Ok(SnippetCategoryRow {
            id: r.get(0)?,
            name: r.get(1)?,
            sort_order: r.get(2)?,
        })
    })?
    .collect()
}

const PUT_SNIPPET_CATEGORY: &str = r"INSERT INTO snippet_categories (id, name, sort_order) VALUES (?, ?, ?)
ON CONFLICT (id) DO UPDATE SET name = excluded.name, sort_order = excluded.sort_order";

/// Creates a category, or writes it again.
///
/// # Errors
///
/// SQLite errors.
pub fn put_snippet_category(conn: &Connection, c: &SnippetCategoryRow) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(PUT_SNIPPET_CATEGORY)?;
    stmt.execute(params![c.id, c.name, c.sort_order])?;
    Ok(())
}

const DELETE_SNIPPET_CATEGORY: &str = r"DELETE FROM snippet_categories WHERE id = ?";

/// Deletes a category; its snippets have none any more.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_snippet_category(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_SNIPPET_CATEGORY)?;
    stmt.execute(params![id])
}

/// The queries of this module, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListSnippets", LIST_SNIPPETS),
    ("GetSnippet", GET_SNIPPET),
    ("PutSnippet", PUT_SNIPPET),
    ("CountSnippetUse", COUNT_SNIPPET_USE),
    ("DeleteSnippet", DELETE_SNIPPET),
    ("ListSnippetTags", LIST_SNIPPET_TAGS),
    ("AddSnippetTag", ADD_SNIPPET_TAG),
    ("ClearSnippetTags", CLEAR_SNIPPET_TAGS),
    ("MoveTagSnippets", MOVE_TAG_SNIPPETS),
    ("ListSnippetCategories", LIST_SNIPPET_CATEGORIES),
    ("PutSnippetCategory", PUT_SNIPPET_CATEGORY),
    ("DeleteSnippetCategory", DELETE_SNIPPET_CATEGORY),
];
