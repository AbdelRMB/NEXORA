-- +migrate Up
-- The extensions the user added: their signed files, as they were given.
CREATE TABLE plugin_packages (
    plugin_id    TEXT PRIMARY KEY NOT NULL,
    file         BLOB NOT NULL,
    installed_at INTEGER NOT NULL
) STRICT;

-- What these extensions keep.
CREATE TABLE plugin_storage (
    plugin_id TEXT NOT NULL,
    key       TEXT NOT NULL,
    value     TEXT NOT NULL,
    PRIMARY KEY (plugin_id, key)
) STRICT, WITHOUT ROWID;

-- +migrate Down
DROP TABLE plugin_storage;
DROP TABLE plugin_packages;
