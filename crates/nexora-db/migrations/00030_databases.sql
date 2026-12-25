-- +migrate Up
-- The databases of the user. A password is never here: it is in the vault.
CREATE TABLE database_connections (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('sqlite', 'postgres', 'mysql')),
    host       TEXT NOT NULL,               -- empty for a file
    port       INTEGER NOT NULL,
    database   TEXT NOT NULL,               -- a name, or the path of a file
    username   TEXT NOT NULL,
    tls        INTEGER NOT NULL,
    writable   INTEGER NOT NULL,            -- 0: queries only read
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- +migrate Down
DROP TABLE database_connections;
