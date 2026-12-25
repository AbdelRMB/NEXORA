//! Keeps the data of the user the same on several computers, and shares
//! chosen things with a team, through a folder ([`nexora_sync`]). What
//! comes from another computer is checked like a file, and never brings a
//! command, a path or a secret.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use nexora_core::{AppError, Bus, Clock, ErrorCode, EventName, SystemClock};
use nexora_db::queries::settings::list_settings;
use nexora_db::{Db, DbResultExt, tags};
use nexora_jobs::{Scheduler, Task};
use nexora_projects::{Project, Status};
use nexora_settings::{Registry, definitions, exchange};
use nexora_sync::{Arrival, Item, Key, Known, Local, Role, Space, Spaces, Synced};
use nexora_workspaces::Rules;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::notes::NOTES_CHANGED;
use crate::projects::Projects;
use crate::snippets::SNIPPETS_CHANGED;
use crate::tasks::TASKS_CHANGED;
use crate::workspaces::WorkspaceService;

/// The spaces changed, or one was synchronized.
pub const SYNC_CHANGED: EventName = EventName::new("sync.changed");

/// How often the folders are looked at.
const EVERY: Duration = Duration::from_mins(2);

const SETTING: &str = "setting";
const NOTE: &str = "note";
const SNIPPET: &str = "snippet";
const TASK: &str = "task";
const WORKSPACE: &str = "workspace";

/// What can be shared with a team.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared {
    /// A note: its title and its text.
    Note,
    /// A snippet.
    Snippet,
    /// A workspace: its name, its color, its projects and its rules.
    Workspace,
}

impl Shared {
    const fn kind(self) -> &'static str {
        match self {
            Shared::Note => NOTE,
            Shared::Snippet => SNIPPET,
            Shared::Workspace => WORKSPACE,
        }
    }
}

/// How the last synchronization of a space went.
pub type Outcome = Arc<Result<Synced, AppError>>;

/// The settings that depend on the computer.
const OF_COMPUTER: &[&str] = &[definitions::START_WITH_SYSTEM, definitions::SCALE];

/// The synchronization for the views and the periodic work.
#[derive(Clone)]
pub struct Sync {
    spaces: Spaces,
    data: Arc<Data>,
    bus: Bus,
    outcomes: Arc<Mutex<HashMap<String, Outcome>>>,
}

impl std::fmt::Debug for Sync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sync").finish_non_exhaustive()
    }
}

/// What the synchronization reads and writes.
struct Data {
    db: Arc<Db>,
    settings: Arc<Registry>,
    notes: nexora_notes::Repository,
    snippets: nexora_snippets::Repository,
    tasks: nexora_tasks::Repository,
    projects: Projects,
    workspaces: WorkspaceService,
}

/// What the service needs.
#[derive(Clone, Debug)]
pub struct Deps {
    /// The database.
    pub db: Arc<Db>,
    /// The vault, for the keys.
    pub store: Arc<nexora_secrets::Store>,
    /// The settings.
    pub settings: Arc<Registry>,
    /// The projects.
    pub projects: Projects,
    /// The workspaces.
    pub workspaces: WorkspaceService,
    /// Where changes are told.
    pub bus: Bus,
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

impl Sync {
    /// The synchronization of the data of `deps`.
    #[must_use]
    pub fn new(deps: Deps) -> Self {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let db = deps.db;
        Self {
            spaces: Spaces::new(db.clone(), deps.store, clock.clone()),
            data: Arc::new(Data {
                notes: nexora_notes::Repository::new(db.clone(), clock.clone()),
                snippets: nexora_snippets::Repository::new(db.clone(), clock.clone()),
                tasks: nexora_tasks::Repository::new(db.clone(), clock),
                settings: deps.settings,
                projects: deps.projects,
                workspaces: deps.workspaces,
                db,
            }),
            bus: deps.bus,
            outcomes: Arc::default(),
        }
    }

    /// The spaces, with how their last synchronization went since NEXORA
    /// started.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn list(&self) -> Result<Vec<(Space, Option<Outcome>)>, AppError> {
        let spaces = self.spaces.list()?;
        let outcomes = self.outcomes.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(spaces
            .into_iter()
            .map(|s| {
                let outcome = outcomes.get(&s.id).cloned();
                (s, outcome)
            })
            .collect())
    }

    /// Makes a space in a folder, or joins the one that is there with its
    /// key, then synchronizes it.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`name`, `folder`, `key`), `CONFLICT`, `SYNC_*`,
    /// database and vault errors.
    pub fn join(&self, role: Role, name: &str, folder: &str, key: &str) -> Result<Space, AppError> {
        let key = (!key.trim().is_empty()).then(|| Key::parse(key)).transpose()?;
        let space = self.spaces.join(role, name, Path::new(folder), key)?;
        self.sync(&space);
        Ok(space)
    }

    /// The key of a space, as text to copy.
    ///
    /// # Errors
    ///
    /// `SYNC_KEY`, vault errors.
    pub fn key(&self, space: &str) -> Result<nexora_secrets::Secret, AppError> {
        Ok(self.spaces.key(space)?.text())
    }

    /// Leaves a space; the data stay.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database and vault errors.
    pub fn leave(&self, space: &str) -> Result<(), AppError> {
        self.spaces.leave(space)?;
        self.bus.publish(SYNC_CHANGED, ());
        Ok(())
    }

    /// Forgets another computer of a space.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `SYNC_FOLDER`.
    pub fn forget(&self, space: &str, device: &str) -> Result<(), AppError> {
        self.spaces.forget(space, device)?;
        self.sync_all()
    }

    /// The teams, with whether a thing is shared with each.
    ///
    /// # Errors
    ///
    /// Database errors.
    pub fn teams(&self, what: Shared, id: &str) -> Result<Vec<(Space, bool)>, AppError> {
        let mut teams = self.spaces.list()?;
        teams.retain(|s| s.role == Role::Team);
        if teams.is_empty() {
            return Ok(Vec::new());
        }
        let with = self.spaces.shared_with(what.kind(), id)?;
        Ok(teams
            .into_iter()
            .map(|s| {
                let on = with.contains(&s.id);
                (s, on)
            })
            .collect())
    }

    /// Shares a thing with a team, or stops: the others keep their copy.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, database errors, then those of the synchronization.
    pub fn share(&self, space: &str, what: Shared, id: &str, on: bool) -> Result<(), AppError> {
        self.spaces.share(space, what.kind(), id, on)?;
        self.sync_all()
    }

    /// Synchronizes every space.
    ///
    /// # Errors
    ///
    /// Database errors; how each went is told by [`Self::list`].
    pub fn sync_all(&self) -> Result<(), AppError> {
        for space in self.spaces.list()? {
            self.sync(&space);
        }
        Ok(())
    }

    fn sync(&self, space: &Space) {
        let local = View {
            data: &self.data,
            role: space.role,
            catalogue: Vec::new(),
        };
        let outcome = local
            .with_catalogue()
            .and_then(|local| self.spaces.sync(&space.id, &device_name(), &local));
        if let Ok(done) = &outcome {
            self.told(&done.kinds);
        }
        if let Err(e) = &outcome {
            tracing::warn!(code = %e.code(), "synchronization failed");
        }
        let mut outcomes = self.outcomes.lock().unwrap_or_else(PoisonError::into_inner);
        outcomes.insert(space.id.clone(), Arc::new(outcome));
        drop(outcomes);
        self.bus.publish(SYNC_CHANGED, ());
    }

    /// Tells the views what other computers changed.
    fn told(&self, kinds: &[String]) {
        for kind in kinds {
            match kind.as_str() {
                NOTE => self.bus.publish(NOTES_CHANGED, ()),
                SNIPPET => self.bus.publish(SNIPPETS_CHANGED, ()),
                TASK => self.bus.publish(TASKS_CHANGED, ()),
                // The settings and the workspaces tell it themselves.
                _ => {}
            }
        }
        if kinds.iter().any(|k| k != SETTING) {
            // Tags may have been made.
            self.bus.publish(crate::projects::CATALOGUE_CHANGED, ());
        }
    }

    /// Synchronizes from time to time.
    pub(crate) fn schedule(&self, scheduler: &Scheduler) {
        let this = self.clone();
        scheduler
            .add(Task::new("sync", || EVERY, move |_| this.sync_all()).first_delay(Duration::from_secs(15)));
    }
}

/// A thing as it is written: its project is named in the way every
/// computer understands.
#[derive(Deserialize, Serialize)]
struct Wire<T> {
    #[serde(flatten)]
    what: T,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
}

/// A note of a team.
#[derive(Deserialize, Serialize)]
struct TeamNote {
    title: String,
    body: String,
}

/// A snippet of a team.
#[derive(Deserialize, Serialize)]
struct TeamSnippet {
    title: String,
    language: String,
    #[serde(default)]
    description: String,
    code: String,
}

/// A workspace of a team: no layout, no terminal, no command, no folder.
#[derive(Deserialize, Serialize)]
struct TeamWorkspace {
    name: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    projects: Vec<String>,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    owners: Vec<String>,
    #[serde(default)]
    tags: Vec<(String, String)>,
}

/// How a project is named on every computer: by its remote, else by the
/// name of its folder.
fn reference(project: &Project) -> String {
    match &project.remote {
        Some(r) if !r.repo.is_empty() => format!("{}/{}/{}", r.host, r.owner, r.repo).to_lowercase(),
        _ => {
            let folder = Path::new(&project.path).file_name().unwrap_or_default();
            format!("folder:{}", folder.to_string_lossy().to_lowercase())
        }
    }
}

fn read<T: DeserializeOwned>(data: &Json) -> Result<T, AppError> {
    T::deserialize(data).map_err(|e| AppError::new(ErrorCode::InvalidArgument).with_cause(e.to_string()))
}

fn write(data: &impl Serialize) -> Result<Json, AppError> {
    serde_json::to_value(data).map_err(AppError::internal)
}

/// The data, seen by a space.
struct View<'a> {
    data: &'a Data,
    role: Role,
    catalogue: Vec<Project>,
}

/// The project of a thing: how it is written, and whether it is missing
/// here.
struct Placed {
    project: Option<String>,
    missing: bool,
}

impl View<'_> {
    fn with_catalogue(mut self) -> Result<Self, AppError> {
        self.catalogue = self.data.projects.catalogue()?;
        Ok(self)
    }

    fn named(&self, reference: &str) -> Option<&Project> {
        let mut found: Vec<&Project> = self
            .catalogue
            .iter()
            .filter(|p| self::reference(p) == reference)
            .collect();
        found.sort_by_key(|p| p.status != Status::Active);
        found.first().copied()
    }

    fn reference_of(&self, id: &str) -> Option<String> {
        self.catalogue.iter().find(|p| p.id == id).map(reference)
    }

    /// The project of a thing that is here. One that was missing and came
    /// since is given back: the thing goes in it with `file`.
    fn place(
        &self,
        thing: (&str, &str),
        here: Option<&str>,
        known: &Known,
        file: impl FnOnce(&str) -> Result<(), AppError>,
    ) -> Result<Placed, AppError> {
        let (kind, id) = thing;
        let here = here.and_then(|p| self.reference_of(p));
        let missing = known.unplaced(kind, id).first();
        let (None, Some(missing)) = (&here, missing) else {
            return Ok(Placed {
                project: here,
                missing: false,
            });
        };
        let found = self.named(missing);
        if let Some(project) = found {
            file(&project.id)?;
        }
        Ok(Placed {
            project: Some(missing.clone()),
            missing: found.is_none(),
        })
    }

    /// The project of a thing that comes.
    fn arrive(&self, project: Option<&String>) -> (Option<&Project>, Placed) {
        let found = project.and_then(|p| self.named(p));
        let placed = Placed {
            project: project.cloned(),
            missing: project.is_some() && found.is_none(),
        };
        (found, placed)
    }

    fn item(
        kind: &'static str,
        id: &str,
        changed: i64,
        what: impl Serialize,
        placed: Placed,
    ) -> Result<Item, AppError> {
        Ok(Item {
            kind,
            id: id.to_string(),
            changed,
            unplaced: placed
                .project
                .iter()
                .filter(|_| placed.missing)
                .cloned()
                .collect(),
            data: write(&Wire {
                what,
                project: placed.project,
            })?,
        })
    }

    fn settings(&self) -> Result<Vec<Item>, AppError> {
        let times: HashMap<String, i64> = self
            .data
            .db
            .read(|c| list_settings(c).db())?
            .into_iter()
            .map(|s| (s.key, s.updated_at))
            .collect();
        let changed = exchange::changed(&self.data.settings);
        Ok(changed
            .into_iter()
            .filter(|(key, _)| !OF_COMPUTER.contains(key))
            .map(|(key, data)| Item {
                kind: SETTING,
                id: key.to_string(),
                data,
                changed: times.get(key).copied().unwrap_or_default(),
                unplaced: Vec::new(),
            })
            .collect())
    }

    fn note(&self, note: nexora_notes::portable::Outgoing, known: &Known) -> Result<Item, AppError> {
        let project = note.project_id.as_deref();
        let placed = self.place((NOTE, &note.id), project, known, |project| {
            self.data
                .notes
                .receive(&note.id, Some(project), &note.note, note.updated_at)
        })?;
        self.note_as(&note.id, note.updated_at, note.note, placed)
    }

    fn note_as(
        &self,
        id: &str,
        changed: i64,
        note: nexora_notes::portable::Portable,
        placed: Placed,
    ) -> Result<Item, AppError> {
        match self.role {
            Role::Mine => Self::item(NOTE, id, changed, note, placed),
            Role::Team => {
                let note = TeamNote {
                    title: note.title,
                    body: note.body,
                };
                Self::item(NOTE, id, changed, note, placed)
            }
        }
    }

    fn snippet(&self, snippet: nexora_snippets::portable::Outgoing, known: &Known) -> Result<Item, AppError> {
        let project = snippet.project_id.as_deref();
        let placed = self.place((SNIPPET, &snippet.id), project, known, |project| {
            let (id, at) = (&snippet.id, snippet.updated_at);
            self.data
                .snippets
                .receive(id, Some(project), &snippet.snippet, at)
        })?;
        self.snippet_as(&snippet.id, snippet.updated_at, snippet.snippet, placed)
    }

    fn snippet_as(
        &self,
        id: &str,
        changed: i64,
        snippet: nexora_snippets::portable::Portable,
        placed: Placed,
    ) -> Result<Item, AppError> {
        match self.role {
            Role::Mine => Self::item(SNIPPET, id, changed, snippet, placed),
            Role::Team => {
                let snippet = TeamSnippet {
                    title: snippet.title,
                    language: snippet.language,
                    description: snippet.description,
                    code: snippet.code,
                };
                Self::item(SNIPPET, id, changed, snippet, placed)
            }
        }
    }

    fn task(&self, task: nexora_tasks::portable::Outgoing, known: &Known) -> Result<Item, AppError> {
        let project = task.project_id.as_deref();
        let placed = self.place((TASK, &task.id), project, known, |project| {
            self.data
                .tasks
                .receive(&task.id, Some(project), &task.task, task.updated_at)
        })?;
        Self::item(TASK, &task.id, task.updated_at, task.task, placed)
    }

    /// A workspace. The projects that are `missing` on this computer stay
    /// in it; those that came since are added to it.
    fn workspace(&self, id: &str, missing: &[String]) -> Result<Option<Item>, AppError> {
        let workspace = match self.data.workspaces.get(id) {
            Err(e) if e.code() == ErrorCode::NotFound => return Ok(None),
            other => other?,
        };
        let came: Vec<String> = missing
            .iter()
            .filter_map(|p| self.named(p))
            .map(|p| p.id.clone())
            .collect();
        if !came.is_empty() {
            self.data.workspaces.set_projects(id, &came, true)?;
        }
        let unplaced: Vec<String> = missing
            .iter()
            .filter(|p| self.named(p).is_none())
            .cloned()
            .collect();
        let mut projects: Vec<String> = workspace
            .projects
            .iter()
            .filter_map(|id| self.reference_of(id))
            .chain(missing.iter().cloned())
            .collect();
        projects.sort();
        projects.dedup();
        let tags = self.data.projects.tags()?;
        let named = |id: &String| {
            tags.iter()
                .find(|t| &t.tag.id == id)
                .map(|t| (t.tag.name.clone(), t.tag.color.clone()))
        };
        let data = TeamWorkspace {
            name: workspace.name,
            color: workspace.color,
            projects,
            languages: workspace.rules.languages,
            owners: workspace.rules.owners,
            tags: workspace.rules.tags.iter().filter_map(named).collect(),
        };
        Ok(Some(Item {
            kind: WORKSPACE,
            id: id.to_string(),
            data: write(&data)?,
            changed: 0,
            unplaced,
        }))
    }

    fn put_note(&self, id: &str, data: &Json, at: i64) -> Result<Item, AppError> {
        let (note, project) = match self.role {
            Role::Mine => {
                let wire: Wire<nexora_notes::portable::Portable> = read(data)?;
                (wire.what, wire.project)
            }
            Role::Team => {
                let wire: Wire<TeamNote> = read(data)?;
                // How it is filed here is not the affair of the team.
                let mine = self.data.notes.outgoing(Some(id))?.pop().map(|n| n.note);
                let note = nexora_notes::portable::Portable {
                    title: wire.what.title,
                    body: wire.what.body,
                    ..mine.unwrap_or_else(|| nexora_notes::portable::Portable {
                        created_at: at,
                        ..Default::default()
                    })
                };
                (note, wire.project)
            }
        };
        let (project, placed) = self.arrive(project.as_ref());
        self.data
            .notes
            .receive(id, project.map(|p| p.id.as_str()), &note, at)?;
        let now = self.data.notes.outgoing(Some(id))?.pop();
        self.note_as(id, at, now.map_or(note, |n| n.note), placed)
    }

    fn put_snippet(&self, id: &str, data: &Json, at: i64) -> Result<Item, AppError> {
        let (snippet, project) = match self.role {
            Role::Mine => {
                let wire: Wire<nexora_snippets::portable::Portable> = read(data)?;
                (wire.what, wire.project)
            }
            Role::Team => {
                let wire: Wire<TeamSnippet> = read(data)?;
                let mine = self.data.snippets.outgoing(Some(id))?.pop().map(|n| n.snippet);
                let snippet = nexora_snippets::portable::Portable {
                    title: wire.what.title,
                    language: wire.what.language,
                    description: wire.what.description,
                    code: wire.what.code,
                    ..mine.unwrap_or_else(|| nexora_snippets::portable::Portable {
                        created_at: at,
                        ..Default::default()
                    })
                };
                (snippet, wire.project)
            }
        };
        let (project, placed) = self.arrive(project.as_ref());
        self.data
            .snippets
            .receive(id, project.map(|p| p.id.as_str()), &snippet, at)?;
        let now = self.data.snippets.outgoing(Some(id))?.pop();
        self.snippet_as(id, at, now.map_or(snippet, |n| n.snippet), placed)
    }

    fn put_task(&self, id: &str, data: &Json, arrival: Arrival) -> Result<Item, AppError> {
        let mut wire: Wire<nexora_tasks::portable::Portable> = read(data)?;
        if arrival.alone {
            wire.what.parent = None;
        }
        let (project, placed) = self.arrive(wire.project.as_ref());
        let project = project.map(|p| p.id.as_str());
        self.data.tasks.receive(id, project, &wire.what, arrival.at)?;
        let now = self.data.tasks.outgoing(Some(id))?.pop();
        Self::item(TASK, id, arrival.at, now.map_or(wire.what, |n| n.task), placed)
    }

    fn put_setting(&self, id: &str, data: &Json) -> Result<Option<Item>, AppError> {
        if !exchange::is_shared(id) || OF_COMPUTER.contains(&id) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "setting"));
        }
        self.data.settings.set(&[(id, data.clone())])?;
        Ok(self.settings()?.into_iter().find(|i| i.id == id))
    }

    fn put_workspace(&self, id: &str, data: &Json) -> Result<Option<Item>, AppError> {
        let wire: TeamWorkspace = read(data)?;
        let workspaces = &self.data.workspaces;
        let color =
            nexora_ui::theme::Rgb::parse(&wire.color).map_or_else(String::new, nexora_ui::theme::Rgb::to_hex);
        let before = match workspaces.get(id) {
            Err(e) if e.code() == ErrorCode::NotFound => {
                workspaces.create_as(id, &wire.name)?;
                None
            }
            other => Some(other?),
        };
        let icon = before.as_ref().map_or("", |b| b.icon.as_str());
        workspaces.update(id, &wire.name, icon, &color)?;
        let tags = self.data.db.write(|tx| tags::named(tx, &wire.tags))?;
        let rules = Rules {
            tags,
            languages: wire.languages,
            owners: wire.owners,
            folders: before.as_ref().map_or_default(|b| b.rules.folders.clone()),
        };
        workspaces.set_rules(id, &rules)?;
        let wanted: Vec<String> = wire
            .projects
            .iter()
            .filter_map(|p| self.named(p))
            .map(|p| p.id.clone())
            .collect();
        let gone: Vec<String> = before
            .map_or_default(|b| b.projects)
            .into_iter()
            .filter(|p| !wanted.contains(p))
            .collect();
        workspaces.set_projects(id, &gone, false)?;
        workspaces.set_projects(id, &wanted, true)?;
        let missing: Vec<String> = wire
            .projects
            .into_iter()
            .filter(|p| self.named(p).is_none())
            .collect();
        self.workspace(id, &missing)
    }
}

impl Local for View<'_> {
    fn items(&self, known: &Known) -> Result<Vec<Item>, AppError> {
        let mut items = Vec::new();
        match self.role {
            Role::Mine => {
                items.extend(self.settings()?);
                for note in self.data.notes.outgoing(None)? {
                    items.push(self.note(note, known)?);
                }
                for snippet in self.data.snippets.outgoing(None)? {
                    items.push(self.snippet(snippet, known)?);
                }
                for task in self.data.tasks.outgoing(None)? {
                    items.push(self.task(task, known)?);
                }
            }
            Role::Team => {
                for id in known.alive(NOTE) {
                    // One put in the trash is no longer shared.
                    for note in self.data.notes.outgoing(Some(id))? {
                        if note.note.deleted_at.is_none() {
                            items.push(self.note(note, known)?);
                        }
                    }
                }
                for id in known.alive(SNIPPET) {
                    for snippet in self.data.snippets.outgoing(Some(id))? {
                        items.push(self.snippet(snippet, known)?);
                    }
                }
                for id in known.alive(WORKSPACE) {
                    items.extend(self.workspace(id, known.unplaced(WORKSPACE, id))?);
                }
            }
        }
        Ok(items)
    }

    fn kinds(&self) -> &'static [&'static str] {
        match self.role {
            Role::Mine => &[SETTING, NOTE, SNIPPET, TASK],
            Role::Team => &[NOTE, SNIPPET, WORKSPACE],
        }
    }

    fn put(&self, kind: &str, id: &str, data: &Json, arrival: Arrival) -> Result<Option<Item>, AppError> {
        match kind {
            SETTING => self.put_setting(id, data),
            NOTE => self.put_note(id, data, arrival.at).map(Some),
            SNIPPET => self.put_snippet(id, data, arrival.at).map(Some),
            TASK => self.put_task(id, data, arrival).map(Some),
            WORKSPACE => self.put_workspace(id, data),
            _ => Err(AppError::new(ErrorCode::InvalidArgument).param("field", "kind")),
        }
    }

    fn remove(&self, kind: &str, id: &str) -> Result<(), AppError> {
        // Someone of the team no longer shares it: everyone keeps theirs.
        if self.role == Role::Team {
            return Ok(());
        }
        match kind {
            SETTING if exchange::is_shared(id) && self.data.settings.definition(id).is_some() => {
                self.data.settings.reset(&[id])
            }
            NOTE => self.data.notes.forget(id),
            SNIPPET => self.data.snippets.forget(id),
            TASK => self.data.tasks.forget(id),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
