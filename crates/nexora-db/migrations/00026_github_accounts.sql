-- +migrate Up
-- Several GitHub accounts: the main one, and which one is used for an owner
-- or a repository.

ALTER TABLE github_accounts ADD COLUMN is_main INTEGER NOT NULL DEFAULT 0;
UPDATE github_accounts SET is_main = 1
WHERE id = (SELECT id FROM github_accounts ORDER BY created_at DESC LIMIT 1);

CREATE TABLE github_account_rules (
    place       TEXT PRIMARY KEY NOT NULL, -- "owner" or "owner/name", lower case
    account_id  TEXT NOT NULL REFERENCES github_accounts (id) ON DELETE CASCADE
) STRICT;
CREATE INDEX idx_github_account_rules_account ON github_account_rules (account_id);

-- +migrate Down
DROP TABLE github_account_rules;
ALTER TABLE github_accounts DROP COLUMN is_main;
