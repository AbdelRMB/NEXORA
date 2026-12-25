//! PostgreSQL.

use std::error::Error as _;
use std::future::Future;
use std::pin::pin;

use futures::StreamExt as _;
use nexora_core::{AppError, ErrorCode};
use nexora_secrets::Secret;
use postgres_native_tls::MakeTlsConnector;
use tokio_postgres::config::SslMode;
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, Config, Error, NoTls, SimpleQueryMessage};

use super::{Answer, CONNECT, MAX_COLUMNS, PATIENCE, Rows, gathered, refused, shown, unavailable};
use crate::model::{Column, Draft, Table};

const TABLES: &str = "SELECT n.nspname, c.relname, c.relkind IN ('v', 'm'), a.attname,
    pg_catalog.format_type(a.atttypid, a.atttypmod),
    COALESCE(a.attnum = ANY (i.indkey), false)
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
LEFT JOIN pg_catalog.pg_index i ON i.indrelid = c.oid AND i.indisprimary
WHERE c.relkind IN ('r', 'p', 'f', 'v', 'm') AND n.nspname <> 'information_schema'
    AND n.nspname !~ '^pg_'
ORDER BY n.nspname, c.relname, a.attnum LIMIT ";

fn failed(e: &Error) -> AppError {
    let Some(said) = e.as_db_error() else {
        // The library says so by itself when the server asks for one.
        let cause = e.source().map_or_default(ToString::to_string);
        return if cause == "password missing" {
            AppError::new(ErrorCode::DatabasePassword)
        } else {
            unavailable(format!("{e}: {cause}"))
        };
    };
    match said.code() {
        code if *code == SqlState::INVALID_PASSWORD
            || *code == SqlState::INVALID_AUTHORIZATION_SPECIFICATION =>
        {
            AppError::new(ErrorCode::DatabasePassword)
        }
        code if *code == SqlState::QUERY_CANCELED => AppError::new(ErrorCode::Timeout),
        code if *code == SqlState::READ_ONLY_SQL_TRANSACTION => AppError::new(ErrorCode::DatabaseReadOnly),
        _ => refused(said.message()),
    }
}

/// Connects, asks, and closes.
fn with<T, F: Future<Output = Result<T, Error>>>(
    draft: &Draft,
    password: &Secret,
    ask: impl FnOnce(Client) -> F,
) -> Result<T, AppError> {
    let mut config = Config::new();
    config
        .host(&draft.host)
        .port(draft.port)
        .user(&draft.user)
        .application_name("NEXORA")
        .connect_timeout(CONNECT)
        .ssl_mode(if draft.tls {
            SslMode::Require
        } else {
            SslMode::Disable
        });
    if !draft.database.is_empty() {
        config.dbname(&draft.database);
    }
    if !password.is_empty() {
        config.password(password.reveal());
    }
    let guard = if draft.writable { "off" } else { "on" };
    let settings = format!(
        "SET default_transaction_read_only = {guard}; SET statement_timeout = {}",
        PATIENCE.as_millis()
    );
    let tls = native_tls::TlsConnector::new().map_err(unavailable)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(AppError::internal)?;
    let answer = runtime.block_on(async {
        tokio::time::timeout(CONNECT + PATIENCE, async {
            let client = if draft.tls {
                let (client, connection) = config.connect(MakeTlsConnector::new(tls)).await?;
                tokio::spawn(connection);
                client
            } else {
                let (client, connection) = config.connect(NoTls).await?;
                tokio::spawn(connection);
                client
            };
            client.batch_execute(&settings).await?;
            ask(client).await
        })
        .await
    });
    // What the server still sends is not waited for.
    runtime.shutdown_background();
    match answer {
        Ok(answer) => answer.map_err(|e| failed(&e)),
        Err(_) => Err(AppError::new(ErrorCode::Timeout)),
    }
}

pub(super) fn tables(draft: &Draft, password: &Secret) -> Result<Vec<Table>, AppError> {
    let rows = with(draft, password, |client| async move {
        client.query(&format!("{TABLES}{MAX_COLUMNS}"), &[]).await
    })?;
    let columns = rows.iter().map(|r| {
        let column = match r.try_get::<_, Option<String>>(3)? {
            Some(name) => Some(Column {
                name,
                kind: r.try_get(4)?,
                key: r.try_get(5)?,
            }),
            None => None,
        };
        Ok((r.try_get(0)?, r.try_get(1)?, r.try_get(2)?, column))
    });
    let columns = columns
        .collect::<Result<Vec<_>, Error>>()
        .map_err(|e| failed(&e))?;
    Ok(gathered(columns))
}

pub(super) fn run(draft: &Draft, password: &Secret, sql: &str) -> Result<Answer, AppError> {
    let sql = sql.to_string();
    with(draft, password, |client| async move {
        // Refuses more than one statement: the second could undo the guard.
        client.prepare(&sql).await?;
        // The server writes every value as text by itself.
        let mut messages = pin!(client.simple_query_raw(&sql).await?);
        let mut out = Rows::default();
        while let Some(message) = messages.next().await {
            match message? {
                SimpleQueryMessage::RowDescription(columns) => {
                    out.answer.columns = columns.iter().map(|c| shown(c.name())).collect();
                }
                SimpleQueryMessage::Row(row) => {
                    if !out.push((0..row.len()).map(|i| row.get(i).map(shown)).collect()) {
                        break;
                    }
                }
                SimpleQueryMessage::CommandComplete(changed) => out.answer.changed = changed,
                _ => {}
            }
        }
        Ok(out.answer)
    })
}
