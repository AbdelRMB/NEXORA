-- +migrate Up
-- The full text index of the palette: projects, tasks, notes and snippets,
-- accents ignored, prefixes indexed. Triggers keep it in step in the same
-- transaction as each write; rebuilt whole after a migration.
CREATE VIRTUAL TABLE search_index USING fts5(
    kind UNINDEXED, id UNINDEXED, project UNINDEXED, title, body, tags,
    tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);

INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (1) AND 1;
INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (1) AND p.deleted_at IS NULL;
INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (1) AND p.deleted_at IS NULL;
INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (1) AND 1;

-- +migrate StatementBegin
CREATE TRIGGER search_projects_insert AFTER INSERT ON projects BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (p.id = NEW.id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_projects_update AFTER UPDATE ON projects BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (p.id = NEW.id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_projects_delete AFTER DELETE ON projects BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id = OLD.id;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_project_tags_insert AFTER INSERT ON project_tags BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id = NEW.project_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (p.id = NEW.project_id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_project_tags_delete AFTER DELETE ON project_tags BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id = OLD.project_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (p.id = OLD.project_id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_tasks_insert AFTER INSERT ON tasks BEGIN
    DELETE FROM search_index WHERE kind = 'task' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (p.id = NEW.id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_tasks_update AFTER UPDATE ON tasks BEGIN
    DELETE FROM search_index WHERE kind = 'task' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (p.id = NEW.id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_tasks_delete AFTER DELETE ON tasks BEGIN
    DELETE FROM search_index WHERE kind = 'task' AND id = OLD.id;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_task_tags_insert AFTER INSERT ON task_tags BEGIN
    DELETE FROM search_index WHERE kind = 'task' AND id = NEW.task_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (p.id = NEW.task_id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_task_tags_delete AFTER DELETE ON task_tags BEGIN
    DELETE FROM search_index WHERE kind = 'task' AND id = OLD.task_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (p.id = OLD.task_id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_notes_insert AFTER INSERT ON notes BEGIN
    DELETE FROM search_index WHERE kind = 'note' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (p.id = NEW.id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_notes_update AFTER UPDATE ON notes BEGIN
    DELETE FROM search_index WHERE kind = 'note' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (p.id = NEW.id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_notes_delete AFTER DELETE ON notes BEGIN
    DELETE FROM search_index WHERE kind = 'note' AND id = OLD.id;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_note_tags_insert AFTER INSERT ON note_tags BEGIN
    DELETE FROM search_index WHERE kind = 'note' AND id = NEW.note_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (p.id = NEW.note_id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_note_tags_delete AFTER DELETE ON note_tags BEGIN
    DELETE FROM search_index WHERE kind = 'note' AND id = OLD.note_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (p.id = OLD.note_id) AND p.deleted_at IS NULL;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_snippets_insert AFTER INSERT ON snippets BEGIN
    DELETE FROM search_index WHERE kind = 'snippet' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (p.id = NEW.id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_snippets_update AFTER UPDATE ON snippets BEGIN
    DELETE FROM search_index WHERE kind = 'snippet' AND id = NEW.id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (p.id = NEW.id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_snippets_delete AFTER DELETE ON snippets BEGIN
    DELETE FROM search_index WHERE kind = 'snippet' AND id = OLD.id;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_snippet_tags_insert AFTER INSERT ON snippet_tags BEGIN
    DELETE FROM search_index WHERE kind = 'snippet' AND id = NEW.snippet_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (p.id = NEW.snippet_id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_snippet_tags_delete AFTER DELETE ON snippet_tags BEGIN
    DELETE FROM search_index WHERE kind = 'snippet' AND id = OLD.snippet_id;
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (p.id = OLD.snippet_id) AND 1;
END;
-- +migrate StatementEnd
-- +migrate StatementBegin
CREATE TRIGGER search_tags_rename AFTER UPDATE OF name ON tags BEGIN
    DELETE FROM search_index WHERE kind = 'project' AND id IN (SELECT project_id FROM project_tags WHERE tag_id = NEW.id);
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'project', p.id, p.id, COALESCE(p.display_name, p.name), COALESCE(p.description, '') || ' ' || p.name || ' ' || COALESCE(p.primary_language, ''), COALESCE((SELECT group_concat(t.name, ' ') FROM project_tags x JOIN tags t ON t.id = x.tag_id WHERE x.project_id = p.id), '') FROM projects p WHERE (p.id IN (SELECT project_id FROM project_tags WHERE tag_id = NEW.id)) AND 1;
    DELETE FROM search_index WHERE kind = 'task' AND id IN (SELECT task_id FROM task_tags WHERE tag_id = NEW.id);
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'task', p.id, COALESCE(p.project_id, ''), p.title, p.description, COALESCE((SELECT group_concat(t.name, ' ') FROM task_tags x JOIN tags t ON t.id = x.tag_id WHERE x.task_id = p.id), '') FROM tasks p WHERE (p.id IN (SELECT task_id FROM task_tags WHERE tag_id = NEW.id)) AND p.deleted_at IS NULL;
    DELETE FROM search_index WHERE kind = 'note' AND id IN (SELECT note_id FROM note_tags WHERE tag_id = NEW.id);
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'note', p.id, COALESCE(p.project_id, ''), p.title, p.body, COALESCE((SELECT group_concat(t.name, ' ') FROM note_tags x JOIN tags t ON t.id = x.tag_id WHERE x.note_id = p.id), '') FROM notes p WHERE (p.id IN (SELECT note_id FROM note_tags WHERE tag_id = NEW.id)) AND p.deleted_at IS NULL;
    DELETE FROM search_index WHERE kind = 'snippet' AND id IN (SELECT snippet_id FROM snippet_tags WHERE tag_id = NEW.id);
    INSERT INTO search_index (kind, id, project, title, body, tags) SELECT 'snippet', p.id, COALESCE(p.project_id, ''), p.title, p.description || ' ' || p.code, COALESCE((SELECT group_concat(t.name, ' ') FROM snippet_tags x JOIN tags t ON t.id = x.tag_id WHERE x.snippet_id = p.id), '') FROM snippets p WHERE (p.id IN (SELECT snippet_id FROM snippet_tags WHERE tag_id = NEW.id)) AND 1;
END;
-- +migrate StatementEnd

-- +migrate Down
DROP TRIGGER search_projects_insert;
DROP TRIGGER search_projects_update;
DROP TRIGGER search_projects_delete;
DROP TRIGGER search_project_tags_insert;
DROP TRIGGER search_project_tags_delete;
DROP TRIGGER search_tasks_insert;
DROP TRIGGER search_tasks_update;
DROP TRIGGER search_tasks_delete;
DROP TRIGGER search_task_tags_insert;
DROP TRIGGER search_task_tags_delete;
DROP TRIGGER search_notes_insert;
DROP TRIGGER search_notes_update;
DROP TRIGGER search_notes_delete;
DROP TRIGGER search_note_tags_insert;
DROP TRIGGER search_note_tags_delete;
DROP TRIGGER search_snippets_insert;
DROP TRIGGER search_snippets_update;
DROP TRIGGER search_snippets_delete;
DROP TRIGGER search_snippet_tags_insert;
DROP TRIGGER search_snippet_tags_delete;
DROP TRIGGER search_tags_rename;
DROP TABLE search_index;
