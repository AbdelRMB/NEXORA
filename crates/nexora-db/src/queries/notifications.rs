//! Queries of the `notifications` domain.

use rusqlite::Connection;

/// Parameters of [`insert_notification`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InsertNotificationParams {
    pub id: String,
    pub category: String,
    pub severity: String,
    pub message_key: String,
    pub params_json: String,
    pub source: String,
    pub target: String,
    pub count: i64,
    pub created_at: i64,
}

const INSERT_NOTIFICATION: &str = r"
INSERT INTO notifications (id, category, severity, message_key, params_json, source, target, count, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// `InsertNotification` (`:exec`).
///
/// # Errors
///
/// SQLite errors.
pub fn insert_notification(conn: &Connection, arg: &InsertNotificationParams) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(INSERT_NOTIFICATION)?;
    stmt.execute(rusqlite::params![
        arg.id,
        arg.category,
        arg.severity,
        arg.message_key,
        arg.params_json,
        arg.source,
        arg.target,
        arg.count,
        arg.created_at
    ])?;
    Ok(())
}

const COUNT_NOTIFICATIONS: &str = r"SELECT COUNT(*) FROM notifications";

/// `CountNotifications` (`:one`).
///
/// # Errors
///
/// SQLite errors.
pub fn count_notifications(conn: &Connection) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(COUNT_NOTIFICATIONS)?;
    stmt.query_row([], |r| r.get(0))
}

const PURGE_NOTIFICATIONS: &str = r"DELETE FROM notifications WHERE created_at < ?";

/// `PurgeNotifications` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn purge_notifications(conn: &Connection, created_at: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(PURGE_NOTIFICATIONS)?;
    stmt.execute(rusqlite::params![created_at])
}

const DELETE_NOTIFICATIONS: &str = r"DELETE FROM notifications";

/// `DeleteNotifications` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_notifications(conn: &Connection) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_NOTIFICATIONS)?;
    stmt.execute([])
}

/// Every query of the file, for the test that prepares them.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("InsertNotification", INSERT_NOTIFICATION),
    ("CountNotifications", COUNT_NOTIFICATIONS),
    ("PurgeNotifications", PURGE_NOTIFICATIONS),
    ("DeleteNotifications", DELETE_NOTIFICATIONS),
];
