//! Tags named by what comes from another computer.

use nexora_core::{AppError, ErrorCode, Id};
use rusqlite::Connection;

use crate::DbResultExt;
use crate::queries::projects::{self as q, InsertTagParams};

/// Tags of a thing at most.
const MAX_TAGS: usize = 100;
/// Characters of a name at most.
const MAX_NAME: usize = 100;

/// The identifiers of tags given by name and color. Those that are not
/// there are made; the others keep their color.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (`tags`), database errors.
pub fn named(conn: &Connection, tags: &[(String, String)]) -> Result<Vec<String>, AppError> {
    let wrong = |name: &str| {
        name.trim().is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control)
    };
    if tags.len() > MAX_TAGS || tags.iter().any(|(name, _)| wrong(name)) {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "tags"));
    }
    let mut ids: Vec<String> = Vec::with_capacity(tags.len());
    for (name, color) in tags {
        let name = name.trim();
        let id = match q::get_tag_id_by_name(conn, name) {
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                let hex = color
                    .strip_prefix('#')
                    .is_some_and(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()));
                let tag = InsertTagParams {
                    id: Id::new().to_string(),
                    name: name.to_string(),
                    color: hex.then(|| color.clone()),
                };
                q::insert_tag(conn, &tag).db()?;
                tag.id
            }
            other => other.db()?,
        };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}
