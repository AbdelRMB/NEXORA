-- +migrate Up
-- The accounts of GitLab and Bitbucket, one for each server. Their tokens
-- are never here: they are in the vault.
CREATE TABLE forge_accounts (
    host       TEXT PRIMARY KEY NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('gitlab', 'bitbucket')),
    app_id     TEXT NOT NULL,               -- the application the user created there
    login      TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;

-- +migrate Down
DROP TABLE forge_accounts;
