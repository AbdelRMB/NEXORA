-- +migrate Up
-- Git status of the repositories, read with "git status --porcelain=v2".
-- NULL ahead/behind: no upstream, or upstream gone. status_error holds the
-- error code of the last read (GIT_DUBIOUS_OWNERSHIP…), NULL on success.

ALTER TABLE git_repositories ADD COLUMN is_unborn INTEGER NOT NULL DEFAULT 0 CHECK (is_unborn IN (0, 1));
ALTER TABLE git_repositories ADD COLUMN upstream TEXT;
ALTER TABLE git_repositories ADD COLUMN ahead INTEGER;
ALTER TABLE git_repositories ADD COLUMN behind INTEGER;
ALTER TABLE git_repositories ADD COLUMN staged_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE git_repositories ADD COLUMN unstaged_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE git_repositories ADD COLUMN untracked_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE git_repositories ADD COLUMN conflict_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE git_repositories ADD COLUMN status_checked_at INTEGER;
ALTER TABLE git_repositories ADD COLUMN status_error TEXT;

-- +migrate Down
ALTER TABLE git_repositories DROP COLUMN status_error;
ALTER TABLE git_repositories DROP COLUMN status_checked_at;
ALTER TABLE git_repositories DROP COLUMN conflict_count;
ALTER TABLE git_repositories DROP COLUMN untracked_count;
ALTER TABLE git_repositories DROP COLUMN unstaged_count;
ALTER TABLE git_repositories DROP COLUMN staged_count;
ALTER TABLE git_repositories DROP COLUMN behind;
ALTER TABLE git_repositories DROP COLUMN ahead;
ALTER TABLE git_repositories DROP COLUMN upstream;
ALTER TABLE git_repositories DROP COLUMN is_unborn;
