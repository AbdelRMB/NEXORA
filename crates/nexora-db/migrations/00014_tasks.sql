-- +migrate Up
-- Tasks: global or of a project, one level of subtasks, recurrence, trash
-- and history. Dates of tasks are calendar days (days since 1970-01-01):
-- they do not move with the time zone nor with daylight saving.

CREATE TABLE tasks (
    id            TEXT PRIMARY KEY NOT NULL,
    project_id    TEXT REFERENCES projects (id) ON DELETE SET NULL,
    parent_id     TEXT REFERENCES tasks (id) ON DELETE CASCADE,
    title         TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '', -- Markdown
    status        TEXT NOT NULL CHECK (status IN ('backlog', 'todo', 'in_progress', 'review', 'done')),
    priority      INTEGER NOT NULL DEFAULT 0 CHECK (priority BETWEEN 0 AND 4),
    sort_key      TEXT NOT NULL,            -- fractional index
    start_day     INTEGER,
    due_day       INTEGER,
    recurrence    TEXT NOT NULL DEFAULT '', -- subset of RRULE
    source_id     TEXT REFERENCES tasks (id) ON DELETE SET NULL, -- previous occurrence
    notified      TEXT NOT NULL DEFAULT '', -- last reminder: soon:<day> or late:<day>
    completed_at  INTEGER,
    deleted_at    INTEGER,                  -- in the trash
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_tasks_project ON tasks (project_id, status);
CREATE INDEX idx_tasks_status ON tasks (status, sort_key);
CREATE INDEX idx_tasks_due ON tasks (due_day) WHERE due_day IS NOT NULL AND completed_at IS NULL;
CREATE INDEX idx_tasks_parent ON tasks (parent_id);
CREATE INDEX idx_tasks_source ON tasks (source_id);

CREATE TABLE task_tags (
    task_id TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, tag_id)
) STRICT;
CREATE INDEX idx_task_tags_tag ON task_tags (tag_id);

CREATE TABLE task_events (
    id          TEXT PRIMARY KEY NOT NULL,
    task_id     TEXT NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL CHECK (kind IN ('created', 'status', 'priority', 'due', 'title', 'project')),
    old_value   TEXT NOT NULL DEFAULT '',
    new_value   TEXT NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_task_events_task ON task_events (task_id, created_at);

-- +migrate Down
DROP TABLE task_events;
DROP TABLE task_tags;
DROP TABLE tasks;
