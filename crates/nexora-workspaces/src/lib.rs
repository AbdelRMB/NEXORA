//! Workspaces: named groups of projects, chosen by hand or by rules (tag,
//! language, GitHub owner, folder), each with its own saved layout. A
//! workspace is a filter and a context: it copies no data, and removing
//! one removes no project, task or note. "All projects" always exists and
//! is not stored.

pub mod exchange;

use std::collections::HashSet;
use std::sync::Arc;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id};
use nexora_db::{Db, DbResultExt};
use nexora_projects::Project;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// The workspace of every project, never stored nor removed.
pub const ALL: &str = "all";
/// Characters of a name at most.
pub const MAX_NAME: usize = 60;

/// Rules that add projects to a workspace while they hold.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rules {
    /// Tag identifiers: a project with one of them.
    pub tags: Vec<String>,
    /// Languages (`rust`): a project of one of them.
    pub languages: Vec<String>,
    /// GitHub owners: a project whose remote belongs to one of them.
    pub owners: Vec<String>,
    /// Folders or drives (`D:\work`): a project inside one of them.
    pub folders: Vec<String>,
}

impl Rules {
    /// No rule.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.languages.is_empty() && self.owners.is_empty() && self.folders.is_empty()
    }

    /// Whether `project` meets one of the rules.
    #[must_use]
    pub fn matches(&self, project: &Project) -> bool {
        let tag = project.tags.iter().any(|t| self.tags.contains(&t.id));
        let language = !project.language.is_empty()
            && self
                .languages
                .iter()
                .any(|l| l.eq_ignore_ascii_case(&project.language));
        let owner = project
            .remote
            .as_ref()
            .is_some_and(|r| r.is_github() && self.owners.iter().any(|o| o.eq_ignore_ascii_case(&r.owner)));
        let folder = self.folders.iter().any(|f| inside(&project.path, f));
        tag || language || owner || folder
    }
}

/// Whether `path` is `folder` or inside it (case and separators ignored).
fn inside(path: &str, folder: &str) -> bool {
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let (path, folder) = (norm(path), norm(folder));
    !folder.is_empty() && (path == folder || path.starts_with(&format!("{folder}/")))
}

/// A workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    /// Its id; [`ALL`] for every project.
    pub id: String,
    /// Its name; empty for [`ALL`] (the interface names it).
    pub name: String,
    /// An icon name; empty for the default one.
    pub icon: String,
    /// `#rrggbb`; empty when none.
    pub color: String,
    /// The projects added by hand.
    pub projects: Vec<String>,
    /// The projects added while a rule holds.
    pub rules: Rules,
    /// The saved layout (JSON of the interface); empty when never saved.
    pub layout: String,
}

impl Workspace {
    /// The workspace of every project.
    #[must_use]
    pub fn all() -> Self {
        Self {
            id: ALL.to_string(),
            name: String::new(),
            icon: String::new(),
            color: String::new(),
            projects: Vec::new(),
            rules: Rules::default(),
            layout: String::new(),
        }
    }

    /// Whether it holds every project.
    #[must_use]
    pub fn is_all(&self) -> bool {
        self.id == ALL
    }

    /// Whether `project` belongs to it.
    #[must_use]
    pub fn has(&self, project: &Project) -> bool {
        self.is_all() || self.projects.contains(&project.id) || self.rules.matches(project)
    }

    /// The ids of its projects among `projects`.
    #[must_use]
    pub fn members(&self, projects: &[Project]) -> HashSet<String> {
        projects
            .iter()
            .filter(|p| self.has(p))
            .map(|p| p.id.clone())
            .collect()
    }
}

/// The workspaces in the database.
#[derive(Clone)]
pub struct Workspaces {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Workspaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workspaces").finish_non_exhaustive()
    }
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

fn clean_name(name: &str) -> Result<String, AppError> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(invalid("name"));
    }
    Ok(name)
}

fn json_error(e: serde_json::Error) -> AppError {
    AppError::new(ErrorCode::Internal).with_cause(e)
}

const COLUMNS: &str = "id, name, icon, color, rules_json, layout_json";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<(Workspace, String)> {
    let rules: String = r.get(4)?;
    Ok((
        Workspace {
            id: r.get(0)?,
            name: r.get(1)?,
            icon: r.get(2)?,
            color: r.get(3)?,
            projects: Vec::new(),
            rules: Rules::default(),
            layout: r.get(5)?,
        },
        rules,
    ))
}

fn projects_of(conn: &rusqlite::Connection, id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT project_id FROM workspace_projects WHERE workspace_id = ? ORDER BY project_id",
    )?;
    stmt.query_map(params![id], |r| r.get(0))?.collect()
}

impl Workspaces {
    /// The workspaces of `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// Every workspace in order, "All projects" first.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<Workspace>, AppError> {
        self.db.read(|c| {
            let mut stmt = c
                .prepare_cached(&format!(
                    "SELECT {COLUMNS} FROM workspaces ORDER BY position, name COLLATE NOCASE"
                ))
                .db()?;
            let rows: Vec<(Workspace, String)> =
                stmt.query_map([], row).db()?.collect::<Result<_, _>>().db()?;
            let mut out = vec![Workspace::all()];
            for (mut w, rules) in rows {
                w.rules = serde_json::from_str(&rules).unwrap_or_default();
                w.projects = projects_of(c, &w.id).db()?;
                out.push(w);
            }
            Ok(out)
        })
    }

    /// The workspace `id`; [`ALL`] gives "All projects".
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn get(&self, id: &str) -> Result<Workspace, AppError> {
        if id == ALL {
            return Ok(Workspace::all());
        }
        self.db.read(|c| {
            let found = c
                .prepare_cached(&format!("SELECT {COLUMNS} FROM workspaces WHERE id = ?"))
                .db()?
                .query_row(params![id], row)
                .optional()
                .db()?;
            let (mut w, rules) =
                found.ok_or_else(|| AppError::new(ErrorCode::NotFound).param("field", "workspace"))?;
            w.rules = serde_json::from_str(&rules).unwrap_or_default();
            w.projects = projects_of(c, &w.id).db()?;
            Ok(w)
        })
    }

    /// Creates a workspace at the end of the list.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (name), database errors.
    pub fn create(&self, name: &str) -> Result<String, AppError> {
        self.create_as(&Id::new().to_string(), name)
    }

    /// Creates the workspace `id`, which another computer made, at the end
    /// of the list.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (name, id), `CONFLICT`, database errors.
    pub fn create_as(&self, id: &str, name: &str) -> Result<String, AppError> {
        let name = clean_name(name)?;
        let id = Id::parse(id)?.to_string();
        let now = self.now();
        self.db.write(|tx| {
            let position: i64 = tx
                .query_row("SELECT COALESCE(MAX(position), 0) + 1 FROM workspaces", [], |r| {
                    r.get(0)
                })
                .db()?;
            tx.execute(
                "INSERT INTO workspaces (id, name, position, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
                params![id, name, position, now, now],
            )
            .db()?;
            Ok(())
        })?;
        Ok(id)
    }

    /// Renames a workspace and sets its icon and colour.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` ("All projects", name), database errors.
    pub fn update(&self, id: &str, name: &str, icon: &str, color: &str) -> Result<(), AppError> {
        if id == ALL {
            return Err(invalid("workspace"));
        }
        let name = clean_name(name)?;
        let now = self.now();
        self.db.write(|tx| {
            tx.execute(
                "UPDATE workspaces SET name = ?, icon = ?, color = ?, updated_at = ? WHERE id = ?",
                params![name, icon, color, now, id],
            )
            .db()
            .map(drop)
        })
    }

    /// Sets the rules of a workspace.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for "All projects", database errors.
    pub fn set_rules(&self, id: &str, rules: &Rules) -> Result<(), AppError> {
        if id == ALL {
            return Err(invalid("workspace"));
        }
        let json = serde_json::to_string(rules).map_err(json_error)?;
        let now = self.now();
        self.db.write(|tx| {
            tx.execute(
                "UPDATE workspaces SET rules_json = ?, updated_at = ? WHERE id = ?",
                params![json, now, id],
            )
            .db()
            .map(drop)
        })
    }

    /// Keeps the layout of a workspace ("All projects" keeps it in the
    /// layout file of the window).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn set_layout(&self, id: &str, layout: &str) -> Result<(), AppError> {
        if id == ALL {
            return Ok(());
        }
        self.db.write(|tx| {
            tx.execute(
                "UPDATE workspaces SET layout_json = ? WHERE id = ?",
                params![layout, id],
            )
            .db()
            .map(drop)
        })
    }

    /// Adds or removes projects by hand.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for "All projects", database errors.
    pub fn set_projects(&self, id: &str, projects: &[String], add: bool) -> Result<(), AppError> {
        if id == ALL {
            return Err(invalid("workspace"));
        }
        self.db.write(|tx| {
            for project in projects {
                if add {
                    tx.execute(
                        "INSERT INTO workspace_projects (workspace_id, project_id) VALUES (?, ?) ON CONFLICT DO NOTHING",
                        params![id, project],
                    )
                    .db()?;
                } else {
                    tx.execute(
                        "DELETE FROM workspace_projects WHERE workspace_id = ? AND project_id = ?",
                        params![id, project],
                    )
                    .db()?;
                }
            }
            Ok(())
        })
    }

    /// Removes a workspace; its projects, tasks and notes stay.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for "All projects", database errors.
    pub fn delete(&self, id: &str) -> Result<(), AppError> {
        if id == ALL {
            return Err(invalid("workspace"));
        }
        self.db.write(|tx| {
            tx.execute("DELETE FROM workspaces WHERE id = ?", params![id])
                .db()
                .map(drop)
        })
    }

    /// A copy of a workspace (projects, rules, layout) named `name`.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT`, database errors.
    pub fn duplicate(&self, id: &str, name: &str) -> Result<String, AppError> {
        let source = self.get(id)?;
        let copy = self.create(name)?;
        if !source.is_all() {
            self.update(&copy, name, &source.icon, &source.color)?;
            self.set_rules(&copy, &source.rules)?;
            self.set_projects(&copy, &source.projects, true)?;
            self.set_layout(&copy, &source.layout)?;
        }
        Ok(copy)
    }

    /// Puts the workspaces in the order of `ids`.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn reorder(&self, ids: &[String]) -> Result<(), AppError> {
        self.db.write(|tx| {
            for (i, id) in ids.iter().filter(|id| id.as_str() != ALL).enumerate() {
                let position = i64::try_from(i).unwrap_or(i64::MAX);
                tx.execute(
                    "UPDATE workspaces SET position = ? WHERE id = ?",
                    params![position, id],
                )
                .db()?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
