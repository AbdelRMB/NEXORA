-- +migrate Up
-- What the installed extensions say is a notification too: the category was
-- missing, so that they were shown but never kept. The check of a column
-- only changes with its table.
CREATE TABLE notifications_new (
    id          TEXT PRIMARY KEY NOT NULL,
    category    TEXT NOT NULL
                CHECK (category IN ('git', 'github', 'terminal', 'discovery', 'system', 'tasks', 'extensions')),
    severity    TEXT NOT NULL CHECK (severity IN ('info', 'success', 'warning', 'error')),
    message_key TEXT NOT NULL,         -- key of the catalogues
    params_json TEXT NOT NULL DEFAULT '{}',
    source      TEXT NOT NULL,         -- the event that made it
    target      TEXT NOT NULL DEFAULT '', -- what its action opens; '' : nothing
    count       INTEGER NOT NULL DEFAULT 1 CHECK (count >= 1),
    is_read     INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    created_at  INTEGER NOT NULL,
    description_key         TEXT NOT NULL DEFAULT '',
    description_params_json TEXT NOT NULL DEFAULT '{}'
) STRICT;
INSERT INTO notifications_new
    SELECT id, category, severity, message_key, params_json, source, target, count, is_read, created_at,
           description_key, description_params_json
    FROM notifications;
DROP TABLE notifications;
ALTER TABLE notifications_new RENAME TO notifications;
CREATE INDEX idx_notifications_created ON notifications (created_at DESC);

-- +migrate Down
DELETE FROM notifications WHERE category = 'extensions';
CREATE TABLE notifications_old (
    id          TEXT PRIMARY KEY NOT NULL,
    category    TEXT NOT NULL
                CHECK (category IN ('git', 'github', 'terminal', 'discovery', 'system', 'tasks')),
    severity    TEXT NOT NULL CHECK (severity IN ('info', 'success', 'warning', 'error')),
    message_key TEXT NOT NULL,
    params_json TEXT NOT NULL DEFAULT '{}',
    source      TEXT NOT NULL,
    target      TEXT NOT NULL DEFAULT '',
    count       INTEGER NOT NULL DEFAULT 1 CHECK (count >= 1),
    is_read     INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    created_at  INTEGER NOT NULL,
    description_key         TEXT NOT NULL DEFAULT '',
    description_params_json TEXT NOT NULL DEFAULT '{}'
) STRICT;
INSERT INTO notifications_old
    SELECT id, category, severity, message_key, params_json, source, target, count, is_read, created_at,
           description_key, description_params_json
    FROM notifications;
DROP TABLE notifications;
ALTER TABLE notifications_old RENAME TO notifications;
CREATE INDEX idx_notifications_created ON notifications (created_at DESC);
