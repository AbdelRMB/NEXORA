-- +migrate Up
-- Commits of the user by day, counted again when the branches changed.
CREATE TABLE commit_days (
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    day        INTEGER NOT NULL,            -- days since 1970, local time
    commits    INTEGER NOT NULL,
    PRIMARY KEY (project_id, day)
) STRICT;
CREATE INDEX idx_commit_days_day ON commit_days (day);

CREATE TABLE commit_states (
    project_id TEXT PRIMARY KEY NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    state      TEXT NOT NULL                -- hash of the branches and of the addresses
) STRICT;

-- Counters by day (terminals opened).
CREATE TABLE day_counts (
    kind  TEXT NOT NULL,
    day   INTEGER NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (kind, day)
) STRICT;

-- Time spent on the projects, only when the user asked for it.
CREATE TABLE usage_sessions (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    ended_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_usage_sessions_start ON usage_sessions (started_at);
CREATE INDEX idx_usage_sessions_project ON usage_sessions (project_id, started_at);

-- +migrate Down
DROP TABLE usage_sessions;
DROP TABLE day_counts;
DROP TABLE commit_states;
DROP TABLE commit_days;
