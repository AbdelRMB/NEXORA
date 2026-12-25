//! Asking a database.

mod mysql;
mod postgres;
mod sqlite;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use nexora_secrets::Secret;

use crate::model::{Column, Draft, Kind, Table};

/// Rows of an answer at most.
pub const MAX_ROWS: usize = 1000;
/// Bytes of an answer at most, about.
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Characters of a value at most.
const MAX_VALUE: usize = 10_000;
/// Columns read to list the tables at most.
const MAX_COLUMNS: usize = 50_000;
/// How long the server has to accept the connection.
const CONNECT: Duration = Duration::from_secs(10);
/// How long a question may take.
const PATIENCE: Duration = Duration::from_secs(30);

/// What a query answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The names of the columns; none: the query gives no row.
    pub columns: Vec<String>,
    /// The rows, as text; `None`: `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// There were more rows than [`MAX_ROWS`].
    pub more: bool,
    /// The rows changed, for a query without columns.
    pub changed: u64,
    /// How long it took.
    pub took: Duration,
}

/// Rows, until there are enough.
#[derive(Debug, Default)]
struct Rows {
    answer: Answer,
    bytes: usize,
}

impl Rows {
    /// Adds a row; `false`: it was one too many, and the rest is not wanted.
    fn push(&mut self, row: Vec<Option<String>>) -> bool {
        if self.answer.rows.len() >= MAX_ROWS || self.bytes > MAX_BYTES {
            self.answer.more = true;
            return false;
        }
        self.bytes += row.iter().flatten().map(String::len).sum::<usize>() + 32 * row.len();
        self.answer.rows.push(row);
        true
    }
}

/// A value short enough to be shown.
fn shown(text: &str) -> String {
    match text.char_indices().nth(MAX_VALUE) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

/// Bytes as text, or in hexadecimal when they are not.
fn from_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    if let Ok(text) = std::str::from_utf8(bytes)
        && !text.contains('\0')
    {
        return shown(text);
    }
    let mut out = String::from("0x");
    for byte in bytes.iter().take(MAX_VALUE / 2) {
        let _ = write!(out, "{byte:02x}");
    }
    if bytes.len() > MAX_VALUE / 2 {
        out.push('…');
    }
    out
}

/// The database refused, with its own words.
fn refused(message: &str) -> AppError {
    let message: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(500)
        .collect();
    AppError::new(ErrorCode::DatabaseRefused).param("message", message)
}

fn unavailable(cause: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::DatabaseUnavailable).with_cause(cause.to_string())
}

/// Tables from the columns of all of them, those of a table one after the
/// other: schema, table, view, column, type, key.
fn gathered(columns: impl IntoIterator<Item = (String, String, bool, Option<Column>)>) -> Vec<Table> {
    let mut tables: Vec<Table> = Vec::new();
    for (schema, name, view, column) in columns {
        if tables
            .last()
            .is_none_or(|t| (&t.schema, &t.name) != (&schema, &name))
        {
            tables.push(Table {
                schema,
                name,
                view,
                columns: Vec::new(),
            });
        }
        if let (Some(table), Some(column)) = (tables.last_mut(), column) {
            table.columns.push(column);
        }
    }
    tables
}

/// The tables and the views of a database.
///
/// # Errors
///
/// `DATABASE_UNAVAILABLE`, `DATABASE_PASSWORD`, `DATABASE_REFUSED`
/// (`message`), `TIMEOUT`.
pub fn tables(draft: &Draft, password: &Secret) -> Result<Vec<Table>, AppError> {
    match draft.kind {
        Kind::Sqlite => sqlite::tables(draft),
        Kind::Postgres => postgres::tables(draft, password),
        Kind::MySql => {
            let (draft, password) = (draft.clone(), password.clone());
            within(move |tell| {
                let _ = tell.send(mysql::tables(&draft, &password));
            })
        }
    }
}

/// Runs one statement. Unless the connection is `writable`, the database is
/// asked to refuse any change: a guard against mistakes, not against someone
/// who wants to go round it.
///
/// # Errors
///
/// Those of [`tables`], `INVALID_ARGUMENT` (`sql`) without a statement.
pub fn run(draft: &Draft, password: &Secret, sql: &str) -> Result<Answer, AppError> {
    let sql = sql.trim();
    if sql.is_empty() || sql.contains('\0') {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "sql"));
    }
    let before = Instant::now();
    let mut answer = match draft.kind {
        Kind::Sqlite => sqlite::run(draft, sql),
        Kind::Postgres => postgres::run(draft, password, sql),
        Kind::MySql => {
            let (draft, password, sql) = (draft.clone(), password.clone(), sql.to_string());
            within(move |tell| mysql::run(&draft, &password, &sql, tell))
        }
    }?;
    answer.took = before.elapsed();
    Ok(answer)
}

/// Runs `work` in its own thread, and waits for what it tells. The thread
/// ends by itself: every reading of the server has a limit too.
fn within<T: Send + 'static>(
    work: impl FnOnce(&mpsc::Sender<Result<T, AppError>>) + Send + 'static,
) -> Result<T, AppError> {
    let (tell, told) = mpsc::channel();
    std::thread::Builder::new()
        .name("database".into())
        .spawn(move || work(&tell))
        .map_err(AppError::internal)?;
    told.recv_timeout(CONNECT + PATIENCE).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => AppError::new(ErrorCode::Timeout),
        mpsc::RecvTimeoutError::Disconnected => unavailable("no answer"),
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_answer_is_cut() {
        let mut rows = Rows::default();
        for _ in 0..MAX_ROWS {
            assert!(rows.push(vec![None]));
        }
        assert!(!rows.answer.more);
        assert!(!rows.push(vec![None]));
        assert!(rows.answer.more && rows.answer.rows.len() == MAX_ROWS);
        let long = "é".repeat(MAX_VALUE + 5);
        assert_eq!(shown(&long).chars().count(), MAX_VALUE + 1);
    }

    #[test]
    fn bytes_that_are_not_text_are_shown_in_hexadecimal() {
        assert_eq!(from_bytes("été".as_bytes()), "été");
        assert_eq!(from_bytes(&[0xff, 0x00]), "0xff00");
        assert_eq!(from_bytes(&[0x00]), "0x00");
    }
}
