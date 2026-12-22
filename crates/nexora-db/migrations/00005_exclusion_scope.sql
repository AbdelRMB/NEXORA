-- +migrate Up
-- Exclusions: every rule kind (built-in kinds included, to switch a
-- built-in rule off), and a scope folder instead of a volume. A NULL
-- scope_path applies everywhere; scope_key is its comparison key ('' when
-- global), part of the uniqueness.

CREATE TABLE discovery_exclusions_new (
    id         TEXT PRIMARY KEY NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('path', 'name', 'glob', 'suffix', 'buildOutput')),
    pattern    TEXT NOT NULL,
    scope_path TEXT,
    scope_key  TEXT NOT NULL DEFAULT '',
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at INTEGER NOT NULL,
    UNIQUE (kind, pattern, scope_key)
) STRICT;

INSERT INTO discovery_exclusions_new (id, kind, pattern, is_default, enabled, created_at)
SELECT id, kind, pattern, is_default, enabled, created_at FROM discovery_exclusions
WHERE scope_volume_id IS NULL;

DROP INDEX idx_exclusions_unique;
DROP TABLE discovery_exclusions;
ALTER TABLE discovery_exclusions_new RENAME TO discovery_exclusions;

-- +migrate Down
CREATE TABLE discovery_exclusions_old (
    id              TEXT PRIMARY KEY NOT NULL,
    kind            TEXT NOT NULL CHECK (kind IN ('path', 'name', 'glob')),
    pattern         TEXT NOT NULL,
    scope_volume_id TEXT REFERENCES discovery_volumes (id) ON DELETE CASCADE,
    is_default      INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    enabled         INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at      INTEGER NOT NULL
) STRICT;

INSERT INTO discovery_exclusions_old (id, kind, pattern, is_default, enabled, created_at)
SELECT id, kind, pattern, is_default, enabled, created_at FROM discovery_exclusions
WHERE kind IN ('path', 'name', 'glob') AND scope_path IS NULL;

DROP TABLE discovery_exclusions;
ALTER TABLE discovery_exclusions_old RENAME TO discovery_exclusions;
CREATE UNIQUE INDEX idx_exclusions_unique ON discovery_exclusions (kind, pattern, IFNULL(scope_volume_id, ''));
