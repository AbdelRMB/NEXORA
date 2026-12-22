-- +migrate Up
-- Conventions: identifiers are TEXT UUIDv7, dates are INTEGER milliseconds
-- since the epoch (UTC), booleans are INTEGER 0/1. No column ever holds a
-- secret. Discovery columns of projects arrive with the discovery tables.

CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE projects (
    id                TEXT PRIMARY KEY NOT NULL,
    name              TEXT NOT NULL,
    display_name      TEXT,
    path              TEXT NOT NULL,
    path_key          TEXT NOT NULL UNIQUE,
    description       TEXT,
    primary_language  TEXT,
    source            TEXT NOT NULL CHECK (source IN ('discovered', 'manual')),
    status            TEXT NOT NULL DEFAULT 'active'
                      CHECK (status IN ('active', 'missing', 'volume_unavailable', 'archived', 'hidden')),
    is_favorite       INTEGER NOT NULL DEFAULT 0 CHECK (is_favorite IN (0, 1)),
    is_git            INTEGER NOT NULL DEFAULT 0 CHECK (is_git IN (0, 1)),
    parent_project_id TEXT REFERENCES projects (id) ON DELETE SET NULL,
    editor_override   TEXT,
    color             TEXT,
    icon              TEXT,
    last_opened_at    INTEGER,
    last_modified_at  INTEGER,
    last_seen_at      INTEGER,
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_projects_status ON projects (status);
CREATE INDEX idx_projects_favorite ON projects (is_favorite) WHERE is_favorite = 1;
CREATE INDEX idx_projects_opened ON projects (last_opened_at DESC);
CREATE INDEX idx_projects_parent ON projects (parent_project_id);

CREATE TABLE project_technologies (
    project_id  TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    technology  TEXT NOT NULL,
    source_file TEXT,
    confidence  REAL NOT NULL DEFAULT 1.0,
    PRIMARY KEY (project_id, technology)
) STRICT;

CREATE TABLE tags (
    id    TEXT PRIMARY KEY NOT NULL,
    name  TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color TEXT
) STRICT;

CREATE TABLE project_tags (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, tag_id)
) STRICT;
CREATE INDEX idx_project_tags_tag ON project_tags (tag_id);

CREATE TABLE recent_activity (
    id            TEXT PRIMARY KEY NOT NULL,
    kind          TEXT NOT NULL,
    project_id    TEXT REFERENCES projects (id) ON DELETE CASCADE,
    entity_type   TEXT,
    entity_id     TEXT,
    summary       TEXT NOT NULL,
    metadata_json TEXT,
    occurred_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_activity_time ON recent_activity (occurred_at DESC);
CREATE INDEX idx_activity_project ON recent_activity (project_id, occurred_at DESC);

-- +migrate Down
DROP TABLE recent_activity;
DROP TABLE project_tags;
DROP TABLE tags;
DROP TABLE project_technologies;
DROP TABLE projects;
DROP TABLE settings;
