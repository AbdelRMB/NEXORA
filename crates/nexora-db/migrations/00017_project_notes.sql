-- +migrate Up
-- The short notes of a project become a note of this project: notes have
-- only one place.

INSERT INTO notes (id, project_id, title, title_key, body, is_pinned, created_at, updated_at)
SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2)
           || '-a' || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))),
       id, COALESCE(NULLIF(display_name, ''), name), lower(COALESCE(NULLIF(display_name, ''), name)),
       short_notes, 1, updated_at, updated_at
FROM projects WHERE trim(COALESCE(short_notes, '')) <> '';

ALTER TABLE projects DROP COLUMN short_notes;

-- +migrate Down
ALTER TABLE projects ADD COLUMN short_notes TEXT;
