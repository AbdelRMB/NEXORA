//! What the notes keep between sessions, in `notes-view.json`: the place
//! shown and how a note is shown. A missing or damaged file gives the
//! defaults; an unknown code is ignored.

use std::path::{Path, PathBuf};

use nexora_notes::{Folder, Note};

/// How the text of a note is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Its source.
    #[default]
    Edit,
    /// Its source and its preview.
    Split,
    /// Its preview.
    Preview,
}

impl Mode {
    pub(crate) const ALL: [Self; 3] = [Self::Edit, Self::Split, Self::Preview];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Split => "split",
            Self::Preview => "preview",
        }
    }

    pub(crate) fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == code)
    }
}

/// Which notes are listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Place {
    #[default]
    All,
    Favorites,
    /// A folder and those inside.
    Folder(String),
    Trash,
}

impl Place {
    pub(crate) fn id(&self) -> String {
        match self {
            Self::All => "all".into(),
            Self::Favorites => "favorites".into(),
            Self::Folder(id) => format!("folder:{id}"),
            Self::Trash => "trash".into(),
        }
    }

    pub(crate) fn parse(id: &str) -> Self {
        match id {
            "favorites" => Self::Favorites,
            "trash" => Self::Trash,
            other => other
                .strip_prefix("folder:")
                .map_or(Self::All, |id| Self::Folder(id.to_string())),
        }
    }

    /// The folder where a note created here goes.
    pub(crate) fn folder(&self) -> Option<String> {
        match self {
            Self::Folder(id) => Some(id.clone()),
            _ => None,
        }
    }
}

/// The state kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NotesState {
    pub(crate) place: Place,
    pub(crate) mode: Mode,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Saved {
    place: String,
    mode: String,
}

impl NotesState {
    /// The file of the page, or of the tab of a project.
    pub(crate) fn file(data: &Path, project: bool) -> PathBuf {
        data.join(if project {
            "notes-project-view.json"
        } else {
            "notes-view.json"
        })
    }

    pub(crate) fn load(path: &Path) -> Self {
        let saved: Saved = std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let place = Place::parse(&saved.place);
        Self {
            // The trash is never where one starts.
            place: if place == Place::Trash { Place::All } else { place },
            mode: Mode::parse(&saved.mode).unwrap_or_default(),
        }
    }

    /// Writes the state atomically.
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(&Saved {
            place: self.place.id(),
            mode: self.mode.as_str().into(),
        })?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

/// Whether the folder `id` is `root` or inside it.
pub(crate) fn within(folders: &[Folder], id: &str, root: &str) -> bool {
    let mut at = Some(id);
    // Folders have few levels: a damaged loop ends there.
    for _ in 0..=folders.len() {
        match at {
            Some(id) if id == root => return true,
            Some(id) => {
                at = folders
                    .iter()
                    .find(|f| f.id == id)
                    .and_then(|f| f.parent_id.as_deref());
            }
            None => return false,
        }
    }
    false
}

/// Each folder with its whole name (`Work / API`), in the order of the tree.
pub(crate) fn paths(folders: &[Folder]) -> Vec<(String, String)> {
    fn add(folders: &[Folder], parent: Option<&str>, before: &str, out: &mut Vec<(String, String)>) {
        for f in folders.iter().filter(|f| f.parent_id.as_deref() == parent) {
            let path = if before.is_empty() {
                f.name.clone()
            } else {
                format!("{before} / {}", f.name)
            };
            out.push((f.id.clone(), path.clone()));
            add(folders, Some(&f.id), &path, out);
        }
    }
    let mut out = Vec::new();
    add(folders, None, "", &mut out);
    out
}

/// `title`, or `title 2`, `title 3`… when a note has it: a link must lead to
/// one note.
pub(crate) fn free_title(title: &str, notes: &[Note]) -> String {
    let key = |t: &str| nexora_notes::links::key(t);
    let taken: std::collections::HashSet<String> = notes.iter().map(|n| key(&n.title)).collect();
    std::iter::once(title.to_string())
        .chain((2..=notes.len() + 2).map(|n| format!("{title} {n}")))
        .find(|t| !taken.contains(&key(t)))
        .unwrap_or_else(|| title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = NotesState::file(dir.path(), false);
        assert_eq!(NotesState::load(&file), NotesState::default());
        let mut state = NotesState {
            place: Place::Folder("f1".into()),
            mode: Mode::Split,
        };
        state.save(&file).unwrap();
        assert_eq!(NotesState::load(&file), state);
        state.place = Place::Trash;
        state.save(&file).unwrap();
        assert_eq!(NotesState::load(&file).place, Place::All);
    }

    #[test]
    fn folders_are_named_from_the_root() {
        let folder = |id: &str, parent: Option<&str>| Folder {
            id: id.into(),
            parent_id: parent.map(Into::into),
            name: id.to_uppercase(),
        };
        let all = [folder("a", None), folder("b", Some("a")), folder("c", None)];
        let names: Vec<String> = paths(&all).into_iter().map(|(_, p)| p).collect();
        assert_eq!(names, ["A", "A / B", "C"]);
        assert!(within(&all, "b", "a") && within(&all, "a", "a") && !within(&all, "a", "b"));
    }

    #[test]
    fn a_new_title_is_free() {
        let note = |title: &str| Note {
            title: title.into(),
            ..Note::default()
        };
        assert_eq!(free_title("Note", &[]), "Note");
        assert_eq!(free_title("Note", &[note("note"), note("Note 2")]), "Note 3");
    }
}
