//! Notes in Markdown files, to keep, to share or to read elsewhere: one
//! file for each note, named after its title, in folders like those of the
//! notes. The tags, and a title that a file name cannot hold, are in a
//! header (`---`), as other applications write them.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};

use crate::folders::{MAX_DEPTH, MAX_NAME};
use crate::model::{Change, NewNote, Note};
use crate::repository::{MAX_BODY, MAX_TITLE, Repository};

/// Files read at once at most.
pub const MAX_FILES: usize = 5_000;
/// Characters of a file name at most, without its extension.
const MAX_STEM: usize = 120;
/// Characters of the name of a tag at most.
const MAX_TAG: usize = 40;

/// A file read, before it is written in the notes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct File {
    /// The folders it is in, outermost first.
    pub folders: Vec<String>,
    /// Title.
    pub title: String,
    /// Names of its tags.
    pub tags: Vec<String>,
    /// Markdown.
    pub body: String,
}

/// What the files chosen hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The notes read.
    pub files: Vec<File>,
    /// Files that are not text, too large, or over [`MAX_FILES`].
    pub skipped: usize,
}

fn file_error(path: &Path, e: &std::io::Error) -> AppError {
    let code = if e.kind() == std::io::ErrorKind::NotFound {
        ErrorCode::NotFound
    } else {
        ErrorCode::Internal
    };
    AppError::new(code).param("path", path.to_string_lossy())
}

/// A name Windows accepts for a file or a folder, close to `title`.
#[must_use]
pub fn file_stem(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(MAX_STEM)
        .collect();
    let clean = clean.trim().trim_end_matches(['.', ' ']);
    let device = clean.split('.').next().unwrap_or_default().trim().to_uppercase();
    let numbered = |prefix: &str| {
        device
            .strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.bytes().all(|b| b.is_ascii_digit()))
    };
    if clean.is_empty() {
        "-".into()
    } else if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT") {
        format!("_{clean}")
    } else {
        clean.to_string()
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The file of a note named `stem`.
#[must_use]
pub fn to_markdown(note: &Note, stem: &str) -> String {
    let mut header = String::new();
    if note.title != stem {
        let _ = writeln!(header, "title: {}", quoted(&note.title));
    }
    if !note.tags.is_empty() {
        let tags: Vec<_> = note.tags.iter().map(|t| quoted(&t.name)).collect();
        let _ = writeln!(header, "tags: [{}]", tags.join(", "));
    }
    // A text that starts like a header is kept from being read as one.
    if header.is_empty() && !note.body.starts_with("---") {
        return note.body.clone();
    }
    format!("---\n{header}---\n\n{}", note.body)
}

/// A value of a header, without its quotes.
fn plain(value: &str) -> String {
    let value = value.trim();
    if let Some(inside) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        let (mut out, mut escaped) = (String::new(), false);
        for c in inside.chars() {
            if c == '\\' && !escaped {
                escaped = true;
            } else {
                out.push(c);
                escaped = false;
            }
        }
        return out;
    }
    match value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        Some(inside) => inside.replace("''", "'"),
        None => value.to_string(),
    }
}

/// The values of `[a, "b, c"]`.
fn list(value: &str) -> Vec<String> {
    let inside = value.trim().trim_start_matches('[').trim_end_matches(']');
    let (mut items, mut item, mut quote, mut escaped) = (Vec::new(), String::new(), None, false);
    for c in inside.chars() {
        match quote {
            Some(q) => {
                if c == q && !escaped {
                    quote = None;
                }
                escaped = c == '\\' && !escaped;
            }
            None if c == ',' => {
                items.push(std::mem::take(&mut item));
                continue;
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
        }
        item.push(c);
    }
    items.push(item);
    items.iter().map(|i| plain(i)).filter(|i| !i.is_empty()).collect()
}

/// Reads a file named `stem`. A header with only a title and tags is taken
/// out of the text; one that says more stays in it.
#[must_use]
pub fn parse(stem: &str, text: &str) -> File {
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let (mut title, mut tags, mut body) = (None, Vec::new(), text.as_str());
    let header = text.strip_prefix("---\n").and_then(|rest| {
        if let Some(rest) = rest.strip_prefix("---\n") {
            return Some(("", rest));
        }
        rest.split_once("\n---\n")
            .or_else(|| rest.strip_suffix("\n---").map(|h| (h, "")))
    });
    if let Some((header, rest)) = header {
        let (mut only, mut in_tags) = (true, false);
        for line in header.lines().filter(|l| !l.trim().is_empty()) {
            if in_tags && let Some(tag) = line.trim_start().strip_prefix("- ") {
                tags.push(plain(tag));
                continue;
            }
            in_tags = false;
            match line.split_once(':') {
                Some(("title", value)) => title = Some(plain(value)),
                Some(("tags", value)) if value.trim().is_empty() => in_tags = true,
                Some(("tags", value)) => tags = list(value),
                _ => only = false,
            }
        }
        if only {
            body = rest.strip_prefix('\n').unwrap_or(rest);
        }
    }
    let clean = |t: &str| {
        let words = t.split_whitespace().collect::<Vec<_>>().join(" ");
        words.chars().take(MAX_TITLE).collect::<String>()
    };
    let title = title
        .map(|t| clean(&t))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| clean(stem));
    let mut seen = HashSet::new();
    let tags = tags
        .iter()
        .map(|t| clean(t.trim_start_matches('#')))
        .filter(|t| !t.is_empty() && t.chars().count() <= MAX_TAG && seen.insert(t.to_lowercase()))
        .collect();
    File {
        folders: Vec::new(),
        title: if title.is_empty() { "-".into() } else { title },
        tags,
        body: body.to_string(),
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

impl Files {
    fn read_file(&mut self, path: &Path, folders: &[String]) {
        let text = std::fs::metadata(path)
            .ok()
            .filter(|m| m.len() <= MAX_BODY as u64 && self.files.len() < MAX_FILES)
            .and_then(|_| std::fs::read_to_string(path).ok());
        let Some(text) = text else {
            self.skipped += 1;
            return;
        };
        let stem = path.file_stem().map_or_default(|s| s.to_string_lossy());
        let mut file = parse(&stem, &text);
        file.folders = folders.to_vec();
        self.files.push(file);
    }

    /// Folders hidden (`.git`, `.obsidian`) and links are not followed;
    /// what is too deep joins the last level.
    fn read_folder(&mut self, dir: &Path, folders: &mut Vec<String>, levels: usize) -> std::io::Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)?.filter_map(Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_file() && is_markdown(&path) {
                self.read_file(&path, folders);
            } else if kind.is_dir() && levels < 32 {
                let nested = folders.len() < MAX_DEPTH;
                if nested {
                    folders.push(name.chars().take(MAX_NAME).collect());
                }
                // A folder that cannot be read does not stop the others.
                if self.read_folder(&path, folders, levels + 1).is_err() {
                    self.skipped += 1;
                }
                if nested {
                    folders.pop();
                }
            }
        }
        Ok(())
    }

    /// Reads the files and the folders chosen by the user; nothing is
    /// written.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INTERNAL` when a folder chosen cannot be read.
    pub fn read(paths: &[PathBuf]) -> Result<Self, AppError> {
        let mut found = Self::default();
        for path in paths {
            if path.is_dir() {
                let mut folders: Vec<String> = path
                    .file_name()
                    .map(|n| n.to_string_lossy().chars().take(MAX_NAME).collect())
                    .into_iter()
                    .collect();
                found
                    .read_folder(path, &mut folders, 0)
                    .map_err(|e| file_error(path, &e))?;
            } else {
                found.read_file(path, &[]);
            }
        }
        Ok(found)
    }

    /// Every tag, once.
    #[must_use]
    pub fn tags(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.files
            .iter()
            .flat_map(|f| &f.tags)
            .filter(|t| seen.insert(t.to_lowercase()))
            .cloned()
            .collect()
    }
}

/// The names used in a folder written.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    /// `stem`, or `stem (2)`…, not used yet.
    fn free(&mut self, stem: &str) -> String {
        let mut name = stem.to_string();
        let mut n = 2;
        while !self.0.insert(name.to_lowercase()) {
            name = format!("{stem} ({n})");
            n += 1;
        }
        name
    }
}

impl Repository {
    /// Writes a note in the file chosen by the user.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INTERNAL` when the file cannot be written, database
    /// errors.
    pub fn export_note(&self, id: &str, path: &Path) -> Result<(), AppError> {
        let note = self.get(id)?;
        let stem = path.file_stem().map_or_default(|s| s.to_string_lossy());
        std::fs::write(path, to_markdown(&note, &stem)).map_err(|e| file_error(path, &e))
    }

    /// Writes the notes of a folder and of those inside (`None`: every
    /// note) in a new folder of `dir` called `name`; returns it and how
    /// many notes it has. Nothing is ever replaced.
    ///
    /// # Errors
    ///
    /// `INTERNAL` when a file cannot be written, database errors.
    pub fn export_folder(
        &self,
        folder: Option<&str>,
        dir: &Path,
        name: &str,
    ) -> Result<(PathBuf, usize), AppError> {
        let folders = self.folders()?;
        let mut names = Names::default();
        let root = loop {
            let path = dir.join(names.free(&file_stem(name)));
            match std::fs::create_dir(&path) {
                Ok(()) => break path,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(file_error(&path, &e)),
            }
        };
        // Parents before their children, each with the names it has used.
        let mut places: HashMap<Option<String>, (PathBuf, Names)> = HashMap::new();
        places.insert(folder.map(str::to_string), (root.clone(), Names::default()));
        let mut left: Vec<_> = folders.iter().filter(|f| Some(f.id.as_str()) != folder).collect();
        loop {
            let before = left.len();
            let mut later = Vec::new();
            for f in left {
                let Some((parent, names)) = places.get_mut(&f.parent_id) else {
                    later.push(f);
                    continue;
                };
                let path = parent.join(names.free(&file_stem(&f.name)));
                std::fs::create_dir(&path).map_err(|e| file_error(&path, &e))?;
                places.insert(Some(f.id.clone()), (path, Names::default()));
            }
            left = later;
            if left.len() == before {
                break;
            }
        }
        let mut count = 0;
        for summary in self.list()? {
            let Some((dir, names)) = places.get_mut(&summary.folder_id) else {
                continue;
            };
            let stem = names.free(&file_stem(&summary.title));
            let path = dir.join(format!("{stem}.md"));
            let note = self.get(&summary.id)?;
            std::fs::write(&path, to_markdown(&note, &stem)).map_err(|e| file_error(&path, &e))?;
            count += 1;
        }
        Ok((root, count))
    }

    /// Writes the files read in the notes, below `folder` and in `project`;
    /// a folder already there is used. `tags` gives the identifier of each
    /// tag, by its name in lower case. Returns the identifiers of the notes.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors: the notes before stay.
    pub fn import(
        &self,
        files: &Files,
        folder: Option<&str>,
        project: Option<&str>,
        tags: &HashMap<String, String>,
    ) -> Result<Vec<String>, AppError> {
        let mut known: HashMap<(Option<String>, String), String> = self
            .folders()?
            .into_iter()
            .map(|f| ((f.parent_id, f.name.to_lowercase()), f.id))
            .collect();
        let mut created = Vec::new();
        for file in &files.files {
            let mut at = folder.map(str::to_string);
            for name in &file.folders {
                let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                let key = (at.clone(), name.to_lowercase());
                let id = match known.get(&key) {
                    Some(id) => id.clone(),
                    None => match self.create_folder(&name, at.as_deref()) {
                        Ok(id) => id,
                        // Too deep: the notes join the last level.
                        Err(e) if e.code() == ErrorCode::InvalidArgument => break,
                        Err(e) => return Err(e),
                    },
                };
                known.insert(key, id.clone());
                at = Some(id);
            }
            let id = self.create(&NewNote {
                title: file.title.clone(),
                body: file.body.clone(),
                project_id: project.map(str::to_string),
                folder_id: at,
            })?;
            let ids: Vec<String> = file
                .tags
                .iter()
                .filter_map(|t| tags.get(&t.to_lowercase()).cloned())
                .collect();
            if !ids.is_empty() {
                self.update(std::slice::from_ref(&id), &[Change::Tags(ids)])?;
            }
            created.push(id);
        }
        Ok(created)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tag;

    fn note(title: &str, body: &str, tags: &[&str]) -> Note {
        Note {
            title: title.into(),
            body: body.into(),
            tags: tags
                .iter()
                .map(|t| Tag {
                    id: String::new(),
                    name: (*t).into(),
                    color: String::new(),
                })
                .collect(),
            ..Note::default()
        }
    }

    #[test]
    fn a_title_gives_a_name_windows_accepts() {
        assert_eq!(file_stem("Plan"), "Plan");
        assert_eq!(file_stem("a/b: c?"), "a-b- c-");
        assert_eq!(file_stem("The end..."), "The end");
        assert_eq!(file_stem("nul"), "_nul");
        assert_eq!(file_stem("COM1.old"), "_COM1.old");
        assert_eq!(file_stem("Comet"), "Comet");
        assert_eq!(file_stem(" . "), "-");
        assert_eq!(file_stem(&"é".repeat(500)).chars().count(), 120);
    }

    #[test]
    fn a_note_comes_back_from_its_file() {
        for n in [
            note("Plan", "# Plan\n\ntext", &[]),
            note("a/b \"c\" \\d", "text", &["one, two", "x\"y"]),
            note("Rule", "---\ntitle: no\n---\nrest", &[]),
            note("Empty", "", &["t"]),
        ] {
            let stem = file_stem(&n.title);
            let file = parse(&stem, &to_markdown(&n, &stem));
            assert_eq!((&file.title, &file.body), (&n.title, &n.body));
            let tags: Vec<_> = n.tags.iter().map(|t| t.name.clone()).collect();
            assert_eq!(file.tags, tags);
        }
        // Nothing is added to a plain note.
        assert_eq!(to_markdown(&note("Plan", "text", &[]), "Plan"), "text");
    }

    #[test]
    fn headers_of_other_applications_are_read() {
        let file = parse(
            "n",
            "\u{feff}---\r\ntags:\r\n  - '#a'\r\n  - b\r\n  - A\r\n---\r\nText\r\n",
        );
        assert_eq!(
            (file.tags, file.body),
            (vec!["a".into(), "b".into()], "Text\n".into())
        );
        // A key that is not known: the header stays in the text.
        let text = "---\ntitle: T\ndate: 2026\n---\nText";
        let file = parse("n", text);
        assert_eq!((file.title.as_str(), file.body.as_str()), ("T", text));
        // Not a header.
        assert_eq!(parse("n", "---\nText").body, "---\nText");
    }
}
