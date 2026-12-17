//! Remotes reported by git, saved when they changed.

use nexora_core::AppError;
use nexora_db::DbResultExt;
use nexora_db::queries::{discovery as q, git as gq};
use nexora_git::GitRemote;

use crate::detect::remote_info;
use crate::events::{REMOTES_CHANGED, RemotesChanged};
use crate::reconcile::insert_remotes;
use crate::service::Service;
use crate::types::RemoteInfo;

/// The remotes to save: `origin`, or else the first one, is the primary
/// remote; URLs are stripped of credentials.
fn remote_infos(remotes: &[GitRemote]) -> Vec<RemoteInfo> {
    let primary = remotes.iter().position(|r| r.name == "origin").unwrap_or(0);
    remotes
        .iter()
        .enumerate()
        .map(|(i, r)| remote_info(&r.name, &r.fetch_url, Some(&r.push_url), i == primary))
        .collect()
}

fn same_remotes(saved: &[gq::ListGitRemotesRow], infos: &[RemoteInfo]) -> bool {
    saved.len() == infos.len()
        && saved.iter().all(|s| {
            infos
                .iter()
                .any(|r| r.name == s.name && r.fetch_url == s.fetch_url && r.push_url == s.push_url)
        })
}

impl Service {
    /// Saves the remotes git reports for a project (`git remote -v`,
    /// rewrites applied) when they differ from the saved ones, and
    /// announces the change. Returns whether something changed.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn sync_remotes(&self, project_id: &str, remotes: &[GitRemote]) -> Result<bool, AppError> {
        let db = &self.cfg.db;
        let repo_id = match db.read(|c| gq::get_git_repository_id(c, project_id).db()) {
            Ok(id) => id,
            Err(e) if e.code() == nexora_core::ErrorCode::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let saved = db.read(|c| gq::list_git_remotes(c, &repo_id).db())?;
        let infos = remote_infos(remotes);
        if same_remotes(&saved, &infos) {
            return Ok(false);
        }
        db.write(|tx| {
            q::delete_git_remotes(tx, &repo_id).db()?;
            insert_remotes(tx, &repo_id, &infos)
        })?;
        self.cfg.bus.publish(
            REMOTES_CHANGED,
            RemotesChanged {
                project_id: project_id.to_string(),
            },
        );
        Ok(true)
    }
}
