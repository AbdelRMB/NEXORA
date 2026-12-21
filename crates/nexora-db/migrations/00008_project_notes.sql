-- +migrate Up
-- Short notes of a project, written by the user (shown on its overview).

ALTER TABLE projects ADD COLUMN short_notes TEXT;

-- +migrate Down
ALTER TABLE projects DROP COLUMN short_notes;
