-- +migrate Up
-- The favourite files of a project, by their path in it.

CREATE TABLE file_favorites (
    project_id    TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    relative_path TEXT NOT NULL,
    created_at    INTEGER NOT NULL,
    PRIMARY KEY (project_id, relative_path)
) STRICT;

-- +migrate Down
DROP TABLE file_favorites;
