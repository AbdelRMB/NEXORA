-- +migrate Up
-- The HTTP requests of a project. A secret is never here: it is a variable
-- of a profile, kept in the vault.
CREATE TABLE http_requests (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    folder     TEXT NOT NULL,
    name       TEXT NOT NULL,
    method     TEXT NOT NULL,
    url        TEXT NOT NULL,
    headers    TEXT NOT NULL,               -- one a line, `Name: value`
    body       TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_http_requests_project ON http_requests (project_id, folder);

-- +migrate Down
DROP TABLE http_requests;
