-- +migrate Up
-- Key/value metadata about the database itself (creation time, app version
-- that last opened it). Domain tables arrive with their own migrations.
CREATE TABLE app_meta (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

-- +migrate Down
DROP TABLE app_meta;
