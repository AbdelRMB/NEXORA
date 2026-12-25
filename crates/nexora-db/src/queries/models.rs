//! Rows that are whole tables, shared by several queries.

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandHistory {
    pub id: String,
    pub command_id: Option<String>,
    pub project_id: Option<String>,
    pub name: String,
    pub command: String,
    pub session_id: String,
    pub ran_at: i64,
    pub exit_code: Option<i64>,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryRoot {
    pub id: String,
    pub path: String,
    pub path_key: String,
    pub enabled: i64,
    pub created_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryRun {
    pub id: String,
    pub mode: String,
    pub status: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub dirs_visited: i64,
    pub dirs_pruned: i64,
    pub access_denied: i64,
    pub repos_found: i64,
    pub github_found: i64,
    pub projects_found: i64,
    pub error_code: Option<String>,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryVolume {
    pub id: String,
    pub serial: String,
    pub mount_path: String,
    pub label: Option<String>,
    pub kind: String,
    pub filesystem: Option<String>,
    pub is_ssd: Option<i64>,
    pub included: i64,
    pub last_seen_at: i64,
    pub last_scanned_at: Option<i64>,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GithubAccount {
    pub id: String,
    pub login: String,
    pub name: String,
    pub avatar_url: String,
    pub scopes: String,
    pub method: String,
    pub secret_ref: String,
    pub status: String,
    pub created_at: i64,
    pub checked_at: i64,
    pub is_main: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GithubApiCache {
    pub key: String,
    pub etag: String,
    pub last_modified: String,
    pub body: Vec<u8>,
    pub link: String,
    pub fetched_at: i64,
    pub expires_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GithubRepository {
    pub repo_key: String,
    pub full_name: String,
    pub description: String,
    pub visibility: String,
    pub default_branch: String,
    pub is_fork: i64,
    pub parent_full_name: String,
    pub is_archived: i64,
    pub stars: i64,
    pub open_issues: i64,
    pub pushed_at: i64,
    pub html_url: String,
    pub can_push: i64,
    pub access: String,
    pub renamed_to: String,
    pub checked_at: i64,
    pub remote_branch: String,
    pub remote_sha: String,
    pub tracking_sha: String,
    pub compare_ahead: Option<i64>,
    pub compare_behind: Option<i64>,
    pub verified_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IgnoredPath {
    pub path_key: String,
    pub path: String,
    pub reason: String,
    pub created_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedCommand {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub command: String,
    pub dir: String,
    pub profile_id: Option<String>,
    pub favorite: i64,
    pub button: i64,
    pub approved_hash: String,
    pub run_count: i64,
    pub last_run_at: Option<i64>,
    pub position: i64,
    pub created_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub value_json: String,
    pub updated_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalProfile {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub kind: String,
    pub shell_id: String,
    pub args: String,
    pub dir_mode: String,
    pub dir_value: String,
    pub env_json: String,
    pub startup_command: String,
    pub startup_hash: String,
    pub icon: String,
    pub color: String,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A row of the table read by the queries that return it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerminalSession {
    pub id: String,
    pub position: i64,
    pub title: String,
    pub shell_id: String,
    pub profile_id: Option<String>,
    pub project_id: Option<String>,
    pub dir: String,
    pub status: String,
    pub content: Vec<u8>,
    pub updated_at: i64,
}
