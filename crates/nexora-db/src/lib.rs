//! SQLite connections, goose-compatible migrations, typed queries and backups.
//!
//! One write connection (SQLite serialises writes anyway; this avoids
//! `SQLITE_BUSY` between our own threads) and several read-only ones. A
//! write transaction takes the lock when it starts (`BEGIN IMMEDIATE`), so it
//! never fails half-way, and is rolled back on error or panic.

pub mod backups;
mod error;
pub mod migrate;
pub mod queries;

pub use error::{DbResultExt, err};
pub use rusqlite::{Connection, Transaction};

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use rusqlite::{OpenFlags, TransactionBehavior};

/// How long a statement waits for a lock held by another process.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// Page cache of the write connection, in KiB (negative pragma value).
const WRITE_CACHE_KIB: i64 = 8192;
/// Page cache of each read connection, in KiB.
const READ_CACHE_KIB: i64 = 2048;
/// Prepared statements kept per connection (the application has about 120).
const STATEMENT_CACHE: usize = 64;

/// The application database.
pub struct Db {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Readers>,
    returned: Condvar,
}

struct Readers {
    idle: Vec<Connection>,
    open: usize,
    max: usize,
}

/// A read connection, given back to the pool even if its user panics.
struct Lease<'a> {
    db: &'a Db,
    conn: Option<Connection>,
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            self.db.lock_readers().idle.push(conn);
            self.db.returned.notify_one();
        }
    }
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

fn configure(conn: &Connection, cache_kib: i64, read_only: bool) -> rusqlite::Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "cache_size", -cache_kib)?;
    if read_only {
        conn.pragma_update(None, "query_only", true)?;
    } else {
        // Persistent: stored in the file.
        conn.pragma_update(None, "journal_mode", "WAL")?;
    }
    Ok(())
}

impl Db {
    /// Opens, and creates if needed, the database at `path`.
    ///
    /// # Errors
    ///
    /// `DB_UNAVAILABLE`, `DB_CORRUPTED` or `DB_BUSY` (see [`err`]).
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let writer = Connection::open(path).map_err(err)?;
        configure(&writer, WRITE_CACHE_KIB, false).map_err(err)?;
        let max = std::thread::available_parallelism().map_or(4, |n| n.get().max(4));
        Ok(Self {
            path: path.to_path_buf(),
            writer: Mutex::new(writer),
            readers: Mutex::new(Readers {
                idle: Vec::new(),
                open: 0,
                max,
            }),
            returned: Condvar::new(),
        })
    }

    /// The database file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn open_reader(&self) -> Result<Connection, AppError> {
        let flags =
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
        let conn = Connection::open_with_flags(&self.path, flags).map_err(err)?;
        configure(&conn, READ_CACHE_KIB, true).map_err(err)?;
        Ok(conn)
    }

    fn lock_readers(&self) -> MutexGuard<'_, Readers> {
        self.readers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f` on a read-only connection; connections are opened on demand,
    /// at most one per processor (at least 4).
    ///
    /// # Errors
    ///
    /// The error of `f`, or of opening a connection.
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T, AppError>) -> Result<T, AppError> {
        let conn = {
            let mut readers = self.lock_readers();
            loop {
                if let Some(conn) = readers.idle.pop() {
                    break conn;
                }
                if readers.open < readers.max {
                    readers.open += 1;
                    drop(readers);
                    match self.open_reader() {
                        Ok(conn) => break conn,
                        Err(e) => {
                            self.lock_readers().open -= 1;
                            return Err(e);
                        }
                    }
                }
                readers = self
                    .returned
                    .wait(readers)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let lease = Lease {
            db: self,
            conn: Some(conn),
        };
        let conn = lease
            .conn
            .as_ref()
            .ok_or_else(|| AppError::new(ErrorCode::DbUnavailable))?;
        f(conn)
    }

    /// Runs `f` in a write transaction: committed if `f` succeeds, rolled
    /// back if it fails or panics.
    ///
    /// # Errors
    ///
    /// The error of `f`, or of the transaction.
    pub fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T, AppError>) -> Result<T, AppError> {
        let mut conn = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        // Dropped without commit (error or panic): rolled back.
        let value = f(&tx)?;
        tx.commit().map_err(err)?;
        Ok(value)
    }

    /// Runs `f` on the write connection outside any transaction (migrations,
    /// `VACUUM INTO`).
    ///
    /// # Errors
    ///
    /// The error of `f`.
    pub fn with_writer<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        f(&mut self.writer.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests;
