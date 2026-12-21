-- +migrate Up
-- Pieces of code to use again: a language, a category, tags and, if wanted,
-- a project.

CREATE TABLE snippet_categories (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE snippets (
    id           TEXT PRIMARY KEY NOT NULL,
    project_id   TEXT REFERENCES projects (id) ON DELETE SET NULL,
    category_id  TEXT REFERENCES snippet_categories (id) ON DELETE SET NULL,
    title        TEXT NOT NULL,
    language     TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    code         TEXT NOT NULL,
    is_favorite  INTEGER NOT NULL DEFAULT 0 CHECK (is_favorite IN (0, 1)),
    use_count    INTEGER NOT NULL DEFAULT 0, -- how many times it was copied
    used_at      INTEGER,                    -- the last time
    created_at   INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_snippets_project ON snippets (project_id);
CREATE INDEX idx_snippets_category ON snippets (category_id);

CREATE TABLE snippet_tags (
    snippet_id TEXT NOT NULL REFERENCES snippets (id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (snippet_id, tag_id)
) STRICT;
CREATE INDEX idx_snippet_tags_tag ON snippet_tags (tag_id);

-- +migrate Down
DROP TABLE snippet_tags;
DROP TABLE snippets;
DROP TABLE snippet_categories;
