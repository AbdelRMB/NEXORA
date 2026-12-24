-- +migrate Up
-- A moved repository keeps the first line of its reflog: its hash finds the
-- project again in its new folder.
ALTER TABLE git_repositories ADD COLUMN origin_hash TEXT;

-- Pairs the user said are two different projects.
CREATE TABLE project_move_refusals (
    missing_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    found_id   TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    PRIMARY KEY (missing_id, found_id)
) STRICT;

-- +migrate Down
DROP TABLE project_move_refusals;
ALTER TABLE git_repositories DROP COLUMN origin_hash;
