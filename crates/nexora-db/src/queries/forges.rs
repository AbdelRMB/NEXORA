//! The accounts of GitLab and Bitbucket, and the repositories there.

use rusqlite::{Connection, params};

/// An account of a server. What proves it is in the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeAccountRow {
    /// Its server.
    pub host: String,
    /// `gitlab` or `bitbucket`.
    pub kind: String,
    /// The application, or the consumer, the user created.
    pub app_id: String,
    /// The name of the user there.
    pub login: String,
    /// Unix milliseconds.
    pub created_at: i64,
}

const LIST_FORGE_ACCOUNTS: &str =
    r"SELECT host, kind, app_id, login, created_at FROM forge_accounts ORDER BY host";

/// Every account, by server.
///
/// # Errors
///
/// SQLite errors.
pub fn list_forge_accounts(conn: &Connection) -> rusqlite::Result<Vec<ForgeAccountRow>> {
    let mut stmt = conn.prepare_cached(LIST_FORGE_ACCOUNTS)?;
    stmt.query_map([], |r| {
        Ok(ForgeAccountRow {
            host: r.get(0)?,
            kind: r.get(1)?,
            app_id: r.get(2)?,
            login: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?
    .collect()
}

const UPSERT_FORGE_ACCOUNT: &str = r"INSERT INTO forge_accounts (host, kind, app_id, login, created_at)
VALUES (?, ?, ?, ?, ?)
ON CONFLICT (host) DO UPDATE SET kind = excluded.kind, app_id = excluded.app_id, login = excluded.login";

/// Records the account of a server, instead of the one it had.
///
/// # Errors
///
/// SQLite errors.
pub fn upsert_forge_account(conn: &Connection, row: &ForgeAccountRow) -> rusqlite::Result<()> {
    conn.prepare_cached(UPSERT_FORGE_ACCOUNT)?.execute(params![
        row.host,
        row.kind,
        row.app_id,
        row.login,
        row.created_at
    ])?;
    Ok(())
}

const DELETE_FORGE_ACCOUNT: &str = r"DELETE FROM forge_accounts WHERE host = ?";

/// Forgets the account of a server.
///
/// # Errors
///
/// SQLite errors.
pub fn delete_forge_account(conn: &Connection, host: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(DELETE_FORGE_ACCOUNT)?.execute([host])?;
    Ok(())
}

/// A remote that may be on GitLab or Bitbucket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeRemoteRow {
    /// The name shown of its project.
    pub name: String,
    /// `gitlab`, `bitbucket` or `other`.
    pub provider: String,
    /// Its server.
    pub host: String,
    /// Its owner; every group on GitLab.
    pub owner: String,
    /// Its name.
    pub repo_name: String,
}

const LIST_FORGE_REMOTES: &str = r"
SELECT CAST(COALESCE(NULLIF(p.display_name, ''), p.name) AS TEXT) AS shown, m.provider, m.host, m.owner, m.repo_name
FROM projects p
JOIN git_repositories r ON r.project_id = p.id
JOIN git_remotes m ON m.repository_id = r.id
WHERE p.status = 'active' AND m.provider IN ('gitlab', 'bitbucket', 'other')
  AND m.host IS NOT NULL AND m.owner IS NOT NULL AND m.repo_name IS NOT NULL
ORDER BY shown COLLATE NOCASE, m.name <> 'origin', m.name";

/// The remotes of the active projects that are not on GitHub, by project.
///
/// # Errors
///
/// SQLite errors.
pub fn list_forge_remotes(conn: &Connection) -> rusqlite::Result<Vec<ForgeRemoteRow>> {
    let mut stmt = conn.prepare_cached(LIST_FORGE_REMOTES)?;
    stmt.query_map([], |r| {
        Ok(ForgeRemoteRow {
            name: r.get(0)?,
            provider: r.get(1)?,
            host: r.get(2)?,
            owner: r.get(3)?,
            repo_name: r.get(4)?,
        })
    })?
    .collect()
}

/// Every query, by name.
#[cfg(test)]
pub(crate) const ALL: &[(&str, &str)] = &[
    ("ListForgeAccounts", LIST_FORGE_ACCOUNTS),
    ("UpsertForgeAccount", UPSERT_FORGE_ACCOUNT),
    ("DeleteForgeAccount", DELETE_FORGE_ACCOUNT),
    ("ListForgeRemotes", LIST_FORGE_REMOTES),
];
