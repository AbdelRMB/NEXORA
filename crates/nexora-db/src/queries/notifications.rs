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
    pub description_key: String,
    pub description_params_json: String,
}

const INSERT_NOTIFICATION: &str = r"
INSERT INTO notifications (id, category, severity, message_key, params_json, source, target, count, created_at,
    description_key, description_params_json)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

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
        arg.created_at,
        arg.description_key,
        arg.description_params_json
    ])?;
    Ok(())
}

/// A notification kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationRow {
    pub id: String,
    pub category: String,
    pub severity: String,
    pub message_key: String,
    pub params_json: String,
    pub description_key: String,
    pub description_params_json: String,
    pub target: String,
    pub count: i64,
    pub is_read: bool,
    pub created_at: i64,
}

const LIST_NOTIFICATIONS: &str = r"
SELECT id, category, severity, message_key, params_json, description_key, description_params_json,
    target, count, is_read, created_at
FROM notifications
WHERE (?1 = '' OR category = ?1) AND (?2 = 0 OR is_read = 0)
ORDER BY created_at DESC, id DESC
LIMIT ?3";

/// `ListNotifications` (`:many`): the last ones first, of a category (empty:
/// all), only those not read with `unread`.
///
/// # Errors
///
/// SQLite errors.
pub fn list_notifications(
    conn: &Connection,
    category: &str,
    unread: bool,
    limit: i64,
) -> rusqlite::Result<Vec<NotificationRow>> {
    let mut stmt = conn.prepare_cached(LIST_NOTIFICATIONS)?;
    let rows = stmt.query_map(rusqlite::params![category, unread, limit], |r| {
        Ok(NotificationRow {
            id: r.get(0)?,
            category: r.get(1)?,
            severity: r.get(2)?,
            message_key: r.get(3)?,
            params_json: r.get(4)?,
            description_key: r.get(5)?,
            description_params_json: r.get(6)?,
            target: r.get(7)?,
            count: r.get(8)?,
            is_read: r.get(9)?,
            created_at: r.get(10)?,
        })
    })?;
    rows.collect()
}

const COUNT_UNREAD_NOTIFICATIONS: &str = r"SELECT COUNT(*) FROM notifications WHERE is_read = 0";

/// `CountUnreadNotifications` (`:one`).
///
/// # Errors
///
/// SQLite errors.
pub fn count_unread_notifications(conn: &Connection) -> rusqlite::Result<i64> {
    let mut stmt = conn.prepare_cached(COUNT_UNREAD_NOTIFICATIONS)?;
    stmt.query_row([], |r| r.get(0))
}

const SET_NOTIFICATION_READ: &str = r"UPDATE notifications SET is_read = ?2 WHERE id = ?1";

/// `SetNotificationRead` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn set_notification_read(conn: &Connection, id: &str, read: bool) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(SET_NOTIFICATION_READ)?;
    stmt.execute(rusqlite::params![id, read])
}

const READ_NOTIFICATIONS: &str =
    r"UPDATE notifications SET is_read = 1 WHERE is_read = 0 AND (?1 = '' OR category = ?1)";

/// `ReadNotifications` (`:execrows`): all those of a category (empty: all).
///
/// # Errors
///
/// SQLite errors.
pub fn read_notifications(conn: &Connection, category: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(READ_NOTIFICATIONS)?;
    stmt.execute(rusqlite::params![category])
}

const DELETE_NOTIFICATION: &str = r"DELETE FROM notifications WHERE id = ?";

/// `DeleteNotification` (`:execrows`).
///
/// # Errors
///
/// SQLite errors.
pub fn delete_notification(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(DELETE_NOTIFICATION)?;
    stmt.execute(rusqlite::params![id])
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
    ("ListNotifications", LIST_NOTIFICATIONS),
    ("CountUnreadNotifications", COUNT_UNREAD_NOTIFICATIONS),
    ("SetNotificationRead", SET_NOTIFICATION_READ),
    ("ReadNotifications", READ_NOTIFICATIONS),
    ("DeleteNotification", DELETE_NOTIFICATION),
    ("CountNotifications", COUNT_NOTIFICATIONS),
    ("PurgeNotifications", PURGE_NOTIFICATIONS),
    ("DeleteNotifications", DELETE_NOTIFICATIONS),
];
