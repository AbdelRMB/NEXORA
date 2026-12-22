-- +migrate Up
-- Tools found on the computer (cache) and environment variables of projects.

CREATE TABLE environment_tools (
    tool_id    TEXT PRIMARY KEY NOT NULL,
    data_json  TEXT NOT NULL,
    path_hash  TEXT NOT NULL,
    checked_at INTEGER NOT NULL
) STRICT;

CREATE TABLE project_env_profiles (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    UNIQUE (project_id, name)
) STRICT;

CREATE TABLE project_env_vars (
    profile_id TEXT NOT NULL REFERENCES project_env_profiles (id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    value      TEXT NOT NULL DEFAULT '',
    secret_ref TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, key)
) STRICT;

-- +migrate Down
DROP TABLE project_env_vars;
DROP TABLE project_env_profiles;
DROP TABLE environment_tools;
