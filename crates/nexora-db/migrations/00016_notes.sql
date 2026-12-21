-- +migrate Up
-- Notes in Markdown: global or of a project, in folders, with tags, a trash,
-- revisions and links between them. A link keeps the title it was written
-- with: it is resolved when read, so that creating, renaming or deleting a
-- note never leaves a stale target.

CREATE TABLE note_folders (
    id         TEXT PRIMARY KEY NOT NULL,
    parent_id  TEXT REFERENCES note_folders (id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_note_folders_parent ON note_folders (parent_id);

CREATE TABLE notes (
    id          TEXT PRIMARY KEY NOT NULL,
    project_id  TEXT REFERENCES projects (id) ON DELETE SET NULL,
    folder_id   TEXT REFERENCES note_folders (id) ON DELETE SET NULL,
    title       TEXT NOT NULL,
    title_key   TEXT NOT NULL,              -- title in lower case, what links look for
    body        TEXT NOT NULL DEFAULT '',   -- Markdown
    version     INTEGER NOT NULL DEFAULT 1, -- grows with each change of the text
    is_favorite INTEGER NOT NULL DEFAULT 0 CHECK (is_favorite IN (0, 1)),
    is_pinned   INTEGER NOT NULL DEFAULT 0 CHECK (is_pinned IN (0, 1)),
    deleted_at  INTEGER,                    -- in the trash
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_notes_project ON notes (project_id);
CREATE INDEX idx_notes_folder ON notes (folder_id);
CREATE INDEX idx_notes_title ON notes (title_key);

CREATE TABLE note_tags (
    note_id TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, tag_id)
) STRICT;
CREATE INDEX idx_note_tags_tag ON note_tags (tag_id);

CREATE TABLE note_revisions (
    id         TEXT PRIMARY KEY NOT NULL,
    note_id    TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_note_revisions_note ON note_revisions (note_id, created_at DESC);

CREATE TABLE note_links (
    source_id    TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
    target_key   TEXT NOT NULL, -- title in lower case
    target_title TEXT NOT NULL, -- as written
    PRIMARY KEY (source_id, target_key)
) STRICT;
CREATE INDEX idx_note_links_target ON note_links (target_key);

-- +migrate Down
DROP TABLE note_links;
DROP TABLE note_revisions;
DROP TABLE note_tags;
DROP TABLE notes;
DROP TABLE note_folders;
