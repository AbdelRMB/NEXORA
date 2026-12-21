-- +migrate Up
-- Terminals: profiles (global or per project), saved commands with the
-- fingerprint of the text the user approved, the history of the commands
-- run by the application, and the terminals to restore at startup.

CREATE TABLE terminal_profiles (
    id              TEXT PRIMARY KEY NOT NULL,
    project_id      TEXT REFERENCES projects (id) ON DELETE CASCADE, -- NULL: global
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL DEFAULT 'general'
                    CHECK (kind IN ('general', 'frontend', 'backend', 'tests', 'git', 'custom')),
    shell_id        TEXT NOT NULL DEFAULT '',   -- '' : default shell
    args            TEXT NOT NULL DEFAULT '',
    dir_mode        TEXT NOT NULL DEFAULT 'project'
                    CHECK (dir_mode IN ('project', 'relative', 'custom', 'home')),
    dir_value       TEXT NOT NULL DEFAULT '',
    env_json        TEXT NOT NULL DEFAULT '{}', -- non-secret variables
    startup_command TEXT NOT NULL DEFAULT '',
    startup_hash    TEXT NOT NULL DEFAULT '',   -- SHA-256 of the approved startup command
    icon            TEXT NOT NULL DEFAULT '',
    color           TEXT NOT NULL DEFAULT '',
    position        INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_terminal_profiles_project ON terminal_profiles (project_id, position);

CREATE TABLE saved_commands (
    id            TEXT PRIMARY KEY NOT NULL,
    project_id    TEXT REFERENCES projects (id) ON DELETE CASCADE, -- NULL: global
    name          TEXT NOT NULL,
    command       TEXT NOT NULL,
    dir           TEXT NOT NULL DEFAULT '',      -- relative to the project
    profile_id    TEXT REFERENCES terminal_profiles (id) ON DELETE SET NULL,
    favorite      INTEGER NOT NULL DEFAULT 0 CHECK (favorite IN (0, 1)),
    button        INTEGER NOT NULL DEFAULT 0 CHECK (button IN (0, 1)), -- launch button
    approved_hash TEXT NOT NULL DEFAULT '',      -- SHA-256 of the approved text
    run_count     INTEGER NOT NULL DEFAULT 0,
    last_run_at   INTEGER,
    position      INTEGER NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_saved_commands_project ON saved_commands (project_id, position);

CREATE TABLE command_history (
    id          TEXT PRIMARY KEY NOT NULL,
    command_id  TEXT REFERENCES saved_commands (id) ON DELETE SET NULL,
    project_id  TEXT REFERENCES projects (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    command     TEXT NOT NULL,
    session_id  TEXT NOT NULL,
    ran_at      INTEGER NOT NULL,
    exit_code   INTEGER                        -- NULL: unknown (typed in a shell)
) STRICT;
CREATE INDEX idx_command_history_project ON command_history (project_id, ran_at DESC);

CREATE TABLE terminal_sessions (
    id          TEXT PRIMARY KEY NOT NULL,
    position    INTEGER NOT NULL,              -- order in the layout
    title       TEXT NOT NULL DEFAULT '',
    shell_id    TEXT NOT NULL,
    profile_id  TEXT REFERENCES terminal_profiles (id) ON DELETE SET NULL,
    project_id  TEXT REFERENCES projects (id) ON DELETE CASCADE,
    dir         TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'exited')),
    content     BLOB,                          -- serialized screen, optional
    updated_at  INTEGER NOT NULL
) STRICT;

-- The tabs and splits of the terminals (JSON), one row.
CREATE TABLE terminal_layout (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    data       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

-- +migrate Down
DROP TABLE terminal_layout;
DROP TABLE terminal_sessions;
DROP INDEX idx_command_history_project;
DROP TABLE command_history;
DROP INDEX idx_saved_commands_project;
DROP TABLE saved_commands;
DROP INDEX idx_terminal_profiles_project;
DROP TABLE terminal_profiles;
