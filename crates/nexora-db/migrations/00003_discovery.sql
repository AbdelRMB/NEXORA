-- +migrate Up
-- Project discovery: volumes, chosen folders, exclusions, scan history,
-- ignored paths, and the Git identity of discovered repositories.

CREATE TABLE discovery_volumes (
    id              TEXT PRIMARY KEY NOT NULL,
    serial          TEXT NOT NULL UNIQUE,  -- volume serial number, or mount path where there is none
    mount_path      TEXT NOT NULL,
    label           TEXT,
    kind            TEXT NOT NULL CHECK (kind IN ('fixed', 'removable', 'network', 'ram', 'optical', 'unknown')),
    filesystem      TEXT,
    is_ssd          INTEGER CHECK (is_ssd IN (0, 1)),
    included        INTEGER NOT NULL DEFAULT 1 CHECK (included IN (0, 1)),
    last_seen_at    INTEGER NOT NULL,
    last_scanned_at INTEGER
) STRICT;

-- Folders scanned in "selected folders" mode.
CREATE TABLE discovery_roots (
    id         TEXT PRIMARY KEY NOT NULL,
    path       TEXT NOT NULL,
    path_key   TEXT NOT NULL UNIQUE,
    enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at INTEGER NOT NULL
) STRICT;

-- User exclusions. Built-in exclusions live in the code.
CREATE TABLE discovery_exclusions (
    id              TEXT PRIMARY KEY NOT NULL,
    kind            TEXT NOT NULL CHECK (kind IN ('path', 'name', 'glob')),
    pattern         TEXT NOT NULL,
    scope_volume_id TEXT REFERENCES discovery_volumes (id) ON DELETE CASCADE,
    is_default      INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0, 1)),
    enabled         INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at      INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX idx_exclusions_unique ON discovery_exclusions (kind, pattern, IFNULL(scope_volume_id, ''));

CREATE TABLE discovery_runs (
    id             TEXT PRIMARY KEY NOT NULL,
    mode           TEXT NOT NULL CHECK (mode IN ('full_computer', 'selected_roots', 'targeted')),
    status         TEXT NOT NULL CHECK (status IN ('running', 'paused', 'completed', 'cancelled', 'failed')),
    started_at     INTEGER NOT NULL,
    finished_at    INTEGER,
    dirs_visited   INTEGER NOT NULL DEFAULT 0,
    dirs_pruned    INTEGER NOT NULL DEFAULT 0,
    access_denied  INTEGER NOT NULL DEFAULT 0,
    repos_found    INTEGER NOT NULL DEFAULT 0,
    github_found   INTEGER NOT NULL DEFAULT 0,
    projects_found INTEGER NOT NULL DEFAULT 0,
    error_code     TEXT
) STRICT;
CREATE INDEX idx_runs_started ON discovery_runs (started_at DESC);

-- Reserved for resumable scans (checkpoints).
CREATE TABLE discovery_checkpoints (
    run_id     TEXT PRIMARY KEY NOT NULL REFERENCES discovery_runs (id) ON DELETE CASCADE,
    plan_hash  TEXT NOT NULL,
    state_blob BLOB NOT NULL,
    saved_at   INTEGER NOT NULL
) STRICT;

-- Paths never imported again (projects removed by the user).
CREATE TABLE ignored_paths (
    path_key   TEXT PRIMARY KEY NOT NULL,
    path       TEXT NOT NULL,
    reason     TEXT NOT NULL CHECK (reason IN ('removed_by_user', 'excluded')),
    created_at INTEGER NOT NULL
) STRICT;

-- No foreign key on volume_id: SQLite cannot drop such a column in Down.
ALTER TABLE projects ADD COLUMN volume_id TEXT;
ALTER TABLE projects ADD COLUMN last_seen_run_id TEXT;
CREATE INDEX idx_projects_volume ON projects (volume_id);

-- Git identity read during discovery, without running git. Status columns
-- (ahead, behind, changes…) arrive with the Git module.
CREATE TABLE git_repositories (
    id                TEXT PRIMARY KEY NOT NULL,
    project_id        TEXT NOT NULL UNIQUE REFERENCES projects (id) ON DELETE CASCADE,
    kind              TEXT NOT NULL CHECK (kind IN ('repository', 'worktree', 'submodule', 'bare')),
    git_dir           TEXT NOT NULL,
    common_dir        TEXT,
    head_branch       TEXT,
    head_commit       TEXT,
    is_detached       INTEGER NOT NULL DEFAULT 0 CHECK (is_detached IN (0, 1)),
    config_includes   INTEGER NOT NULL DEFAULT 0 CHECK (config_includes IN (0, 1)),
    last_activity_at  INTEGER
) STRICT;

CREATE TABLE git_remotes (
    id            TEXT PRIMARY KEY NOT NULL,
    repository_id TEXT NOT NULL REFERENCES git_repositories (id) ON DELETE CASCADE,
    name          TEXT NOT NULL,
    fetch_url     TEXT NOT NULL,  -- credentials removed before storage
    push_url      TEXT,
    provider      TEXT NOT NULL CHECK (provider IN ('github', 'gitlab', 'bitbucket', 'azure', 'other', 'local')),
    host          TEXT,
    owner         TEXT,
    repo_name     TEXT,
    repo_key      TEXT,           -- host/owner/name in lower case: finds clones of a repository
    is_primary    INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1)),
    UNIQUE (repository_id, name)
) STRICT;
CREATE INDEX idx_remotes_repo_key ON git_remotes (repo_key);

-- +migrate Down
DROP TABLE git_remotes;
DROP TABLE git_repositories;
DROP INDEX idx_projects_volume;
ALTER TABLE projects DROP COLUMN last_seen_run_id;
ALTER TABLE projects DROP COLUMN volume_id;
DROP TABLE ignored_paths;
DROP TABLE discovery_checkpoints;
DROP TABLE discovery_runs;
DROP TABLE discovery_exclusions;
DROP TABLE discovery_roots;
DROP TABLE discovery_volumes;
