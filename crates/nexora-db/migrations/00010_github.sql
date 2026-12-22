-- +migrate Up
-- GitHub: the connected account (never its token, kept in the system
-- vault), the HTTP cache of the API, what is known of each repository and
-- the SSH host aliases resolved to their real host.

CREATE TABLE github_accounts (
    id           TEXT PRIMARY KEY NOT NULL, -- GitHub user ID
    login        TEXT NOT NULL,
    name         TEXT NOT NULL DEFAULT '',
    avatar_url   TEXT NOT NULL DEFAULT '',
    scopes       TEXT NOT NULL DEFAULT '',  -- comma-separated OAuth scopes
    method       TEXT NOT NULL CHECK (method IN ('device', 'pat')),
    secret_ref   TEXT NOT NULL,             -- "github:<id>" in the vault
    status       TEXT NOT NULL DEFAULT 'connected' CHECK (status IN ('connected', 'expired')),
    created_at   INTEGER NOT NULL,
    checked_at   INTEGER NOT NULL
) STRICT;

CREATE TABLE github_api_cache (
    key           TEXT PRIMARY KEY NOT NULL, -- account + method + URL
    etag          TEXT NOT NULL DEFAULT '',
    last_modified TEXT NOT NULL DEFAULT '',
    body          BLOB NOT NULL,
    link          TEXT NOT NULL DEFAULT '',  -- pagination header
    fetched_at    INTEGER NOT NULL,
    expires_at    INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_github_cache_expires ON github_api_cache (expires_at);

CREATE TABLE github_repositories (
    repo_key          TEXT PRIMARY KEY NOT NULL, -- github.com/owner/name, lower case
    full_name         TEXT NOT NULL DEFAULT '',  -- canonical, as GitHub writes it
    description       TEXT NOT NULL DEFAULT '',
    visibility        TEXT NOT NULL DEFAULT '',
    default_branch    TEXT NOT NULL DEFAULT '',
    is_fork           INTEGER NOT NULL DEFAULT 0,
    parent_full_name  TEXT NOT NULL DEFAULT '',
    is_archived       INTEGER NOT NULL DEFAULT 0,
    stars             INTEGER NOT NULL DEFAULT 0,
    open_issues       INTEGER NOT NULL DEFAULT 0,
    pushed_at         INTEGER NOT NULL DEFAULT 0,
    html_url          TEXT NOT NULL DEFAULT '',
    can_push          INTEGER NOT NULL DEFAULT 0,
    -- accessible, not_found, forbidden, org_restricted, network, unknown
    access            TEXT NOT NULL DEFAULT 'unknown',
    renamed_to        TEXT NOT NULL DEFAULT '',  -- new full name after a rename or transfer
    checked_at        INTEGER NOT NULL DEFAULT 0,
    -- Verified sync state of the tracked branch.
    remote_branch     TEXT NOT NULL DEFAULT '',
    remote_sha        TEXT NOT NULL DEFAULT '',
    tracking_sha      TEXT NOT NULL DEFAULT '',  -- local remote-tracking ref at that time
    compare_ahead     INTEGER,
    compare_behind    INTEGER,
    verified_at       INTEGER NOT NULL DEFAULT 0
) STRICT;

CREATE TABLE github_ssh_aliases (
    alias       TEXT PRIMARY KEY NOT NULL,
    hostname    TEXT NOT NULL,
    checked_at  INTEGER NOT NULL
) STRICT;

-- +migrate Down
DROP TABLE github_ssh_aliases;
DROP TABLE github_repositories;
DROP INDEX idx_github_cache_expires;
DROP TABLE github_api_cache;
DROP TABLE github_accounts;
