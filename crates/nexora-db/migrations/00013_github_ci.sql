-- +migrate Up
-- GitHub Actions: how the last runs of the branches of this computer ended.

CREATE TABLE github_ci (
    repo_key    TEXT NOT NULL, -- github.com/owner/name, lower case
    branch      TEXT NOT NULL,
    state       TEXT NOT NULL CHECK (state IN
        ('queued', 'running', 'success', 'failure', 'cancelled', 'skipped', 'action_required')),
    checked_at  INTEGER NOT NULL,
    PRIMARY KEY (repo_key, branch)
) STRICT;

-- +migrate Down
DROP TABLE github_ci;
