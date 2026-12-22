-- +migrate Up
-- Workspaces: a filter and a context over the projects, never a copy.

CREATE TABLE workspaces (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    icon        TEXT NOT NULL DEFAULT '',
    color       TEXT NOT NULL DEFAULT '',
    position    INTEGER NOT NULL DEFAULT 0,
    rules_json  TEXT NOT NULL DEFAULT '{}',
    layout_json TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE workspace_projects (
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id   TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (workspace_id, project_id)
) STRICT;

ALTER TABLE tasks ADD COLUMN workspace_id TEXT REFERENCES workspaces (id) ON DELETE SET NULL;
ALTER TABLE notes ADD COLUMN workspace_id TEXT REFERENCES workspaces (id) ON DELETE SET NULL;
ALTER TABLE terminal_sessions ADD COLUMN workspace_id TEXT REFERENCES workspaces (id) ON DELETE SET NULL;
ALTER TABLE saved_commands ADD COLUMN workspace_id TEXT REFERENCES workspaces (id) ON DELETE SET NULL;

-- +migrate Down
ALTER TABLE saved_commands DROP COLUMN workspace_id;
ALTER TABLE terminal_sessions DROP COLUMN workspace_id;
ALTER TABLE notes DROP COLUMN workspace_id;
ALTER TABLE tasks DROP COLUMN workspace_id;
DROP TABLE workspace_projects;
DROP TABLE workspaces;
