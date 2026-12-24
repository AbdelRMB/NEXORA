-- +migrate Up
-- What a task is linked to: a note, a commit, an issue or a pull request.

CREATE TABLE task_links (
    task_id     TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL CHECK (kind IN ('note', 'commit', 'issue', 'pull')),
    reference   TEXT NOT NULL, -- identifier of the note, hash of the commit, page of the issue
    note_id     TEXT REFERENCES notes (id) ON DELETE CASCADE, -- of a note only
    project_id  TEXT REFERENCES projects (id) ON DELETE SET NULL,
    title       TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    PRIMARY KEY (task_id, kind, reference)
) STRICT;
CREATE INDEX idx_task_links_reference ON task_links (kind, reference);
CREATE INDEX idx_task_links_note ON task_links (note_id) WHERE note_id IS NOT NULL;
CREATE INDEX idx_task_links_project ON task_links (project_id) WHERE project_id IS NOT NULL;

-- +migrate Down
DROP TABLE task_links;
