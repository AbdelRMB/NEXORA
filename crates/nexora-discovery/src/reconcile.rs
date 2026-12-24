//! Merges the candidates of a scan into the project catalogue, in short
//! batches so that a scan never holds the write connection for long.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime};

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Bus, Clock, Id, pathguard};
use nexora_db::queries::discovery as q;
use nexora_db::{Db, DbResultExt, Transaction};
use nexora_projects::markers::Strength;
use tracing::info;

use crate::events::{
    DiscoveredRef, PROJECTS_DISCOVERED, PROJECTS_MISSING, ProjectsDiscovered, ProjectsMissing,
};
use crate::plan::Root;
use crate::types::{Candidate, RemoteInfo};

/// Candidates written in one transaction.
const BATCH_SIZE: usize = 200;
/// Longest wait before a partial batch is written.
const BATCH_INTERVAL: Duration = Duration::from_millis(500);

fn optional(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

fn millis(t: Option<SystemTime>) -> Option<i64> {
    t.map(unix_millis)
}

/// Merges candidates into the catalogue.
#[derive(Debug)]
pub(crate) struct Reconciler {
    pub db: Arc<Db>,
    pub bus: Bus,
    pub clock: Arc<dyn Clock>,
    pub run_id: String,
    /// Source of the projects it creates (`discovered`, `manual`).
    pub source: String,
    /// Path keys removed by the user.
    pub ignored: HashSet<String>,
    /// Path keys already merged in this run.
    seen: HashSet<String>,
    /// Projects added.
    pub added: i64,
}

impl Reconciler {
    pub fn new(db: Arc<Db>, bus: Bus, clock: Arc<dyn Clock>, run_id: String, source: &str) -> Self {
        Self {
            db,
            bus,
            clock,
            run_id,
            source: source.to_string(),
            ignored: HashSet::new(),
            seen: HashSet::new(),
            added: 0,
        }
    }

    /// Merges candidates until every sender is dropped. Writing continues
    /// after a cancellation: what was found is kept.
    ///
    /// # Errors
    ///
    /// The first database error; the following batches are still tried.
    pub fn consume(&mut self, input: &Receiver<Candidate>) -> Result<(), AppError> {
        let mut batch = Vec::new();
        let mut first_error = None;
        let mut deadline = Instant::now() + BATCH_INTERVAL;
        loop {
            let message = input.recv_timeout(deadline.saturating_duration_since(Instant::now()));
            let closed = matches!(message, Err(RecvTimeoutError::Disconnected));
            if let Ok(c) = message {
                batch.push(c);
            }
            if closed || batch.len() >= BATCH_SIZE || Instant::now() >= deadline {
                if !batch.is_empty()
                    && let Err(e) = self.flush(&batch)
                {
                    first_error.get_or_insert(e);
                }
                batch.clear();
                deadline = Instant::now() + BATCH_INTERVAL;
            }
            if closed {
                return first_error.map_or(Ok(()), Err);
            }
        }
    }

    /// Writes one batch.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn flush(&mut self, batch: &[Candidate]) -> Result<(), AppError> {
        let now = unix_millis(self.clock.now());
        let added = self.db.write(|tx| {
            let mut added = Vec::new();
            let mut in_batch = HashSet::new();
            for c in batch {
                let key = pathguard::key(Path::new(&c.path));
                if self.ignored.contains(&key) || self.seen.contains(&key) || !in_batch.insert(key.clone()) {
                    continue;
                }
                let (id, is_new) = self.upsert(tx, c, &key, now)?;
                if is_new {
                    added.push(DiscoveredRef {
                        id,
                        name: c.name.clone(),
                        path: c.path.clone(),
                        github: c.git.as_ref().is_some_and(crate::GitInfo::is_github),
                    });
                }
            }
            Ok(added)
        })?;
        self.seen
            .extend(batch.iter().map(|c| pathguard::key(Path::new(&c.path))));
        self.added += i64::try_from(added.len()).unwrap_or(i64::MAX);
        if !added.is_empty() {
            self.bus.publish(
                PROJECTS_DISCOVERED,
                ProjectsDiscovered {
                    run_id: self.run_id.clone(),
                    projects: added,
                },
            );
        }
        Ok(())
    }

    /// Inserts or refreshes the project of a candidate, its technologies
    /// and its Git identity. Returns its id and whether it is new.
    #[allow(clippy::too_many_lines, reason = "one row and its dependent tables")]
    pub(crate) fn upsert(
        &self,
        tx: &Transaction<'_>,
        c: &Candidate,
        key: &str,
        now: i64,
    ) -> Result<(String, bool), AppError> {
        let run = optional(&self.run_id);
        let is_git = i64::from(c.git.is_some());
        let (id, is_new) = match q::get_project_by_path_key(tx, key) {
            Ok(existing) => {
                q::update_discovered_project(
                    tx,
                    &q::UpdateDiscoveredProjectParams {
                        path: c.path.clone(),
                        is_git,
                        volume_id: optional(&c.volume_id),
                        last_modified_at: millis(c.last_activity),
                        last_seen_at: Some(now),
                        last_seen_run_id: run,
                        updated_at: now,
                        id: existing.id.clone(),
                    },
                )
                .db()?;
                (existing.id, false)
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                let id = Id::new().to_string();
                q::insert_discovered_project(
                    tx,
                    &q::InsertDiscoveredProjectParams {
                        id: id.clone(),
                        name: c.name.clone(),
                        path: c.path.clone(),
                        path_key: key.to_string(),
                        source: self.source.clone(),
                        is_git,
                        volume_id: optional(&c.volume_id),
                        last_modified_at: millis(c.last_activity),
                        last_seen_at: Some(now),
                        last_seen_run_id: run,
                        created_at: now,
                        updated_at: now,
                    },
                )
                .db()?;
                (id, true)
            }
            Err(e) => return Err(nexora_db::err(e)),
        };
        q::delete_project_technologies(tx, &id).db()?;
        for d in &c.technologies {
            q::insert_project_technology(
                tx,
                &q::InsertProjectTechnologyParams {
                    project_id: id.clone(),
                    technology: d.technology.to_string(),
                    source_file: optional(&d.file),
                    confidence: if d.strength == Strength::Weak { 0.5 } else { 1.0 },
                },
            )
            .db()?;
        }
        q::set_workspace_kind(
            tx,
            &q::SetWorkspaceKindParams {
                kind: optional(&c.workspace.kind),
                id: id.clone(),
            },
        )
        .db()?;
        q::delete_project_modules(tx, &id).db()?;
        for module in &c.workspace.modules {
            q::insert_project_module(
                tx,
                &q::InsertProjectModuleParams {
                    project_id: id.clone(),
                    path: module.clone(),
                },
            )
            .db()?;
        }
        if !c.parent.is_empty() {
            let parent = pathguard::clean(&c.parent)?;
            q::set_project_parent(
                tx,
                &q::SetProjectParentParams {
                    parent_key: Some(pathguard::key(&parent)),
                    id: id.clone(),
                },
            )
            .db()?;
        }
        match &c.git {
            None => q::delete_git_repository(tx, &id).db()?,
            Some(g) => {
                let repo_id = q::upsert_git_repository(
                    tx,
                    &q::UpsertGitRepositoryParams {
                        id: Id::new().to_string(),
                        project_id: id.clone(),
                        kind: c.kind.as_str().to_string(),
                        git_dir: g.git_dir.clone(),
                        common_dir: optional(&g.common_dir),
                        head_branch: optional(&g.head.branch),
                        head_commit: optional(&g.head.commit),
                        is_detached: i64::from(g.head.detached),
                        config_includes: i64::from(g.includes),
                        last_activity_at: millis(c.last_activity),
                        origin_hash: optional(&g.origin_hash),
                    },
                )
                .db()?;
                q::delete_git_remotes(tx, &repo_id).db()?;
                insert_remotes(tx, &repo_id, &g.remotes)?;
            }
        }
        Ok((id, is_new))
    }

    /// Flags the projects of the completed roots that were not seen and
    /// whose folder no longer exists. A folder that still exists (now
    /// excluded, or unreadable) keeps its project: nothing is ever deleted.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn mark_missing(&self, roots: &[Root]) -> Result<Vec<String>, AppError> {
        if roots.is_empty() {
            return Ok(Vec::new());
        }
        let unseen = self
            .db
            .read(|conn| q::list_unseen_active_projects(conn, Some(&self.run_id)).db())?;
        let missing: Vec<String> = unseen
            .into_iter()
            .filter(|p| {
                roots
                    .iter()
                    .any(|r| pathguard::within(Path::new(&r.path), Path::new(&p.path)))
            })
            .filter(|p| {
                std::fs::symlink_metadata(&p.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            })
            .map(|p| p.id)
            .collect();
        if missing.is_empty() {
            return Ok(missing);
        }
        let now = unix_millis(self.clock.now());
        self.db.write(|tx| {
            for id in &missing {
                q::set_project_status(
                    tx,
                    &q::SetProjectStatusParams {
                        status: "missing".into(),
                        updated_at: now,
                        id: id.clone(),
                    },
                )
                .db()?;
            }
            Ok(())
        })?;
        self.bus
            .publish(PROJECTS_MISSING, ProjectsMissing { ids: missing.clone() });
        info!(count = missing.len(), "projects missing");
        Ok(missing)
    }
}

/// Saves the remotes of a repository.
pub(crate) fn insert_remotes(
    tx: &Transaction<'_>,
    repo_id: &str,
    remotes: &[RemoteInfo],
) -> Result<(), AppError> {
    for r in remotes {
        let p = &r.parsed;
        q::insert_git_remote(
            tx,
            &q::InsertGitRemoteParams {
                id: Id::new().to_string(),
                repository_id: repo_id.to_string(),
                name: r.name.clone(),
                fetch_url: r.fetch_url.clone(),
                push_url: optional(&r.push_url),
                provider: p.provider.as_str().to_string(),
                host: optional(&p.host),
                owner: optional(&p.owner),
                repo_name: optional(&p.name),
                repo_key: optional(&p.key()),
                is_primary: i64::from(r.primary),
            },
        )
        .db()?;
    }
    Ok(())
}
