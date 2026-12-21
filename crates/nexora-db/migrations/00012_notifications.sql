-- +migrate Up
-- Notifications made by the rules of the application from its events:
-- shown as toasts, kept 30 days for the notification centre.

CREATE TABLE notifications (
    id          TEXT PRIMARY KEY NOT NULL,
    category    TEXT NOT NULL
                CHECK (category IN ('git', 'github', 'terminal', 'discovery', 'system')),
    severity    TEXT NOT NULL CHECK (severity IN ('info', 'success', 'warning', 'error')),
    message_key TEXT NOT NULL,         -- key of the catalogues
    params_json TEXT NOT NULL DEFAULT '{}',
    source      TEXT NOT NULL,         -- the event that made it
    target      TEXT NOT NULL DEFAULT '', -- what its action opens; '' : nothing
    count       INTEGER NOT NULL DEFAULT 1 CHECK (count >= 1),
    is_read     INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    created_at  INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_notifications_created ON notifications (created_at DESC);

-- +migrate Down
DROP INDEX idx_notifications_created;
DROP TABLE notifications;
