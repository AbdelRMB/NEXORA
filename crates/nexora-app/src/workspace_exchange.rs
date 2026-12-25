//! A workspace written to a file, and read from one: its projects are found
//! again by their folder or their remote. A startup command that comes from
//! a file is never approved, and nothing is run.

use std::path::Path;

use nexora_core::{AppError, ErrorCode};
use nexora_projects::Project;
use nexora_terminal::store::{Profile, Store};
use nexora_ui::theme::Rgb;
use nexora_workspaces::exchange::{Document, MAX_FILE, ProfileRef, ProjectRef, ShortcutRef};
use nexora_workspaces::{ALL, Rules};

use crate::layout::Layout;
use crate::nav::Route;
use crate::views::dashboard::layout::{self as dashboard, Shortcut};
use crate::workspaces::WorkspaceService;

/// What a file brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    /// The new workspace.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The projects that are not on this computer.
    pub missing: Vec<String>,
}

fn file_error(path: &Path, e: &std::io::Error) -> AppError {
    let code = if e.kind() == std::io::ErrorKind::NotFound {
        ErrorCode::NotFound
    } else {
        ErrorCode::Internal
    };
    AppError::new(code).param("path", path.to_string_lossy())
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// The place of a project in the document, added when it is not there yet.
fn place(doc: &mut Document, ids: &mut Vec<String>, catalogue: &[Project], id: &str) -> Option<usize> {
    if let Some(at) = ids.iter().position(|i| i == id) {
        return Some(at);
    }
    let project = catalogue.iter().find(|p| p.id == id)?;
    doc.projects.push(ProjectRef::of(project, false));
    ids.push(id.to_string());
    Some(ids.len() - 1)
}

fn profile_ref(p: Profile, project: Option<usize>) -> ProfileRef {
    ProfileRef {
        project,
        name: p.name,
        kind: p.kind,
        shell: p.shell_id,
        args: p.args,
        dir_mode: p.dir_mode,
        dir_value: p.dir_value,
        startup: p.startup,
        icon: p.icon,
        color: p.color,
    }
}

impl WorkspaceService {
    /// Writes a workspace to a file chosen by the user.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for "All projects", `NOT_FOUND`, `INTERNAL` (the
    /// file cannot be written), database errors.
    pub fn export(&self, id: &str, terminals: &Store, path: &Path) -> Result<(), AppError> {
        let text = self.document(id, terminals)?.write()?;
        std::fs::write(path, text).map_err(|e| file_error(path, &e))
    }

    fn document(&self, id: &str, terminals: &Store) -> Result<Document, AppError> {
        if id == ALL {
            return Err(invalid("workspace"));
        }
        let workspace = self.get(id)?;
        let catalogue = self.projects().catalogue()?;
        let tags = self.projects().tags()?;
        let mut doc = Document::named(&workspace.name);
        doc.icon.clone_from(&workspace.icon);
        doc.color.clone_from(&workspace.color);
        doc.rules = Rules {
            tags: workspace
                .rules
                .tags
                .iter()
                .filter_map(|id| tags.iter().find(|t| &t.tag.id == id))
                .map(|t| t.tag.name.clone())
                .collect(),
            ..workspace.rules.clone()
        };
        let mut ids = Vec::new();
        for project in catalogue.iter().filter(|p| workspace.projects.contains(&p.id)) {
            doc.projects.push(ProjectRef::of(project, true));
            ids.push(project.id.clone());
        }
        // The page shown is of this computer.
        doc.layout = serde_json::from_str::<Layout>(&workspace.layout)
            .ok()
            .and_then(|layout| {
                serde_json::to_value(Layout {
                    route: Route::default().path(),
                    ..layout
                })
                .ok()
            });
        let mut widgets = dashboard::Layout::load(&self.dashboard_file(id));
        for shortcut in widgets.take_shortcuts() {
            let (kind, target, project) = match shortcut {
                Shortcut::Project(id) => {
                    let Some(at) = place(&mut doc, &mut ids, &catalogue, &id) else {
                        continue;
                    };
                    ("project", String::new(), Some(at))
                }
                Shortcut::Page(page) => ("page", page, None),
                Shortcut::Url(url) => ("url", url, None),
                // They are of this computer.
                Shortcut::Command(_) | Shortcut::Note(_) => continue,
            };
            doc.shortcuts.push(ShortcutRef {
                kind: kind.to_string(),
                target,
                project,
            });
        }
        doc.dashboard = serde_json::to_value(widgets).ok();
        for profile in terminals.profiles("")? {
            doc.profiles.push(profile_ref(profile, None));
        }
        for project in catalogue.iter().filter(|p| workspace.has(p)) {
            for profile in terminals.profiles(&project.id)? {
                if profile.project_id == project.id {
                    let at = place(&mut doc, &mut ids, &catalogue, &project.id);
                    doc.profiles.push(profile_ref(profile, at));
                }
            }
        }
        Ok(doc)
    }

    /// Adds the workspace of a file, next to those that are there.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (what is wrong in the file), `NOT_FOUND`, database
    /// errors; then nothing is kept.
    pub fn import(&self, path: &Path, terminals: &Store) -> Result<Imported, AppError> {
        let size = std::fs::metadata(path).map_err(|e| file_error(path, &e))?.len();
        if size > MAX_FILE as u64 {
            return Err(invalid("size"));
        }
        let bytes = std::fs::read(path).map_err(|e| file_error(path, &e))?;
        let text = String::from_utf8(bytes).map_err(|_| invalid("format"))?;
        let doc = Document::parse(&text)?;
        let id = self.create(&doc.name)?;
        match self.fill(&id, &doc, terminals) {
            Ok(missing) => Ok(Imported {
                id,
                name: doc.name,
                missing,
            }),
            Err(e) => {
                let _ = self.delete(&id);
                Err(e)
            }
        }
    }

    /// Fills the new workspace `id`; the names of the projects not found.
    fn fill(&self, id: &str, doc: &Document, terminals: &Store) -> Result<Vec<String>, AppError> {
        let catalogue = self.projects().catalogue()?;
        let found: Vec<Option<&Project>> = doc.projects.iter().map(|p| p.find(&catalogue)).collect();
        let at = |place: Option<usize>| place.and_then(|i| found.get(i).copied().flatten());
        let members: Vec<String> = doc
            .projects
            .iter()
            .zip(&found)
            .filter(|(p, _)| p.member)
            .filter_map(|(_, found)| found.map(|f| f.id.clone()))
            .collect();
        self.set_projects(id, &members, true)?;
        self.set_rules(id, &self.local_rules(&doc.rules)?)?;
        let color = Rgb::parse(&doc.color).map_or_else(String::new, Rgb::to_hex);
        self.update(id, &doc.name, "", &color)?;
        let layout = doc
            .layout
            .clone()
            .and_then(|v| serde_json::from_value::<Layout>(v).ok());
        if let Some(layout) = layout.map(Layout::normalized) {
            let layout = Layout {
                route: Route::default().path(),
                ..layout
            };
            let json = serde_json::to_string(&layout).map_err(|e| AppError::internal(e.to_string()))?;
            self.keep_layout(id, &json)?;
        }
        let mut widgets = doc
            .dashboard
            .clone()
            .and_then(|v| serde_json::from_value::<dashboard::Layout>(v).ok())
            .unwrap_or_default()
            .normalized();
        widgets.take_shortcuts();
        for shortcut in &doc.shortcuts {
            let known = match shortcut.kind.as_str() {
                "project" => at(shortcut.project).map(|p| Shortcut::Project(p.id.clone())),
                kind => Shortcut::parse(kind, &shortcut.target)
                    .filter(|s| matches!(s, Shortcut::Page(_) | Shortcut::Url(_))),
            };
            if let Some(shortcut) = known {
                widgets.add_shortcut(shortcut);
            }
        }
        let file = self.dashboard_file(id);
        widgets.save(&file).map_err(|e| file_error(&file, &e))?;
        for profile in &doc.profiles {
            let project = at(profile.project);
            if profile.project.is_some() && project.is_none() {
                continue;
            }
            Self::add_profile(terminals, profile, project)?;
        }
        Ok(doc
            .projects
            .iter()
            .zip(&found)
            .filter(|(_, found)| found.is_none())
            .map(|(p, _)| p.name.chars().take(80).collect())
            .collect())
    }

    /// The rules with the tags of this computer; those it does not have are
    /// created.
    fn local_rules(&self, rules: &Rules) -> Result<Rules, AppError> {
        let known = self.projects().tags()?;
        let mut tags = Vec::new();
        for name in &rules.tags {
            let there = known.iter().find(|t| t.tag.name.eq_ignore_ascii_case(name));
            tags.push(match there {
                Some(t) => t.tag.id.clone(),
                None => self.projects().create_tag(name, &[])?.id,
            });
        }
        Ok(Rules {
            tags,
            ..rules.clone()
        })
    }

    /// Adds a terminal profile unless one of its name is there. One that is
    /// not valid here is left out.
    fn add_profile(terminals: &Store, p: &ProfileRef, project: Option<&Project>) -> Result<(), AppError> {
        let project_id = project.map_or_else(String::new, |p| p.id.clone());
        let there = terminals.profiles(&project_id)?;
        if there
            .iter()
            .any(|q| q.project_id == project_id && q.name.eq_ignore_ascii_case(&p.name))
        {
            return Ok(());
        }
        let profile = Profile {
            project_id,
            name: p.name.clone(),
            kind: p.kind.clone(),
            shell_id: p.shell.clone(),
            args: p.args.clone(),
            dir_mode: p.dir_mode.clone(),
            dir_value: p.dir_value.clone(),
            startup: p.startup.clone(),
            icon: p.icon.clone(),
            color: p.color.clone(),
            ..Profile::default()
        };
        match terminals.save_profile(profile) {
            Err(e) if e.code() == ErrorCode::InvalidArgument => {
                tracing::warn!(error = %e, "left out a terminal profile of the file");
                Ok(())
            }
            other => other.map(drop),
        }
    }
}
