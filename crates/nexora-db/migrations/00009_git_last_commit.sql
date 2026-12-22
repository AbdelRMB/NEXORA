-- +migrate Up
-- Last commit of a repository, read with its status: shown in the table of
-- every repository.

ALTER TABLE git_repositories ADD COLUMN last_commit_at INTEGER;
ALTER TABLE git_repositories ADD COLUMN last_commit_subject TEXT;
ALTER TABLE git_repositories ADD COLUMN last_commit_author TEXT;

-- +migrate Down
ALTER TABLE git_repositories DROP COLUMN last_commit_author;
ALTER TABLE git_repositories DROP COLUMN last_commit_subject;
ALTER TABLE git_repositories DROP COLUMN last_commit_at;
