-- +migrate Up
-- Language guessed from a sample of the files of a project (the user's
-- choice stays in primary_language), and when it was last computed.

ALTER TABLE projects ADD COLUMN detected_language TEXT;
ALTER TABLE projects ADD COLUMN language_checked_at INTEGER;
CREATE INDEX idx_projects_language_checked ON projects (language_checked_at);

-- +migrate Down
DROP INDEX idx_projects_language_checked;
ALTER TABLE projects DROP COLUMN language_checked_at;
ALTER TABLE projects DROP COLUMN detected_language;
