-- +migrate Up
-- The folders this computer shares with others: those of the user, or a
-- team. The keys are in the vault. sync_records keeps the last change known
-- of each thing, deletions included, and how the thing looked on this
-- computer then: what differs the next time was changed here.

CREATE TABLE sync_spaces (
    id           TEXT PRIMARY KEY NOT NULL,
    role         TEXT NOT NULL CHECK (role IN ('mine', 'team')),
    name         TEXT NOT NULL,
    folder       TEXT NOT NULL,
    device       TEXT NOT NULL,              -- this computer, in the space
    synced_at    INTEGER NOT NULL DEFAULT 0, -- 0: never
    is_unwritten INTEGER NOT NULL DEFAULT 1 CHECK (is_unwritten IN (0, 1)),
    created_at   INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX idx_sync_spaces_mine ON sync_spaces (role) WHERE role = 'mine';

CREATE TABLE sync_records (
    space_id    TEXT NOT NULL REFERENCES sync_spaces (id) ON DELETE CASCADE,
    kind        TEXT NOT NULL,
    id          TEXT NOT NULL,
    at          INTEGER NOT NULL,
    data        TEXT,                        -- JSON; NULL: deleted
    seen        TEXT,                        -- JSON; NULL: the same as data
    is_seen     INTEGER NOT NULL DEFAULT 0 CHECK (is_seen IN (0, 1)),
    unplaced    TEXT NOT NULL DEFAULT '[]',  -- JSON: its projects that are not here
    PRIMARY KEY (space_id, kind, id)
) STRICT;
CREATE INDEX idx_sync_records_thing ON sync_records (kind, id);

-- +migrate Down
DROP TABLE sync_records;
DROP TABLE sync_spaces;
