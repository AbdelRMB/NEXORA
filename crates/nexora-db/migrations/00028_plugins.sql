-- +migrate Up
-- The state the user left each extension in, and what they agreed to.
CREATE TABLE plugin_configurations (
    plugin_id   TEXT PRIMARY KEY NOT NULL,
    state       TEXT NOT NULL CHECK (state IN ('enabled', 'disabled', 'failed')),
    permissions TEXT NOT NULL,              -- JSON list of the permissions given
    updated_at  INTEGER NOT NULL
) STRICT;

-- What happened to the extensions: turned on or off, permissions, errors.
CREATE TABLE plugin_events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    plugin_id  TEXT NOT NULL,
    kind       TEXT NOT NULL,
    detail     TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_plugin_events_plugin ON plugin_events (plugin_id, id);

-- +migrate Down
DROP TABLE plugin_events;
DROP TABLE plugin_configurations;
