//! The language servers of the projects: which ones the user allows, and
//! what they find, for the views.

use std::collections::{BTreeMap, HashMap};
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use nexora_core::{AppError, Bus, EventName};
use nexora_lsp::{Changed, Custom, Servers};
use nexora_process::Runner;
use nexora_settings::Registry;
use nexora_settings::definitions as keys;

use crate::folders::Folders;
use crate::projects::Projects;

/// The state of a server or the problems of a file changed. Payload:
/// [`nexora_lsp::Changed`].
pub const CODE_CHANGED: EventName = EventName::new("code.changed");

/// The language servers, for the views.
#[derive(Clone)]
pub struct CodeHelp {
    servers: Servers,
    settings: Arc<Registry>,
    projects: Projects,
    folders: Folders,
    roots: Arc<Mutex<HashMap<String, Option<PathBuf>>>>,
}

impl std::fmt::Debug for CodeHelp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeHelp").finish_non_exhaustive()
    }
}

impl Deref for CodeHelp {
    type Target = Servers;

    fn deref(&self) -> &Servers {
        &self.servers
    }
}

/// The servers of the setting: `lua: lua-language-server; zig, zon:
/// "C:\zls\zls.exe" --flag`.
fn customs(setting: &str) -> Vec<Custom> {
    setting
        .split(';')
        .filter_map(|part| {
            let (extensions, command) = part.split_once(':')?;
            let mut words = words(command).into_iter();
            Some(Custom {
                extensions: extensions
                    .split(',')
                    .map(|e| e.trim().trim_start_matches('.').to_string())
                    .filter(|e| !e.is_empty())
                    .collect(),
                program: words.next()?,
                args: words.collect(),
            })
        })
        .filter(|c| !c.extensions.is_empty())
        .collect()
}

/// The words of a command line; quotes keep the spaces.
fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut quoted, mut inside) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                if !inside {
                    out.push(String::new());
                    inside = true;
                }
            }
            c if c.is_whitespace() && !quoted => inside = false,
            c => {
                if !inside {
                    out.push(String::new());
                    inside = true;
                }
                if let Some(word) = out.last_mut() {
                    word.push(c);
                }
            }
        }
    }
    out
}

impl CodeHelp {
    /// The servers of the projects of `projects`.
    #[must_use]
    pub fn new(
        runner: Arc<Runner>,
        settings: Arc<Registry>,
        projects: Projects,
        folders: Folders,
        bus: Bus,
    ) -> Self {
        let servers = Servers::new(runner, move |change: Changed| bus.publish(CODE_CHANGED, change));
        let this = Self {
            servers,
            settings,
            projects,
            folders,
            roots: Arc::default(),
        };
        this.read_settings();
        this
    }

    /// Reads the servers of the user again.
    pub fn read_settings(&self) {
        self.servers
            .set_custom(customs(&self.settings.string(keys::EDITOR_LANGUAGE_SERVERS)));
    }

    /// The folder of a project, on this computer: the programs of Windows
    /// are not started on the files of a Linux distribution.
    fn root(&self, project: &str) -> Option<PathBuf> {
        let mut roots = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        roots
            .entry(project.to_string())
            .or_insert_with(|| {
                let path = match self.folders.path(project) {
                    Some(path) => path,
                    None => self.projects.repository().get(project).ok()?.path,
                };
                (!path.starts_with(r"\\")).then(|| PathBuf::from(path))
            })
            .clone()
    }

    /// The name of the server that could help with a file.
    #[must_use]
    pub fn server_for(&self, project: &str, path: &str) -> Option<String> {
        self.root(project).and_then(|_| self.servers.name_for(path))
    }

    fn choices(&self) -> BTreeMap<String, bool> {
        serde_json::from_str(&self.settings.string(keys::EDITOR_TRUSTED)).unwrap_or_default()
    }

    /// Whether the user allows the servers for a project; `None`: not asked
    /// yet.
    #[must_use]
    pub fn allowed(&self, project: &str) -> Option<bool> {
        self.choices().get(project).copied()
    }

    /// Allows the servers for a project, or stops them.
    ///
    /// # Errors
    ///
    /// Those of the settings.
    pub fn allow(&self, project: &str, on: bool) -> Result<(), AppError> {
        let mut choices = self.choices();
        choices.insert(project.to_string(), on);
        let text = serde_json::to_string(&choices).map_err(AppError::internal)?;
        self.settings
            .set(&[(keys::EDITOR_TRUSTED, serde_json::json!(text))])?;
        if !on {
            self.servers.stop(Some(project));
        }
        Ok(())
    }

    /// Shows a file to its server, when the user allows it. Tells whether it
    /// was.
    #[must_use]
    pub fn show(&self, project: &str, path: &str, text: &str) -> bool {
        if self.allowed(project) != Some(true) || self.servers.name_for(path).is_none() {
            return false;
        }
        let Some(root) = self.root(project) else {
            return false;
        };
        self.servers.open(project, &root, path, text);
        true
    }

    /// The path in the project of a file found by a server; `None` outside.
    #[must_use]
    pub fn inside(&self, project: &str, path: &std::path::Path) -> Option<String> {
        nexora_lsp::inside(&self.root(project)?, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_are_read_from_the_setting() {
        let read = customs(r#"lua: lua-ls; .zig, zon: "C:\my tools\zls.exe" --a "b c"; ; bad; x:"#);
        assert_eq!(read.len(), 2);
        assert_eq!((read[0].program.as_str(), read[0].args.len()), ("lua-ls", 0));
        assert_eq!(read[1].extensions, ["zig", "zon"]);
        assert_eq!(read[1].program, r"C:\my tools\zls.exe");
        assert_eq!(read[1].args, ["--a", "b c"]);
    }
}
