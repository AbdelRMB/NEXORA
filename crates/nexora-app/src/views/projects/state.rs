//! What the Projects list keeps between sessions, in `projects-list.json`:
//! layout, filters (not the search text), sort, grouping and saved views.
//! A missing or damaged file gives the defaults.

use std::path::Path;

use super::catalog::{Criteria, GroupKey, Sort};

/// How the projects are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Rows with columns.
    #[default]
    List,
    /// Cards.
    Grid,
}

/// A named combination of filters, sort and grouping.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SavedView {
    /// Identifier.
    pub id: String,
    /// Name given by the user.
    pub name: String,
    /// Filters (without text).
    pub criteria: Criteria,
    /// Sort.
    pub sort: Sort,
    /// Grouping.
    pub group: GroupKey,
}

/// Longest name of a saved view, in characters.
pub const MAX_VIEW_NAME: usize = 60;

/// The state of the list.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ListState {
    /// Layout.
    pub layout: Layout,
    /// Filters.
    pub criteria: Criteria,
    /// Sort.
    pub sort: Sort,
    /// Grouping.
    pub group: GroupKey,
    /// Saved views.
    pub views: Vec<SavedView>,
}

impl ListState {
    /// The state saved in `path`, or the defaults.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice::<ListState>(&data).ok())
            .unwrap_or_default()
    }

    /// Writes the state atomically; the search text is not kept.
    ///
    /// # Errors
    ///
    /// I/O errors.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut kept = self.clone();
        kept.criteria.text.clear();
        let data = serde_json::to_vec_pretty(&kept)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Clears the filters, keeping the text and the status view.
    pub fn clear_filters(&mut self) {
        self.criteria = Criteria {
            text: std::mem::take(&mut self.criteria.text),
            view: self.criteria.view,
            ..Criteria::default()
        };
    }

    /// Saves the current filters, sort and grouping under `name` (replacing
    /// a view of the same name); `None` for an empty name.
    pub fn save_view(&mut self, name: &str, id: String) -> Option<&SavedView> {
        let name: String = name.trim().chars().take(MAX_VIEW_NAME).collect();
        if name.is_empty() {
            return None;
        }
        self.views.retain(|v| v.name != name);
        self.views.push(SavedView {
            id,
            name,
            criteria: Criteria {
                text: String::new(),
                ..self.criteria.clone()
            },
            sort: self.sort,
            group: self.group,
        });
        self.views.last()
    }

    /// Applies a saved view; false when it does not exist.
    pub fn apply_view(&mut self, id: &str) -> bool {
        let Some(view) = self.views.iter().find(|v| v.id == id).cloned() else {
            return false;
        };
        self.criteria = Criteria {
            text: std::mem::take(&mut self.criteria.text),
            ..view.criteria
        };
        self.sort = view.sort;
        self.group = view.group;
        true
    }

    /// Deletes a saved view.
    pub fn delete_view(&mut self, id: &str) {
        self.views.retain(|v| v.id != id);
    }
}

/// The last tab shown for each project, in `project-tabs.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TabMemory {
    tabs: std::collections::BTreeMap<String, String>,
}

/// Projects whose tab is remembered, at most.
const MAX_REMEMBERED: usize = 2000;

impl TabMemory {
    /// The memory saved in `path`, or an empty one.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice::<TabMemory>(&data).ok())
            .unwrap_or_default()
    }

    /// The tab last shown for `project`.
    #[must_use]
    pub fn get(&self, project: &str) -> Option<&str> {
        self.tabs.get(project).map(String::as_str)
    }

    /// Remembers `tab` for `project` and writes the file; false when
    /// nothing changed.
    pub fn remember(&mut self, path: &Path, project: &str, tab: &str) -> bool {
        if self.get(project) == Some(tab) {
            return false;
        }
        if self.tabs.len() >= MAX_REMEMBERED && !self.tabs.contains_key(project) {
            let first = self.tabs.keys().next().cloned();
            if let Some(first) = first {
                self.tabs.remove(&first);
            }
        }
        self.tabs.insert(project.to_string(), tab.to_string());
        let written = serde_json::to_vec(self)
            .map_err(std::io::Error::other)
            .and_then(|data| {
                let tmp = path.with_extension("json.tmp");
                std::fs::write(&tmp, data)?;
                std::fs::rename(&tmp, path)
            });
        if let Err(e) = written {
            tracing::warn!(error = %e, "cannot save the project tabs");
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{SortKey, StatusView};
    use super::*;

    #[test]
    fn state_survives_a_restart_without_the_search_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("projects-list.json");
        assert_eq!(ListState::load(&path), ListState::default());
        let mut state = ListState {
            layout: Layout::Grid,
            group: GroupKey::Language,
            ..ListState::default()
        };
        state.criteria.text = "api".into();
        state.criteria.favorites = true;
        state.save(&path).unwrap();
        let loaded = ListState::load(&path);
        assert_eq!(loaded.layout, Layout::Grid);
        assert!(loaded.criteria.favorites);
        assert_eq!(loaded.criteria.text, "");
        std::fs::write(&path, b"{oops").unwrap();
        assert_eq!(ListState::load(&path), ListState::default());
    }

    #[test]
    fn the_last_tab_of_each_project_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project-tabs.json");
        let mut memory = TabMemory::load(&path);
        assert_eq!(memory.get("p1"), None);
        assert!(memory.remember(&path, "p1", "settings"));
        assert!(!memory.remember(&path, "p1", "settings"));
        assert_eq!(TabMemory::load(&path).get("p1"), Some("settings"));
    }

    #[test]
    fn saved_views_replace_by_name_and_apply() {
        let mut state = ListState::default();
        state.criteria.recent = true;
        state.criteria.text = "x".into();
        state.sort.key = SortKey::Opened;
        assert!(state.save_view("  ", "v0".into()).is_none());
        state.save_view("Recent", "v1".into()).unwrap();
        state.save_view("Recent", "v2".into()).unwrap();
        assert_eq!(state.views.len(), 1);
        assert_eq!(state.views[0].criteria.text, "");
        state.clear_filters();
        state.sort = Sort::default();
        state.criteria.view = StatusView::Archived;
        assert!(state.apply_view("v2"));
        assert!(state.criteria.recent);
        assert_eq!(state.criteria.text, "x");
        assert_eq!(state.sort.key, SortKey::Opened);
        assert!(!state.apply_view("v1"));
        state.delete_view("v2");
        assert_eq!(state.views, Vec::new());
    }
}
