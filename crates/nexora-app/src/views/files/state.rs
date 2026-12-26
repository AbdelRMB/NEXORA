//! What the files view computes without drawing: the rows of the tree, the
//! Git state of the paths, the search of a name, and what is kept.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::SharedString;
use nexora_files::{Kind, Link, parent_of};
use nexora_git::Status;
use nexora_i18n::{Text, msg};
use nexora_widgets::IconName;
use nexora_widgets::tree::{TreeItem, TreeTint};

use crate::files::{Folder, Item};
use crate::views::git::model::{LetterTone, items_of, split_path, tone_of};
use crate::views::projects::catalog::fuzzy_match;

/// Results of a search at most.
pub(super) const MAX_RESULTS: usize = 200;
/// The section of the favourites. No path has a colon.
const FAVORITES: &str = "favorites:";
/// The row told when a folder is cut.
const MORE: &str = "more:";
/// Width of the tree, in pixels.
pub(super) const WIDTH: (f32, f32, f32) = (260.0, 180.0, 520.0);

/// What a row of the tree is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Node {
    /// A file or a folder of the project.
    Path(String),
    /// Nothing to open: the title of the favourites, the end of a folder cut.
    Title,
}

impl Node {
    pub(super) fn parse(id: &str) -> Self {
        let path = id.strip_prefix(FAVORITES).unwrap_or(id);
        if path.is_empty() || path.starts_with(MORE) {
            Self::Title
        } else {
            Self::Path(path.to_string())
        }
    }
}

/// The section of the favourites, open at first.
pub(super) fn favorites_id() -> SharedString {
    FAVORITES.into()
}

/// The Git state of the paths of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Marks {
    letters: HashMap<String, char>,
    /// Folders with a change somewhere inside.
    folders: HashSet<String>,
    /// The changed files, by path.
    pub(super) changed: Vec<String>,
    /// The project is a repository.
    pub(super) git: bool,
}

impl Marks {
    pub(super) fn of(status: Option<&Status>) -> Self {
        let Some(status) = status else {
            return Self::default();
        };
        let mut marks = Self {
            git: true,
            ..Self::default()
        };
        // A file staged then changed again keeps its later letter.
        for item in items_of(&status.entries, "") {
            let mut folder = parent_of(&item.path);
            while !folder.is_empty() && marks.folders.insert(folder.to_string()) {
                folder = parent_of(folder);
            }
            // A repository inside the project is given as a folder.
            if let Some(folder) = item.path.strip_suffix('/') {
                marks.letters.insert(folder.to_string(), item.letter);
            } else {
                marks.changed.push(item.path.clone());
                marks.letters.insert(item.path, item.letter);
            }
        }
        marks.changed.sort_unstable();
        marks.changed.dedup();
        marks
    }

    /// The letter of a changed file (`M`, `A`, `?`, `U`…).
    pub(super) fn letter(&self, path: &str) -> Option<char> {
        self.letters.get(path).copied()
    }

    fn mark(&self, item: TreeItem, path: &str) -> TreeItem {
        if let Some(letter) = self.letter(path) {
            item.detail(letter.to_string()).tint(tint_of(letter))
        } else if self.folders.contains(path) {
            item.detail("•").tint(TreeTint::Modified)
        } else {
            item
        }
    }
}

fn tint_of(letter: char) -> TreeTint {
    match tone_of(letter) {
        LetterTone::Added => TreeTint::Added,
        LetterTone::Modified => TreeTint::Modified,
        LetterTone::Deleted => TreeTint::Deleted,
        LetterTone::Renamed => TreeTint::Renamed,
        LetterTone::Conflict => TreeTint::Conflict,
    }
}

/// What the tree shows.
pub(super) struct Shown<'a> {
    pub(super) folders: &'a HashMap<String, Folder>,
    pub(super) marks: &'a Marks,
    pub(super) favorites: &'a [String],
    pub(super) state: &'a FilesState,
}

impl Shown<'_> {
    fn visible(&self, item: &Item) -> bool {
        (self.state.hidden || !item.entry.hidden) && (self.state.ignored || !item.ignored)
    }

    fn rows(&self, folder: &str) -> Vec<TreeItem> {
        let Some(content) = self.folders.get(folder) else {
            return Vec::new();
        };
        let mut rows: Vec<TreeItem> = content
            .items
            .iter()
            .filter(|i| self.visible(i))
            .map(|i| self.row(i))
            .collect();
        if content.truncated {
            rows.push(TreeItem::leaf(format!("{MORE}{folder}"), msg!("files-truncated")).pale(true));
        }
        rows
    }

    fn row(&self, item: &Item) -> TreeItem {
        let entry = &item.entry;
        let (id, label) = (entry.path.clone(), Text::data(entry.name.clone()));
        let row = match entry.kind {
            Kind::Folder if self.folders.contains_key(&entry.path) => {
                TreeItem::branch(id, label, self.rows(&entry.path)).icon(IconName::Folder)
            }
            Kind::Folder => TreeItem::lazy(id, label).icon(IconName::Folder),
            Kind::File => TreeItem::leaf(id, label).icon(if entry.link.is_some() {
                IconName::Link
            } else {
                icon_of(&entry.name)
            }),
        };
        let astray = matches!(entry.link, Some(Link::Outside | Link::Broken));
        self.marks.mark(row.pale(item.is_pale() || astray), &entry.path)
    }

    /// The favourites, then the project.
    pub(super) fn tree(&self) -> Vec<TreeItem> {
        let mut rows = Vec::new();
        if !self.favorites.is_empty() {
            let files = self
                .favorites
                .iter()
                .map(|path| {
                    let row = named(path, format!("{FAVORITES}{path}"));
                    self.marks.mark(row, path)
                })
                .collect();
            rows.push(TreeItem::branch(FAVORITES, msg!("files-favorites"), files).icon(IconName::Star));
        }
        rows.extend(self.rows(""));
        rows
    }
}

/// The icon of a file.
pub(crate) fn icon_of(name: &str) -> IconName {
    let ext = name
        .rsplit_once('.')
        .map_or(String::new(), |(_, e)| e.to_lowercase());
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" => IconName::Palette,
        "md" | "txt" | "rst" | "adoc" => IconName::TextQuote,
        "json" | "toml" | "yaml" | "yml" | "ini" | "xml" => IconName::Braces,
        "zip" | "7z" | "gz" | "tar" | "rar" => IconName::Archive,
        "pem" | "key" | "crt" | "pfx" | "env" => IconName::FileKey,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "java" | "c" | "h" | "cpp" | "hpp" | "cs" | "php"
        | "rb" | "swift" | "kt" | "html" | "css" | "scss" | "vue" | "svelte" | "sql" | "sh" | "ps1"
        | "bat" => IconName::FileCode2,
        _ => IconName::File,
    }
}

/// A file shown alone: its name, then its folder.
fn named(path: &str, id: String) -> TreeItem {
    let (folder, name) = split_path(path);
    let row = TreeItem::leaf(id, Text::data(name.to_string())).icon(icon_of(name));
    if folder.is_empty() {
        row
    } else {
        row.hint(folder.to_string())
    }
}

/// Files listed without their folders: the results of a search, the
/// changed files.
pub(super) fn flat(paths: &[String], marks: &Marks) -> Vec<TreeItem> {
    paths.iter().map(|p| marks.mark(named(p, p.clone()), p)).collect()
}

/// The files of `names` that `query` finds, best first: `*.rs` keeps an
/// extension; the rest is looked for in the name, then in the path.
pub(crate) fn find(names: &[String], query: &str) -> Vec<String> {
    let mut ends = Vec::new();
    let mut words = Vec::new();
    for word in query.split_whitespace() {
        match word.strip_prefix('*') {
            Some(end) if end.starts_with('.') => ends.push(end.to_lowercase()),
            _ => words.push(word),
        }
    }
    let text = words.join(" ").replace('\\', "/");
    let mut found: Vec<(i64, &String)> = names
        .iter()
        .filter(|name| {
            ends.is_empty() || {
                let name = name.to_lowercase();
                ends.iter().any(|end| name.ends_with(end.as_str()))
            }
        })
        .filter_map(|path| {
            let (_, name) = split_path(path);
            let in_name = fuzzy_match(&text, name).map(|m| m.score + 500);
            let score = in_name.max(fuzzy_match(&text, path).map(|m| m.score))?;
            Some((score, path))
        })
        .collect();
    found.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.len().cmp(&y.len())).then(x.cmp(y)));
    found.truncate(MAX_RESULTS);
    found.into_iter().map(|(_, path)| path.clone()).collect()
}

/// What is kept between sessions, in `files-view.json`. A missing or
/// damaged file gives the defaults.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct FilesState {
    /// Shows the hidden files.
    pub(crate) hidden: bool,
    /// Shows the files ignored by git, in dark grey. Not named `ignored` in
    /// the file: older versions wrote it there, hidden, without being asked.
    #[serde(rename = "showIgnored")]
    pub(crate) ignored: bool,
    /// Width of the tree.
    pub(crate) width: f32,
}

impl Default for FilesState {
    fn default() -> Self {
        Self {
            hidden: true,
            ignored: true,
            width: WIDTH.0,
        }
    }
}

impl FilesState {
    pub(crate) fn file(data: &Path) -> PathBuf {
        data.join("files-view.json")
    }

    pub(crate) fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    /// Writes the state atomically.
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

#[cfg(test)]
mod tests {
    use nexora_files::Entry;
    use nexora_git::parse_status;

    use super::*;

    fn item(path: &str, kind: Kind, ignored: bool) -> Item {
        let name = path.rsplit('/').next().unwrap().to_string();
        Item {
            entry: Entry {
                hidden: name.starts_with('.'),
                name,
                path: path.into(),
                kind,
                size: 1,
                modified: 1,
                link: None,
            },
            ignored,
        }
    }

    fn marks() -> Marks {
        let status = "1 .M N... 100644 100644 100644 a a src/ui/main.rs\0? new.txt\0? sub/repo/\0";
        Marks::of(Some(&parse_status(status.as_bytes()).unwrap()))
    }

    fn labels(rows: &[TreeItem], depth: usize, out: &mut Vec<String>) {
        for row in rows {
            let detail = row.detail.as_ref().map_or_default(|d| format!(" {d}"));
            let pale = if row.pale { " ~" } else { "" };
            out.push(format!("{}{}{detail}{pale}", "-".repeat(depth), row.id));
            labels(row.children.as_deref().unwrap_or_default(), depth + 1, out);
        }
    }

    #[test]
    fn the_tree_shows_the_state_of_git_and_hides_what_is_asked() {
        let folders = HashMap::from([
            (
                String::new(),
                Folder {
                    items: vec![
                        item("node_modules", Kind::Folder, true),
                        item("src", Kind::Folder, false),
                        item(".env", Kind::File, false),
                        item("new.txt", Kind::File, false),
                    ],
                    truncated: true,
                },
            ),
            (
                "src".to_string(),
                Folder {
                    items: vec![item("src/ui", Kind::Folder, false)],
                    truncated: false,
                },
            ),
        ]);
        let rows = |state: &FilesState, favorites: &[String]| {
            let mut out = Vec::new();
            let shown = Shown {
                folders: &folders,
                marks: &marks(),
                favorites,
                state,
            };
            labels(&shown.tree(), 0, &mut out);
            out
        };
        let mut state = FilesState::default();
        assert_eq!(
            rows(&state, &["src/ui/main.rs".into()]),
            [
                "favorites:",
                "-favorites:src/ui/main.rs M",
                "node_modules ~",
                "src •",
                "-src/ui •",
                ".env",
                "new.txt ?",
                "more: ~"
            ]
        );
        state.hidden = false;
        state.ignored = false;
        assert_eq!(rows(&state, &[]), ["src •", "-src/ui •", "new.txt ?", "more: ~"]);
        assert_eq!(Node::parse("favorites:a/b"), Node::Path("a/b".into()));
        assert_eq!(Node::parse("favorites:"), Node::Title);
        assert_eq!(Node::parse("more:src"), Node::Title);
        assert_eq!(marks().changed, ["new.txt", "src/ui/main.rs"]);
        assert_eq!(marks().letter("sub/repo"), Some('?'));
    }

    #[test]
    fn a_file_is_found_by_its_name_first() {
        let names: Vec<String> = ["docs/state/readme.md", "src/state.rs", "src/app/state.ts", "x.rs"]
            .map(String::from)
            .to_vec();
        assert_eq!(find(&names, "state")[..2], ["src/state.rs", "src/app/state.ts"]);
        assert_eq!(find(&names, "state").len(), 3);
        assert_eq!(find(&names, "*.rs"), ["x.rs", "src/state.rs"]);
        assert_eq!(find(&names, "*.RS stat"), ["src/state.rs"]);
        assert_eq!(find(&names, r"app\st"), ["src/app/state.ts"]);
        assert_eq!(find(&names, "zzz").len(), 0);
    }

    #[test]
    fn the_state_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = FilesState::file(dir.path());
        assert_eq!(FilesState::load(&file), FilesState::default());
        let state = FilesState {
            hidden: false,
            ignored: false,
            width: 300.0,
        };
        state.save(&file).unwrap();
        assert_eq!(FilesState::load(&file), state);
        // Written by an older version: what git ignores is shown.
        std::fs::write(&file, r#"{"hidden":false,"ignored":false,"width":300.0}"#).unwrap();
        assert!(FilesState::load(&file).ignored);
        std::fs::write(&file, "{").unwrap();
        assert_eq!(FilesState::load(&file), FilesState::default());
    }
}
