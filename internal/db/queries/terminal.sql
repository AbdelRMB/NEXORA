-- Profiles -------------------------------------------------------------------

-- name: ListTerminalProfiles :many
-- Global profiles, and those of a project when project_id is given.
SELECT * FROM terminal_profiles
WHERE project_id IS NULL OR project_id = sqlc.narg(project_id)
ORDER BY project_id IS NOT NULL, position, name;

-- name: GetTerminalProfile :one
SELECT * FROM terminal_profiles WHERE id = ?;

-- name: UpsertTerminalProfile :exec
INSERT INTO terminal_profiles (id, project_id, name, kind, shell_id, args, dir_mode, dir_value, env_json,
    startup_command, startup_hash, icon, color, position, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    name = excluded.name, kind = excluded.kind, shell_id = excluded.shell_id, args = excluded.args,
    dir_mode = excluded.dir_mode, dir_value = excluded.dir_value, env_json = excluded.env_json,
    startup_command = excluded.startup_command, startup_hash = excluded.startup_hash,
    icon = excluded.icon, color = excluded.color, updated_at = excluded.updated_at;

-- name: SetTerminalProfilePosition :exec
UPDATE terminal_profiles SET position = ? WHERE id = ?;

-- name: SetTerminalProfileStartupHash :exec
UPDATE terminal_profiles SET startup_hash = ? WHERE id = ?;

-- name: DeleteTerminalProfile :exec
DELETE FROM terminal_profiles WHERE id = ?;

-- name: NextTerminalProfilePosition :one
SELECT CAST(COALESCE(MAX(position), -1) + 1 AS INTEGER) FROM terminal_profiles
WHERE project_id IS sqlc.narg(project_id);

-- Saved commands -------------------------------------------------------------

-- name: ListSavedCommands :many
SELECT * FROM saved_commands
WHERE project_id IS NULL OR project_id = sqlc.narg(project_id)
ORDER BY favorite DESC, project_id IS NULL, position, name;

-- name: GetSavedCommand :one
SELECT * FROM saved_commands WHERE id = ?;

-- name: UpsertSavedCommand :exec
INSERT INTO saved_commands (id, project_id, name, command, dir, profile_id, favorite, button, approved_hash,
    position, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT (id) DO UPDATE SET
    name = excluded.name, command = excluded.command, dir = excluded.dir, profile_id = excluded.profile_id,
    favorite = excluded.favorite, button = excluded.button, approved_hash = excluded.approved_hash;

-- name: SetSavedCommandApproval :exec
UPDATE saved_commands SET approved_hash = ? WHERE id = ?;

-- name: MarkSavedCommandRun :exec
UPDATE saved_commands SET run_count = run_count + 1, last_run_at = ? WHERE id = ?;

-- name: DeleteSavedCommand :exec
DELETE FROM saved_commands WHERE id = ?;

-- name: NextSavedCommandPosition :one
SELECT CAST(COALESCE(MAX(position), -1) + 1 AS INTEGER) FROM saved_commands
WHERE project_id IS sqlc.narg(project_id);

-- History --------------------------------------------------------------------

-- name: InsertCommandHistory :exec
INSERT INTO command_history (id, command_id, project_id, name, command, session_id, ran_at, exit_code)
VALUES (?, ?, ?, ?, ?, ?, ?, NULL);

-- name: SetCommandHistoryExit :exec
UPDATE command_history SET exit_code = ? WHERE session_id = ? AND exit_code IS NULL;

-- name: ListCommandHistory :many
SELECT * FROM command_history
-- All the projects when project_id is NULL.
WHERE project_id IS COALESCE(sqlc.narg(project_id), project_id)
ORDER BY ran_at DESC
LIMIT sqlc.arg(max_rows);

-- name: PurgeCommandHistory :exec
-- Keeps the most recent entries.
DELETE FROM command_history WHERE id NOT IN (SELECT id FROM command_history ORDER BY ran_at DESC LIMIT ?);

-- Saved layout ---------------------------------------------------------------

-- name: ListTerminalSessions :many
SELECT * FROM terminal_sessions ORDER BY position;

-- name: ClearTerminalSessions :exec
DELETE FROM terminal_sessions;

-- name: InsertTerminalSession :exec
INSERT INTO terminal_sessions (id, position, title, shell_id, profile_id, project_id, dir, status, content, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?);

-- name: GetTerminalLayout :one
SELECT data FROM terminal_layout WHERE id = 1;

-- name: SetTerminalLayout :exec
INSERT INTO terminal_layout (id, data, updated_at) VALUES (1, ?, ?)
ON CONFLICT (id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at;
