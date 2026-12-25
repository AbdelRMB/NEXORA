//! SQLite files.

use std::sync::mpsc;

use nexora_core::{AppError, ErrorCode};
use rusqlite::config::DbConfig;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use super::{Answer, MAX_COLUMNS, PATIENCE, Rows, from_bytes, gathered, refused, shown, unavailable};
use crate::model::{Column, Draft, Table};

const TABLES: &str = "SELECT s.name, s.type = 'view', c.name, c.type, c.pk > 0
FROM sqlite_schema s LEFT JOIN pragma_table_xinfo(s.name) c
WHERE s.type IN ('table', 'view') AND s.name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
ORDER BY s.name COLLATE NOCASE, s.name, c.cid LIMIT ?";

fn failed(e: &rusqlite::Error) -> AppError {
    use rusqlite::ffi::ErrorCode as Code;
    match e.sqlite_error_code() {
        Some(Code::OperationInterrupted) => AppError::new(ErrorCode::Timeout),
        Some(Code::CannotOpen) => unavailable(e),
        // Without the query, which is on the screen already.
        _ => match e {
            rusqlite::Error::SqlInputError { msg, .. } => refused(msg),
            _ => refused(&e.to_string()),
        },
    }
}

/// Opens the file and gives it to `ask`, stopped when it takes too long.
fn open<T>(
    draft: &Draft,
    ask: impl FnOnce(&Connection) -> Result<T, rusqlite::Error>,
) -> Result<T, AppError> {
    let access = if draft.writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let conn = Connection::open_with_flags(&draft.database, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(|e| failed(&e))?;
    // The schema of a file from elsewhere calls nothing dangerous.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
        .and_then(|_| conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true))
        .map_err(|e| failed(&e))?;
    let handle = conn.get_interrupt_handle();
    let (done, waited) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            if waited.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
                handle.interrupt();
            }
        });
        let answer = ask(&conn).map_err(|e| failed(&e));
        drop(done);
        answer
    })
}

pub(super) fn tables(draft: &Draft) -> Result<Vec<Table>, AppError> {
    open(draft, |conn| {
        let mut stmt = conn.prepare(TABLES)?;
        let columns = stmt.query_map([i64::try_from(MAX_COLUMNS).unwrap_or(i64::MAX)], |r| {
            let column = match r.get::<_, Option<String>>(2)? {
                Some(name) => Some(Column {
                    name,
                    kind: r.get(3)?,
                    key: r.get(4)?,
                }),
                None => None,
            };
            Ok((String::new(), r.get(0)?, r.get(1)?, column))
        })?;
        Ok(gathered(columns.collect::<Result<Vec<_>, _>>()?))
    })
}

fn value(value: ValueRef<'_>) -> Option<String> {
    match value {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i.to_string()),
        ValueRef::Real(f) => Some(f.to_string()),
        ValueRef::Text(t) => Some(shown(&String::from_utf8_lossy(t))),
        ValueRef::Blob(b) => Some(from_bytes(b)),
    }
}

pub(super) fn run(draft: &Draft, sql: &str) -> Result<Answer, AppError> {
    let writable = draft.writable;
    let answer = open(draft, |conn| {
        let mut stmt = conn.prepare(sql)?;
        // `VACUUM INTO` writes a file, even from one only read.
        if !writable && !stmt.readonly() {
            return Ok(None);
        }
        if stmt.column_count() == 0 {
            let changed = stmt.execute([])?;
            return Ok(Some(Answer {
                changed: changed as u64,
                ..Answer::default()
            }));
        }
        let mut out = Rows::default();
        out.answer.columns = stmt.column_names().map(shown).collect();
        let count = out.answer.columns.len();
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let values = (0..count).map(|i| row.get_ref(i).map(value));
            if !out.push(values.collect::<Result<_, _>>()?) {
                break;
            }
        }
        Ok(Some(out.answer))
    })?;
    answer.ok_or_else(|| AppError::new(ErrorCode::DatabaseReadOnly))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, tests::draft};

    fn file() -> (Draft, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shop.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT, photo BLOB);
                 INSERT INTO users VALUES (1, 'Ada', x'ff'), (2, NULL, NULL);
                 CREATE VIEW named AS SELECT name FROM users WHERE name IS NOT NULL;",
            )
            .unwrap();
        let mut d = draft(Kind::Sqlite);
        d.database = path.to_string_lossy().into_owned();
        (d.checked().unwrap(), dir)
    }

    #[test]
    fn tables_and_rows_are_read() {
        let (d, _dir) = file();
        let list = tables(&d).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].view && list[0].name == "named");
        let users = &list[1];
        assert!(users.columns[0].key && users.columns[1].kind == "TEXT");
        let answer = run(&d, &users.select(d.kind)).unwrap();
        assert_eq!(answer.columns, ["id", "name", "photo"]);
        let ada = ["1", "Ada", "0xff"].map(|v| Some(v.to_string()));
        assert_eq!(answer.rows, [ada.to_vec(), vec![Some("2".into()), None, None]]);
        assert!(!answer.more);
    }

    #[test]
    fn a_file_is_only_changed_when_it_may_be() {
        let (mut d, dir) = file();
        let copy = dir.path().join("copy.db");
        for sql in [
            "DELETE FROM users".to_string(),
            "DROP TABLE users".to_string(),
            format!("VACUUM INTO '{}'", copy.display()),
        ] {
            let e = run(&d, &sql).unwrap_err();
            assert_eq!(e.code(), ErrorCode::DatabaseReadOnly, "{sql}");
        }
        assert!(!copy.exists());
        d.writable = true;
        assert_eq!(run(&d, "DELETE FROM users WHERE id = 1").unwrap().changed, 1);
        // One statement at a time.
        let two = run(&d, "DELETE FROM users; DROP TABLE users").unwrap_err();
        assert_eq!(two.code(), ErrorCode::DatabaseRefused);
        assert_eq!(run(&d, "SELECT 1 FROM users").unwrap().rows.len(), 1);
    }

    #[test]
    fn a_long_answer_ends_and_a_mistake_is_explained() {
        let (d, _dir) = file();
        let endless = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n";
        let answer = run(&d, endless).unwrap();
        assert!(answer.more && answer.rows.len() == super::super::MAX_ROWS);
        let e = run(&d, "SELEC 1").unwrap_err();
        assert!(format!("{:?}", e.params()).contains("SELEC"));
    }

    #[test]
    fn a_file_that_is_not_a_database_is_refused() {
        let (mut d, dir) = file();
        let path = dir.path().join("text.db");
        std::fs::write(&path, "not a database, only a text long enough".repeat(50)).unwrap();
        d.database = path.to_string_lossy().into_owned();
        assert_eq!(tables(&d).unwrap_err().code(), ErrorCode::DatabaseRefused);
        d.database = dir.path().join("none.db").to_string_lossy().into_owned();
        assert_eq!(tables(&d).unwrap_err().code(), ErrorCode::DatabaseUnavailable);
    }
}
