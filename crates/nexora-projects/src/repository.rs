//! Reads and changes the project catalogue. It never touches the files of a
//! project: removing a project only removes it from the catalogue.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nexora_core::clock::unix_millis;
use nexora_core::{AppError, Clock, ErrorCode, Id, pathguard};
use nexora_db::queries::projects as q;
use nexora_db::{Db, DbResultExt, Transaction};
use rusqlite::types::Value;

use crate::model::{
    Filter, GitSummary, Page, Project, Remote, Source, Status, Tag, Workspace, invalid_field, is_color,
    main_language,
};

/// The catalogue of projects.
#[derive(Clone, Debug)]
pub struct Repository {
    db: Arc<Db>,
    clock: Arc<dyn Clock>,
}

/// A JSON list for a `json_each` filter; empty means "any".
fn json_list<S: AsRef<str>>(values: impl IntoIterator<Item = S>) -> Value {
    let list: Vec<String> = values.into_iter().map(|v| v.as_ref().to_string()).collect();
    Value::Text(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
}

fn flag(b: bool) -> i64 {
    i64::from(b)
}

/// A trimmed optional text: `None` when empty.
fn optional(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn internal(e: serde_json::Error) -> AppError {
    AppError::internal(e)
}

/// A folder to add to the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewProject {
    /// Existing folder.
    pub path: String,
    /// Empty: the folder name.
    pub name: String,
    /// How it is added.
    pub source: Source,
    /// A Git repository.
    pub is_git: bool,
}

/// The fields of a project the user edits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    /// Display name.
    pub display_name: String,
    /// Description.
    pub description: String,
    /// Short notes shown on the overview.
    pub notes: String,
    /// Editor of this project, empty: the default one.
    pub editor: String,
    /// `#rrggbb`, empty: none.
    pub color: String,
    /// Icon name, empty: the language icon.
    pub icon: String,
}

const MAX_DISPLAY_NAME: usize = 120;
const MAX_DESCRIPTION: usize = 2000;
const MAX_NOTES: usize = 2000;
const MAX_EDITOR: usize = 500;
const MAX_ICON: usize = 64;

impl Metadata {
    fn validate(&self) -> Result<(), AppError> {
        let checks = [
            ("displayName", &self.display_name, MAX_DISPLAY_NAME),
            ("description", &self.description, MAX_DESCRIPTION),
            ("notes", &self.notes, MAX_NOTES),
            ("editor", &self.editor, MAX_EDITOR),
            ("icon", &self.icon, MAX_ICON),
        ];
        for (field, value, max) in checks {
            if value.trim().chars().count() > max || value.contains('\0') {
                return Err(invalid_field(field));
            }
        }
        let color = self.color.trim();
        if !color.is_empty() && !is_color(color) {
            return Err(invalid_field("color"));
        }
        Ok(())
    }
}

/// A tag with the number of its projects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagInfo {
    /// The tag.
    pub tag: Tag,
    /// Its projects.
    pub projects: i64,
}

/// Longest tag name, in characters.
const MAX_TAG_NAME: usize = 40;

/// Most projects changed by one call.
pub const MAX_BATCH: usize = 1000;

fn clean_tag(name: &str, color: &str) -> Result<(String, String), AppError> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_TAG_NAME {
        return Err(invalid_field("name"));
    }
    let color = color.trim().to_lowercase();
    if !color.is_empty() && !is_color(&color) {
        return Err(invalid_field("color"));
    }
    Ok((name, color))
}

/// What happened to a project. The interface translates it: no sentence
/// is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityKind {
    /// Opened in an editor or the file explorer.
    Opened,
    /// A terminal was opened in the project.
    Terminal,
    /// A commit.
    Commit,
}

impl ActivityKind {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Opened => "opened",
            ActivityKind::Terminal => "terminal",
            ActivityKind::Commit => "commit",
        }
    }
}

/// How long the activity is kept.
pub const ACTIVITY_RETENTION: Duration = Duration::from_hours(90 * 24);

/// One event of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    /// Identifier.
    pub id: String,
    /// `opened`, `terminal`, `commit`.
    pub kind: String,
    /// Such as the editor or the shell.
    pub params: BTreeMap<String, String>,
    /// Unix milliseconds.
    pub occurred_at: i64,
}

impl Repository {
    /// The catalogue stored in `db`.
    #[must_use]
    pub fn new(db: Arc<Db>, clock: Arc<dyn Clock>) -> Self {
        Self { db, clock }
    }

    fn now(&self) -> i64 {
        unix_millis(self.clock.now())
    }

    /// One page of the projects matching `filter`, favorites first, then by
    /// name.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn list(&self, filter: Filter) -> Result<Page, AppError> {
        let f = filter.normalized()?;
        let to_i64 = |n: usize| i64::try_from(n).map_err(|_| invalid_field("limit"));
        let mut params = q::ListProjectsParams {
            id: Value::Text(f.id.clone()),
            statuses: json_list(f.statuses.iter().map(|s| s.as_str())),
            text: Value::Text(f.text.clone()),
            favorites_only: Value::Integer(flag(f.favorites_only)),
            volume_id: Value::Text(f.volume_id.clone()),
            tags: json_list(&f.tags),
            languages: json_list(&f.languages),
            technologies: json_list(&f.technologies),
            github: Value::Integer(f.github.map_or(-1, flag)),
            github_or_manual: Value::Integer(flag(f.github_or_manual)),
            git_states: json_list(f.git_states.iter().map(|s| s.as_str())),
            page_offset: to_i64(f.offset)?,
            page_limit: to_i64(f.limit)?,
        };
        let rows = self.db.read(|c| q::list_projects(c, &params).db())?;
        let mut page = Page {
            items: Vec::with_capacity(rows.len()),
            total: 0,
            offset: f.offset,
            limit: f.limit,
        };
        for row in rows {
            page.total = usize::try_from(row.total).unwrap_or_default();
            page.items.push(from_row(row)?);
        }
        if page.items.is_empty() && f.offset > 0 {
            // Past the end: count without the offset.
            params.page_offset = 0;
            params.page_limit = 1;
            let rows = self.db.read(|c| q::list_projects(c, &params).db())?;
            if let Some(row) = rows.first() {
                page.total = usize::try_from(row.total).unwrap_or_default();
            }
        }
        Ok(page)
    }

    /// One project, whatever its status.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (empty id), `NOT_FOUND`.
    pub fn get(&self, id: &str) -> Result<Project, AppError> {
        if id.is_empty() {
            return Err(invalid_field("id"));
        }
        let page = self.list(Filter {
            id: id.to_string(),
            all_statuses: true,
            limit: 1,
            ..Filter::default()
        })?;
        page.items
            .into_iter()
            .next()
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))
    }

    /// Adds a folder to the catalogue and returns the new project.
    ///
    /// # Errors
    ///
    /// The errors of `pathguard::clean`, `INVALID_ARGUMENT` (a drive root),
    /// `PATH_NOT_FOUND`, `CONFLICT` (already in the catalogue).
    pub fn create(&self, new: &NewProject) -> Result<Project, AppError> {
        let clean = pathguard::clean(&new.path)?;
        if clean.parent().is_none() {
            return Err(invalid_field("path"));
        }
        if !clean.is_dir() {
            return Err(AppError::new(ErrorCode::PathNotFound).param("path", clean.display().to_string()));
        }
        let name = match new.name.trim() {
            "" => folder_name(&clean),
            name => name.to_string(),
        };
        let id = Id::new().as_str().to_string();
        let now = self.now();
        let params = q::InsertProjectParams {
            id: id.clone(),
            name,
            path: clean.display().to_string(),
            path_key: pathguard::key(&clean),
            source: new.source.as_str().to_string(),
            is_git: flag(new.is_git),
            created_at: now,
            updated_at: now,
        };
        self.db.write(|tx| q::insert_project(tx, &params).db())?;
        self.get(&id)
    }

    /// Replaces the editable metadata of a project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`.
    pub fn update(&self, id: &str, metadata: &Metadata) -> Result<(), AppError> {
        metadata.validate()?;
        let params = q::UpdateProjectMetadataParams {
            display_name: optional(&metadata.display_name),
            description: optional(&metadata.description),
            editor_override: optional(&metadata.editor),
            color: optional(&metadata.color.to_lowercase()),
            icon: optional(&metadata.icon),
            short_notes: optional(&metadata.notes),
            updated_at: self.now(),
            id: id.to_string(),
        };
        self.exec(|tx| q::update_project_metadata(tx, &params))
    }

    /// Marks a project as favorite, or not.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn set_favorite(&self, id: &str, favorite: bool) -> Result<(), AppError> {
        let params = q::SetProjectFavoriteParams {
            is_favorite: flag(favorite),
            updated_at: self.now(),
            id: id.to_string(),
        };
        self.exec(|tx| q::set_project_favorite(tx, &params))
    }

    /// Archives, hides or restores (active) a project. A project that is
    /// missing or on an unplugged drive cannot change status.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (another status), `NOT_FOUND`.
    pub fn set_status(&self, id: &str, status: Status) -> Result<(), AppError> {
        if !matches!(status, Status::Active | Status::Archived | Status::Hidden) {
            return Err(invalid_field("status"));
        }
        let params = q::SetProjectUserStatusParams {
            status: status.as_str().to_string(),
            updated_at: self.now(),
            id: id.to_string(),
        };
        self.exec(|tx| q::set_project_user_status(tx, &params))
    }

    /// Deletes a project from the catalogue with its derived data (Git
    /// state, technologies, tags). The folder on the disk is left untouched.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn remove(&self, id: &str) -> Result<(), AppError> {
        self.exec(|tx| q::remove_project(tx, id))
    }

    /// Runs a single-row change; no row changed is `NOT_FOUND`.
    fn exec(&self, f: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<usize>) -> Result<(), AppError> {
        self.db.write(|tx| match f(tx).db()? {
            0 => Err(AppError::new(ErrorCode::NotFound)),
            _ => Ok(()),
        })
    }

    /// The tags, by name, with their number of projects.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list_tags(&self) -> Result<Vec<TagInfo>, AppError> {
        let rows = self.db.read(|c| q::list_tags(c).db())?;
        Ok(rows
            .into_iter()
            .map(|t| TagInfo {
                tag: Tag {
                    id: t.id,
                    name: t.name,
                    color: t.color,
                },
                projects: t.projects,
            })
            .collect())
    }

    /// Creates a tag, or returns the existing one with the same name (case
    /// ignored).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn create_tag(&self, name: &str, color: &str) -> Result<Tag, AppError> {
        let (name, color) = clean_tag(name, color)?;
        self.db.write(|tx| {
            match q::get_tag_id_by_name(tx, &name) {
                Ok(id) => return Ok(Tag { id, name, color }),
                Err(rusqlite::Error::QueryReturnedNoRows) => {}
                Err(e) => return Err(nexora_db::err(e)),
            }
            let tag = Tag {
                id: Id::new().as_str().to_string(),
                name,
                color,
            };
            let params = q::InsertTagParams {
                id: tag.id.clone(),
                name: tag.name.clone(),
                color: optional(&tag.color),
            };
            q::insert_tag(tx, &params).db()?;
            Ok(tag)
        })
    }

    /// Renames or recolours a tag, for every project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `TAG_NAME_TAKEN` (merge them instead), `NOT_FOUND`.
    pub fn update_tag(&self, id: &str, name: &str, color: &str) -> Result<(), AppError> {
        let (name, color) = clean_tag(name, color)?;
        self.db.write(|tx| {
            if let Ok(other) = q::get_tag_id_by_name(tx, &name)
                && other != id
            {
                return Err(AppError::new(ErrorCode::TagNameTaken).param("name", name.clone()));
            }
            let params = q::UpdateTagParams {
                name: name.clone(),
                color: optional(&color),
                id: id.to_string(),
            };
            match q::update_tag(tx, &params).db()? {
                0 => Err(AppError::new(ErrorCode::NotFound).param("tag", id)),
                _ => Ok(()),
            }
        })
    }

    /// Deletes a tag and removes it from its projects.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`.
    pub fn delete_tag(&self, id: &str) -> Result<(), AppError> {
        self.exec(|tx| q::delete_tag(tx, id))
    }

    /// Gives the projects of `source` the tag `target`, then deletes
    /// `source`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (same tag), `NOT_FOUND`.
    pub fn merge_tags(&self, source: &str, target: &str) -> Result<(), AppError> {
        if source == target {
            return Err(invalid_field("target"));
        }
        self.db.write(|tx| {
            let params = q::MoveTagProjectsParams {
                target: target.to_string(),
                source: source.to_string(),
            };
            q::move_tag_projects(tx, &params).db()?;
            nexora_db::queries::tasks::move_tag_tasks(tx, target, source).db()?;
            nexora_db::queries::notes::move_tag_notes(tx, target, source).db()?;
            match q::delete_tag(tx, source).db()? {
                0 => Err(AppError::new(ErrorCode::NotFound).param("tag", source)),
                _ => Ok(()),
            }
        })
    }

    /// Adds (or removes, with `add` false) a tag to projects.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (no project or more than [`MAX_BATCH`]).
    pub fn tag_projects(&self, project_ids: &[String], tag_id: &str, add: bool) -> Result<(), AppError> {
        if project_ids.is_empty() || project_ids.len() > MAX_BATCH {
            return Err(invalid_field("projectIds"));
        }
        self.db.write(|tx| {
            for id in project_ids {
                if add {
                    let params = q::AddProjectTagParams {
                        project_id: id.clone(),
                        tag_id: tag_id.to_string(),
                    };
                    q::add_project_tag(tx, &params).db()?;
                } else {
                    let params = q::RemoveProjectTagParams {
                        project_id: id.clone(),
                        tag_id: tag_id.to_string(),
                    };
                    q::remove_project_tag(tx, &params).db()?;
                }
            }
            Ok(())
        })
    }

    /// Writes an event of a project.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn record_activity(
        &self,
        project_id: &str,
        kind: ActivityKind,
        params: &BTreeMap<String, String>,
    ) -> Result<(), AppError> {
        let data = serde_json::to_string(params).map_err(internal)?;
        let row = q::InsertActivityParams {
            id: Id::new().as_str().to_string(),
            kind: kind.as_str().to_string(),
            project_id: Some(project_id.to_string()),
            summary: kind.as_str().to_string(),
            metadata_json: Some(data),
            occurred_at: self.now(),
        };
        self.db.write(|tx| q::insert_activity(tx, &row).db())
    }

    /// The latest events of a project, newest first (`limit` out of 1..=200
    /// is 50).
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list_activity(&self, project_id: &str, limit: usize) -> Result<Vec<Activity>, AppError> {
        let limit = if (1..=200).contains(&limit) { limit } else { 50 };
        let params = q::ListProjectActivityParams {
            project_id: Some(project_id.to_string()),
            limit: i64::try_from(limit).unwrap_or(50),
        };
        let rows = self.db.read(|c| q::list_project_activity(c, &params).db())?;
        Ok(rows
            .into_iter()
            .map(|row| Activity {
                id: row.id,
                kind: row.kind,
                params: serde_json::from_str(&row.metadata_json).unwrap_or_default(),
                occurred_at: row.occurred_at,
            })
            .collect())
    }

    /// Deletes the events older than [`ACTIVITY_RETENTION`] and returns how
    /// many.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn purge_activity(&self) -> Result<usize, AppError> {
        let before = unix_millis(self.clock.now() - ACTIVITY_RETENTION);
        self.db.write(|tx| q::purge_activity(tx, before).db())
    }

    /// Records that a project was opened (editor, file explorer).
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors.
    pub fn mark_opened(&self, id: &str, params: &BTreeMap<String, String>) -> Result<(), AppError> {
        let row = q::SetProjectOpenedParams {
            last_opened_at: Some(self.now()),
            id: id.to_string(),
        };
        self.exec(|tx| q::set_project_opened(tx, &row))?;
        self.record_activity(id, ActivityKind::Opened, params)
    }
}

/// The last component of a folder.
pub(crate) fn folder_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn from_row(row: q::ListProjectsRow) -> Result<Project, AppError> {
    let mut technologies: Vec<String> = serde_json::from_str(&row.technologies_json).map_err(internal)?;
    technologies.sort();
    let tags: Vec<Tag> = serde_json::from_str(&row.tags_json).map_err(internal)?;
    let primary = row.primary_language.unwrap_or_default();
    let language = main_language(
        &primary,
        row.detected_language.as_deref().unwrap_or_default(),
        &technologies,
    );
    let workspace = if row.workspace_kind.is_empty() {
        Workspace::default()
    } else {
        Workspace {
            kind: row.workspace_kind,
            modules: serde_json::from_str(&row.modules_json).map_err(internal)?,
        }
    };
    let git = (!row.repo_kind.is_empty()).then(|| GitSummary {
        kind: row.repo_kind,
        branch: row.head_branch.unwrap_or_default(),
        commit: row.head_commit.unwrap_or_default(),
        detached: row.is_detached == 1,
        unborn: row.is_unborn == 1,
        upstream: row.upstream.unwrap_or_default(),
        has_ahead_behind: row.ahead.is_some() && row.behind.is_some(),
        ahead: row.ahead.unwrap_or_default(),
        behind: row.behind.unwrap_or_default(),
        staged: row.staged_count,
        unstaged: row.unstaged_count,
        untracked: row.untracked_count,
        conflicts: row.conflict_count,
        checked_at: row.status_checked_at.unwrap_or_default(),
        error_code: row.status_error.unwrap_or_default(),
        last_commit_at: row.last_commit_at.unwrap_or_default(),
        last_commit_subject: row.last_commit_subject.unwrap_or_default(),
        last_commit_author: row.last_commit_author.unwrap_or_default(),
    });
    let remote = (!row.provider.is_empty()).then_some(Remote {
        provider: row.provider,
        host: row.host,
        owner: row.owner,
        repo: row.repo_name,
        clones: row.clones,
    });
    Ok(Project {
        id: row.id,
        name: row.name,
        display_name: row.display_name.unwrap_or_default(),
        path: row.path,
        description: row.description.unwrap_or_default(),
        primary_language: primary,
        language,
        technologies,
        tags,
        source: Source::parse(&row.source),
        status: Status::parse(&row.status),
        favorite: row.is_favorite == 1,
        is_git: row.is_git == 1,
        volume_id: row.volume_id.unwrap_or_default(),
        created_at: row.created_at,
        last_opened_at: row.last_opened_at.unwrap_or_default(),
        last_modified_at: row.last_modified_at.unwrap_or_default(),
        submodules: row.submodules,
        notes: row.short_notes.unwrap_or_default(),
        editor: row.editor_override.unwrap_or_default(),
        color: row.color.unwrap_or_default(),
        icon: row.icon.unwrap_or_default(),
        parent_id: row.parent_project_id.unwrap_or_default(),
        workspace,
        git,
        remote,
    })
}
