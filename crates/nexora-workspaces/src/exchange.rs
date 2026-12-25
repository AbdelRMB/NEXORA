//! A workspace in a file, to take it to another computer: a JSON document
//! whose format has a version. The projects are named by their folder and
//! their remote, the tags by their name. Nothing secret is in it: the
//! variables of the terminal profiles stay on the computer.

use nexora_core::{AppError, ErrorCode};
use nexora_projects::Project;
use serde::{Deserialize, Serialize};

use crate::MAX_NAME;

/// What the document is.
const FORMAT: &str = "nexora.workspace";
/// Its version: a later one is refused.
const VERSION: u32 = 1;
/// Bytes of a document at most.
pub const MAX_FILE: usize = 2_000_000;
/// Projects, rules of a kind, shortcuts or profiles at most.
const MAX_ITEMS: usize = 2000;
/// Characters of a text at most.
const MAX_TEXT: usize = 4096;

/// A document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Document {
    format: String,
    version: u32,
    /// The name of the workspace.
    pub name: String,
    /// Its icon.
    pub icon: String,
    /// Its colour.
    pub color: String,
    /// Its rules; the tags by their name.
    pub rules: crate::Rules,
    /// The projects added by hand, and those the shortcuts and the profiles
    /// are about.
    pub projects: Vec<ProjectRef>,
    /// The layout (JSON of the interface).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<serde_json::Value>,
    /// The widgets of the dashboard, without the shortcuts (JSON of the
    /// interface).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dashboard: Option<serde_json::Value>,
    /// Its shortcuts.
    pub shortcuts: Vec<ShortcutRef>,
    /// The terminal profiles of its projects, and those of none.
    pub profiles: Vec<ProfileRef>,
}

/// A project of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectRef {
    /// Its name, to say which one is missing.
    pub name: String,
    /// Its folder.
    pub path: String,
    /// Its primary remote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteRef>,
    /// Added by hand to the workspace.
    pub member: bool,
}

/// A remote of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteRef {
    /// Host name.
    pub host: String,
    /// Owner.
    pub owner: String,
    /// Repository.
    pub repo: String,
}

/// A shortcut of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShortcutRef {
    /// What it opens.
    pub kind: String,
    /// Which one; empty for a project.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
    /// The project, by its place in the list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<usize>,
}

/// A terminal profile of a document, without its variables.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileRef {
    /// Its project, by its place in the list; none: every project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<usize>,
    /// Name.
    pub name: String,
    /// Kind.
    pub kind: String,
    /// Shell.
    pub shell: String,
    /// Arguments of the shell.
    pub args: String,
    /// How its folder is chosen.
    pub dir_mode: String,
    /// The folder.
    pub dir_value: String,
    /// The command typed at the start: to approve again.
    pub startup: String,
    /// Icon.
    pub icon: String,
    /// Colour.
    pub color: String,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

fn folder(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

impl RemoteRef {
    fn is(&self, project: &Project) -> bool {
        !self.repo.is_empty()
            && project.remote.as_ref().is_some_and(|r| {
                r.host.eq_ignore_ascii_case(&self.host)
                    && r.owner.eq_ignore_ascii_case(&self.owner)
                    && r.repo.eq_ignore_ascii_case(&self.repo)
            })
    }
}

impl ProjectRef {
    /// How a document names `project`.
    #[must_use]
    pub fn of(project: &Project, member: bool) -> Self {
        Self {
            name: project.title().to_string(),
            path: project.path.clone(),
            remote: project
                .remote
                .as_ref()
                .filter(|r| !r.repo.is_empty())
                .map(|r| RemoteRef {
                    host: r.host.clone(),
                    owner: r.owner.clone(),
                    repo: r.repo.clone(),
                }),
            member,
        }
    }

    /// The project of `catalogue` it is: the one in its folder, unless it
    /// has another remote; else one with its remote, of the same folder name
    /// first.
    #[must_use]
    pub fn find<'a>(&self, catalogue: &'a [Project]) -> Option<&'a Project> {
        let path = folder(&self.path);
        let there = catalogue
            .iter()
            .filter(|_| !path.is_empty())
            .find(|p| folder(&p.path) == path);
        let Some(remote) = &self.remote else {
            return there;
        };
        let name = |path: &str| path.rsplit('/').next().unwrap_or_default().to_string();
        there.filter(|p| remote.is(p)).or_else(|| {
            catalogue
                .iter()
                .filter(|p| remote.is(p))
                .min_by_key(|p| name(&folder(&p.path)) != name(&path))
        })
    }
}

impl Document {
    /// An empty document of this version, for the workspace `name`.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            format: FORMAT.to_string(),
            version: VERSION,
            name: name.to_string(),
            ..Self::default()
        }
    }

    /// The text of the document.
    ///
    /// # Errors
    ///
    /// `INTERNAL`.
    pub fn write(&self) -> Result<String, AppError> {
        serde_json::to_string_pretty(self).map_err(crate::json_error)
    }

    /// Reads and checks a document.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` with the field: `format` (not this kind of
    /// document), `version` (written by a later version), `size`, `name`.
    pub fn parse(text: &str) -> Result<Self, AppError> {
        if text.len() > MAX_FILE {
            return Err(invalid("size"));
        }
        let mut doc: Self =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid("format"))?;
        if doc.format != FORMAT {
            return Err(invalid("format"));
        }
        if doc.version > VERSION {
            return Err(invalid("version"));
        }
        let lists = [
            doc.projects.len(),
            doc.shortcuts.len(),
            doc.profiles.len(),
            doc.rules.tags.len(),
            doc.rules.languages.len(),
            doc.rules.owners.len(),
            doc.rules.folders.len(),
        ];
        let rules = [
            &doc.rules.tags,
            &doc.rules.languages,
            &doc.rules.owners,
            &doc.rules.folders,
        ];
        let long = |s: &String| s.chars().count() > MAX_TEXT;
        if lists.into_iter().any(|n| n > MAX_ITEMS) || rules.into_iter().flatten().any(long) {
            return Err(invalid("size"));
        }
        doc.name = doc
            .name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_NAME)
            .collect();
        if doc.name.is_empty() {
            return Err(invalid("name"));
        }
        Ok(doc)
    }
}
