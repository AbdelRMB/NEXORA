//! SQLite errors as application error codes.

use nexora_core::{AppError, ErrorCode};
use rusqlite::ErrorCode as Sqlite;

/// Converts a database error: `NOT_FOUND` for a missing row, `DB_BUSY` when
/// the database stayed locked, `DB_CORRUPTED` for a damaged file,
/// `DISK_FULL`, `DB_UNAVAILABLE` when it cannot be read or written, `CONFLICT` for a
/// constraint; `INTERNAL` otherwise. The SQLite message is kept as the cause,
/// for the logs only.
#[must_use]
#[allow(clippy::needless_pass_by_value, reason = "used as map_err(err)")]
pub fn err(e: rusqlite::Error) -> AppError {
    let code = match &e {
        rusqlite::Error::QueryReturnedNoRows => ErrorCode::NotFound,
        rusqlite::Error::SqliteFailure(f, _) => match f.code {
            Sqlite::DatabaseBusy | Sqlite::DatabaseLocked => ErrorCode::DbBusy,
            Sqlite::DatabaseCorrupt | Sqlite::NotADatabase => ErrorCode::DbCorrupted,
            Sqlite::DiskFull => ErrorCode::DiskFull,
            Sqlite::CannotOpen | Sqlite::PermissionDenied | Sqlite::ReadOnly | Sqlite::SystemIoFailure => {
                ErrorCode::DbUnavailable
            }
            Sqlite::ConstraintViolation => ErrorCode::Conflict,
            _ => ErrorCode::Internal,
        },
        _ => ErrorCode::Internal,
    };
    AppError::new(code).with_cause(e)
}

/// `.db()?` on the result of a query converts its error with [`err`].
pub trait DbResultExt<T> {
    /// The value, or the converted error.
    ///
    /// # Errors
    ///
    /// The error of [`err`].
    fn db(self) -> Result<T, AppError>;
}

impl<T> DbResultExt<T> for rusqlite::Result<T> {
    fn db(self) -> Result<T, AppError> {
        self.map_err(err)
    }
}
