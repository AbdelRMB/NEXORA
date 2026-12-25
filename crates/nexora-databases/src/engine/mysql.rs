//! MySQL and MariaDB.

use std::error::Error as _;
use std::io;
use std::sync::mpsc::Sender;

use mysql::prelude::Queryable as _;
use mysql::{Conn, Error, OptsBuilder, SslOpts, Value};
use nexora_core::{AppError, ErrorCode};
use nexora_secrets::Secret;

use super::{
    Answer, CONNECT, MAX_COLUMNS, MAX_ROWS, PATIENCE, Rows, from_bytes, gathered, refused, shown, unavailable,
};
use crate::model::{Column, Draft, Table};

const TABLES: &str = "SELECT c.table_schema, c.table_name, t.table_type LIKE '%VIEW%',
    c.column_name, c.column_type, c.column_key = 'PRI'
FROM information_schema.columns c
JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name
WHERE c.table_schema = DATABASE() OR (DATABASE() IS NULL
    AND c.table_schema NOT IN ('information_schema', 'mysql', 'performance_schema', 'sys'))
ORDER BY c.table_schema, c.table_name, c.ordinal_position LIMIT ";

/// Access denied: to the server, to the database, without a password.
const DENIED: [u16; 3] = [1044, 1045, 1698];
/// The transaction only reads.
const READ_ONLY: u16 = 1792;
/// The statement is right, and cannot be prepared.
const NOT_PREPARED: u16 = 1295;

/// Whether the server took too long to answer.
fn waited(e: &Error) -> bool {
    let cause = match e {
        Error::IoError(e) => Some(e),
        Error::CodecError(e) => e.source().and_then(|e| e.downcast_ref::<io::Error>()),
        _ => None,
    };
    cause.is_some_and(|e| matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock))
}

fn failed(e: &Error) -> AppError {
    match e {
        Error::MySqlError(said) if DENIED.contains(&said.code) => AppError::new(ErrorCode::DatabasePassword),
        Error::MySqlError(said) if said.code == READ_ONLY => AppError::new(ErrorCode::DatabaseReadOnly),
        Error::MySqlError(said) => refused(&said.message),
        other if waited(other) => AppError::new(ErrorCode::Timeout),
        other => unavailable(other),
    }
}

fn open(draft: &Draft, password: &Secret) -> Result<Conn, AppError> {
    // More rows than shown are not even asked for.
    let mut init = vec![format!("SET SESSION sql_select_limit = {}", MAX_ROWS + 1)];
    if !draft.writable {
        init.push("SET SESSION TRANSACTION READ ONLY".into());
    }
    let options = OptsBuilder::new()
        .ip_or_hostname(Some(&draft.host))
        .tcp_port(draft.port)
        .user(Some(&draft.user))
        .pass((!password.is_empty()).then(|| password.reveal()))
        .db_name((!draft.database.is_empty()).then_some(&draft.database))
        // The network only: never a pipe that has the name of the server.
        .prefer_socket(false)
        .tcp_connect_timeout(Some(CONNECT))
        .read_timeout(Some(PATIENCE))
        .write_timeout(Some(PATIENCE))
        .ssl_opts(draft.tls.then(SslOpts::default))
        .init(init);
    Conn::new(options).map_err(|e| failed(&e))
}

pub(super) fn tables(draft: &Draft, password: &Secret) -> Result<Vec<Table>, AppError> {
    type Row = (String, String, bool, String, String, bool);
    let mut conn = open(draft, password)?;
    let rows: Vec<Row> = conn
        .query(format!("{TABLES}{MAX_COLUMNS}"))
        .map_err(|e| failed(&e))?;
    Ok(gathered(rows.into_iter().map(
        |(schema, table, view, name, kind, key)| (schema, table, view, Some(Column { name, kind, key })),
    )))
}

fn value(value: Value) -> Option<String> {
    match value {
        Value::NULL => None,
        Value::Bytes(bytes) => Some(from_bytes(&bytes)),
        other => Some(shown(&other.as_sql(true))),
    }
}

/// Tells the answer before the rows left are read: the library reads them
/// all before it closes.
pub(super) fn run(draft: &Draft, password: &Secret, sql: &str, tell: &Sender<Result<Answer, AppError>>) {
    let mut conn = match open(draft, password) {
        Ok(conn) => conn,
        Err(e) => {
            let _ = tell.send(Err(e));
            return;
        }
    };
    // Refuses more than one statement, which the library lets through: the
    // first could undo the guard.
    match conn.prep(sql) {
        Ok(statement) => drop(conn.close(statement)),
        Err(Error::MySqlError(e)) if e.code == NOT_PREPARED => {}
        Err(e) => {
            let _ = tell.send(Err(failed(&e)));
            return;
        }
    }
    let mut result = match conn.query_iter(sql) {
        Ok(result) => result,
        Err(e) => {
            let _ = tell.send(Err(failed(&e)));
            return;
        }
    };
    let mut out = Rows::default();
    out.answer.columns = result
        .columns()
        .as_ref()
        .iter()
        .map(|c| shown(&c.name_str()))
        .collect();
    out.answer.changed = result.affected_rows();
    for row in result.by_ref() {
        match row {
            Ok(row) => {
                if !out.push(row.unwrap().into_iter().map(value).collect()) {
                    break;
                }
            }
            Err(e) => {
                let _ = tell.send(Err(failed(&e)));
                return;
            }
        }
    }
    let _ = tell.send(Ok(out.answer));
}
