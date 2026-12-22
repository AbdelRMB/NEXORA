-- +migrate Up
-- Monorepos: the tool declaring the workspace and its internal modules
-- (folders relative to the project).

ALTER TABLE projects ADD COLUMN workspace_kind TEXT;

CREATE TABLE project_modules (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    path       TEXT NOT NULL,
    PRIMARY KEY (project_id, path)
) STRICT;

-- +migrate Down
DROP TABLE project_modules;
ALTER TABLE projects DROP COLUMN workspace_kind;
