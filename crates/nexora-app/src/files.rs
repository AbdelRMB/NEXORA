//! The files of the projects for the views: read, edited, created, renamed,
//! copied, sent to the recycle bin. Every path is relative to the project
//! and checked by [`nexora_files::Root`].

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use nexora_core::{AppError, Bus, CancelToken, ErrorCode, EventName, SystemClock};
use nexora_db::Db;
use nexora_files::{
    Encoding, Entry, Favorites, Opened, Preview, Root, Stamp, WATCH_DEBOUNCE, Watcher, is_heavy, is_program,
};
use nexora_git::Status;

use crate::folders::Folders;
use crate::git::GitService;
use crate::projects::Projects;

/// Files of the project watched changed on the disk. Payload:
/// [`FilesChanged`].
pub const FILES_CHANGED: EventName = EventName::new("files.changed");

/// Payload of [`FILES_CHANGED`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilesChanged {
    /// The project.
    pub project_id: String,
    /// The folders whose content changed (empty path: the project);
    /// `None`: any of them.
    pub folders: Option<Vec<String>>,
}

/// An entry of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What is on the disk.
    pub entry: Entry,
    /// Ignored by git.
    pub ignored: bool,
}

impl Item {
    /// Shown pale: ignored, or a folder of dependencies or builds.
    #[must_use]
    pub fn is_pale(&self) -> bool {
        self.ignored || is_heavy(&self.entry.name)
    }
}

/// The content of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    /// Folders first, then by name.
    pub items: Vec<Item>,
    /// There are more entries than those given.
    pub truncated: bool,
}

/// Where a file or a folder of the computer is shown: an identifier, and
/// the path of the file inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A project.
    Project(String, Option<String>),
    /// A folder open in the editor.
    Folder(String, Option<String>),
}

/// The files of the projects.
#[derive(Clone, Debug)]
pub struct Files {
    projects: Projects,
    folders: Folders,
    git: GitService,
    favorites: Favorites,
    bus: Bus,
}

impl Files {
    /// The files of the projects of `projects`.
    #[must_use]
    pub fn new(db: Arc<Db>, projects: Projects, folders: Folders, git: GitService, bus: Bus) -> Self {
        Self {
            projects,
            folders,
            git,
            favorites: Favorites::new(db, Arc::new(SystemClock)),
            bus,
        }
    }

    fn root(&self, project: &str) -> Result<Root, AppError> {
        nexora_core::Id::parse(project)?;
        if let Some(path) = self.folders.path(project) {
            return Root::new(&path);
        }
        Root::new(&self.projects.repository().get(project)?.path)
    }

    /// The folders open in the editor without being projects.
    #[must_use]
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    /// Whether `id` is a folder open in the editor, not a project.
    #[must_use]
    pub fn is_apart(&self, id: &str) -> bool {
        self.folders.path(id).is_some()
    }

    /// Where a file or a folder of the computer is shown: in the project or
    /// the open folder that holds it (the deepest one), else in its own
    /// folder, opened.
    ///
    /// # Errors
    ///
    /// `PATH_NOT_FOUND`, `PATH_ACCESS_DENIED`, those of [`Folders::open`],
    /// database errors.
    pub fn place(&self, path: &std::path::Path) -> Result<Place, AppError> {
        let path = std::path::absolute(path).map_err(|_| AppError::new(ErrorCode::PathInvalid))?;
        let is_folder = std::fs::metadata(&path)
            .map_err(|e| {
                AppError::new(match e.kind() {
                    std::io::ErrorKind::PermissionDenied => ErrorCode::PathAccessDenied,
                    _ => ErrorCode::PathNotFound,
                })
            })?
            .is_dir();
        if is_folder {
            if let Some(id) = self.project_at(&path)? {
                return Ok(Place::Project(id, None));
            }
            return Ok(Place::Folder(self.folders.open(&path)?, None));
        }
        // The longer the path inside, the higher the folder that holds it.
        let open = self
            .folders
            .list()
            .into_iter()
            .filter_map(|f| Some((inside(std::path::Path::new(&f.path), &path)?, f.path)))
            .min_by_key(|(rel, _)| rel.len());
        match (self.locate(&path), open) {
            (Some((id, rel)), open) if open.as_ref().is_none_or(|(o, _)| rel.len() <= o.len()) => {
                Ok(Place::Project(id, Some(rel)))
            }
            (_, Some((rel, folder))) => {
                let id = self.folders.open(std::path::Path::new(&folder))?;
                Ok(Place::Folder(id, Some(rel)))
            }
            _ => {
                let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
                    return Err(AppError::new(ErrorCode::PathInvalid));
                };
                let name = name.to_string_lossy().into_owned();
                Ok(Place::Folder(self.folders.open(folder)?, Some(name)))
            }
        }
    }

    /// The project whose folder is `path`.
    fn project_at(&self, path: &std::path::Path) -> Result<Option<String>, AppError> {
        let mut filter = nexora_projects::Filter {
            all_statuses: true,
            ..nexora_projects::Filter::default()
        };
        loop {
            let page = self.projects.repository().list(filter.clone())?;
            let found = page
                .items
                .iter()
                .find(|p| crate::folders::same(std::path::Path::new(&p.path), path));
            if let Some(project) = found {
                return Ok(Some(project.id.clone()));
            }
            filter.offset += page.items.len();
            if page.items.is_empty() || filter.offset >= page.total {
                return Ok(None);
            }
        }
    }

    /// The content of the folder `path` of a project (empty: the project).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, the `PATH_*` codes.
    pub fn folder(&self, project: &str, path: &str) -> Result<Folder, AppError> {
        let listing = self.root(project)?.list(path)?;
        let paths: Vec<String> = listing.entries.iter().map(|e| e.path.clone()).collect();
        // Not a repository, or no git: nothing is ignored.
        let ignored = self.git.ignored(project, &paths).unwrap_or_default();
        Ok(Folder {
            items: listing
                .entries
                .into_iter()
                .map(|entry| Item {
                    ignored: ignored.contains(&entry.path),
                    entry,
                })
                .collect(),
            truncated: listing.truncated,
        })
    }

    /// The path of every file worth finding: what git does not ignore, or
    /// everything but dependencies and builds without a repository.
    ///
    /// # Errors
    ///
    /// Those of [`Files::folder`].
    pub fn names(&self, project: &str, cancel: &CancelToken) -> Result<Vec<String>, AppError> {
        match self.git.list_files(project, cancel) {
            Ok(files) => Ok(self.root(project)?.without_linked(files)),
            Err(e) if e.code() == ErrorCode::Cancelled => Err(e),
            Err(_) => self.root(project)?.walk(&|| cancel.is_cancelled()),
        }
    }

    /// Looks for `query` in the files worth finding (see [`Files::names`]),
    /// giving the lines found file by file to `found`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`query`, `paths`), `CANCELLED`, those of
    /// [`Files::folder`].
    pub fn search(
        &self,
        project: &str,
        query: &nexora_files::Query,
        cancel: &CancelToken,
        found: &mut dyn FnMut(nexora_files::FileHits),
    ) -> Result<nexora_files::Searched, AppError> {
        nexora_files::matcher(query)?;
        let names = self.names(project, cancel)?;
        self.root(project)?
            .search(&names, query, &|| cancel.is_cancelled(), found)
    }

    /// Replaces in `paths` every match of `query` by `with`; a file that
    /// cannot be written is told, the others are.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`query`), those of [`Files::folder`].
    pub fn replace(
        &self,
        project: &str,
        paths: &[String],
        query: &nexora_files::Query,
        with: &str,
    ) -> Result<Replaced, AppError> {
        nexora_files::matcher(query)?;
        let root = self.root(project)?;
        let mut replaced = Replaced::default();
        let mut folders: Vec<&str> = Vec::new();
        for path in paths {
            match root.replace(path, query, with) {
                Ok(0) => {}
                Ok(count) => {
                    replaced.files += 1;
                    replaced.count += count;
                    let folder = nexora_files::parent_of(path);
                    if !folders.contains(&folder) {
                        folders.push(folder);
                    }
                }
                Err(e) => replaced.failed.push((path.clone(), e)),
            }
        }
        if !folders.is_empty() {
            self.changed(project, &folders);
        }
        Ok(replaced)
    }

    /// Changes places of files; one that cannot be written, or changed
    /// meanwhile, is told, the others are.
    ///
    /// # Errors
    ///
    /// Those of [`Files::folder`].
    pub fn apply(&self, project: &str, edits: &[FileEdits]) -> Result<Replaced, AppError> {
        let root = self.root(project)?;
        let mut done = Replaced::default();
        let mut folders: Vec<&str> = Vec::new();
        for (path, edits) in edits {
            let written = root.open(path).and_then(|file| {
                if file.read_only {
                    return Err(AppError::new(ErrorCode::PermissionDenied));
                }
                let mut buffer = nexora_editor::Buffer::new(&file.text);
                buffer.apply(&edits_of(&buffer, edits));
                root.save(path, &buffer.text(), file.encoding, Some(file.stamp))
            });
            match written {
                Ok(_) => {
                    done.files += 1;
                    done.count += edits.len();
                    folders.push(nexora_files::parent_of(path));
                }
                Err(e) => done.failed.push((path.clone(), e)),
            }
        }
        folders.dedup();
        if !folders.is_empty() {
            self.changed(project, &folders);
        }
        Ok(done)
    }

    /// The Git state of a project, read without announcing it; `None`
    /// without a repository.
    #[must_use]
    pub fn status(&self, project: &str) -> Option<Status> {
        self.git.peek_status(project).ok()
    }

    /// `paths` without those reached through a link.
    #[must_use]
    pub fn without_linked(&self, project: &str, paths: Vec<String>) -> Vec<String> {
        match self.root(project) {
            Ok(root) => root.without_linked(paths),
            Err(_) => paths,
        }
    }

    /// The preview of a file.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, the `PATH_*` codes.
    pub fn preview(&self, project: &str, path: &str) -> Result<Preview, AppError> {
        self.root(project)?.preview(path)
    }

    /// The whole text of a file, to edit it.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`].
    pub fn open(&self, project: &str, path: &str) -> Result<Opened, AppError> {
        self.root(project)?.open(path)
    }

    /// Writes a file edited, in its encoding; `expected`: its state when
    /// read (`None`: written over a change made meanwhile).
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], `CONFLICT`, `INVALID_ARGUMENT`
    /// (`encoding`).
    pub fn save(
        &self,
        project: &str,
        path: &str,
        text: &str,
        encoding: Encoding,
        expected: Option<Stamp>,
    ) -> Result<Stamp, AppError> {
        self.root(project)?.save(path, text, encoding, expected)
    }

    /// How a file is to be laid out, from the `.editorconfig` of its folders.
    #[must_use]
    pub fn format(&self, project: &str, path: &str) -> nexora_editor::Format {
        match self.root(project) {
            Ok(root) => nexora_editor::format_for(path, |folder| root.editorconfig(folder)),
            Err(_) => nexora_editor::Format::default(),
        }
    }

    /// The text of a file at the last commit, if it was in it as UTF-8.
    #[must_use]
    pub fn committed(&self, project: &str, path: &str) -> Option<String> {
        let bytes = self.git.committed(project, path)?;
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        String::from_utf8(bytes.to_vec()).ok()
    }

    /// The text of a file on the disk, and who last changed each of its
    /// lines.
    ///
    /// # Errors
    ///
    /// Those of [`Files::open`], `GIT_*`.
    pub fn blame(
        &self,
        project: &str,
        path: &str,
    ) -> Result<(String, Vec<nexora_git::BlameRange>), AppError> {
        let text = self.open(project, path)?.text;
        Ok((text, self.git.blame(project, path)?))
    }

    /// Stages the changes of the lines `lines` of a file (from 0, as it is
    /// on the disk); an empty range stages the lines removed there.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`lines`) when nothing is changed there, and
    /// those of [`GitService::apply_lines`].
    pub fn stage_lines(
        &self,
        project: &str,
        path: &str,
        lines: std::ops::Range<usize>,
    ) -> Result<(), AppError> {
        let options = nexora_git::DiffOptions {
            path: path.to_string(),
            ..nexora_git::DiffOptions::default()
        };
        let diff = self.git.diff(project, &options)?;
        let picked = lines_of(&diff.file, &lines);
        if picked.is_empty() {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "lines"));
        }
        self.git.apply_lines(
            project,
            path,
            nexora_git::DiffSide::Unstaged,
            &diff.file,
            &picked,
            nexora_git::LineAction::Stage,
        )
    }

    /// A file whose conflict was resolved by hand, added to the index.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`content`) while conflict markers are left, those
    /// of [`GitService::stage`].
    pub fn mark_resolved(&self, project: &str, path: &str) -> Result<(), AppError> {
        let text = self.open(project, path)?.text;
        let resolved = nexora_git::parse_conflicts(&text).is_some_and(|parts| {
            !parts
                .iter()
                .any(|p| matches!(p, nexora_git::ConflictPart::Block(_)))
        });
        if !resolved {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "content"));
        }
        self.git.stage(project, &[path.to_string()])
    }

    /// The full path of a file or a folder.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`].
    pub fn full_path(&self, project: &str, path: &str) -> Result<PathBuf, AppError> {
        self.root(project)?.shown_path(path)
    }

    /// Shows a file or a folder in the Explorer of Windows.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], the errors of the shell.
    pub fn reveal(&self, project: &str, path: &str) -> Result<(), AppError> {
        nexora_platform::shell::reveal(&self.full_path(project, path)?)
    }

    /// Opens a file with the application Windows has for it. What may run
    /// ([`is_program`]) is refused unless `confirmed` by the user.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], `INVALID_ARGUMENT` (`field`: `program`),
    /// the errors of the shell.
    pub fn open_default(&self, project: &str, path: &str, confirmed: bool) -> Result<(), AppError> {
        // The target of a link decides, not its name.
        let file = self.root(project)?.resolve(path)?;
        if !confirmed && (is_program(path) || is_program(&file.to_string_lossy())) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "program"));
        }
        nexora_platform::shell::open_default(&file)
    }

    /// The paths of the favourite files of a project.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, database errors.
    pub fn favorites(&self, project: &str) -> Result<Vec<String>, AppError> {
        self.favorites.list(project)
    }

    /// Adds a file to the favourites, or removes it.
    ///
    /// # Errors
    ///
    /// Those of [`Files::favorites`]; to add it, those of
    /// [`Files::preview`].
    pub fn set_favorite(&self, project: &str, path: &str, favorite: bool) -> Result<(), AppError> {
        if favorite {
            self.root(project)?.resolve(path)?;
        }
        self.favorites.set(project, path, favorite)?;
        self.bus.publish(
            FILES_CHANGED,
            FilesChanged {
                project_id: project.to_string(),
                folders: Some(Vec::new()),
            },
        );
        Ok(())
    }

    /// The project holding a file of the computer, and the path of the file
    /// in it: the deepest project, when one is inside another.
    #[must_use]
    pub fn locate(&self, file: &std::path::Path) -> Option<(String, String)> {
        let mut best: Option<(usize, String, String)> = None;
        let mut filter = nexora_projects::Filter {
            all_statuses: true,
            ..nexora_projects::Filter::default()
        };
        loop {
            let page = self.projects.repository().list(filter.clone()).ok()?;
            for project in &page.items {
                let root = std::path::Path::new(&project.path);
                let depth = root.components().count();
                if best.as_ref().is_some_and(|(d, ..)| *d >= depth) {
                    continue;
                }
                if let Some(rel) = inside(root, file) {
                    best = Some((depth, project.id.clone(), rel));
                }
            }
            filter.offset += page.items.len();
            if page.items.is_empty() || filter.offset >= page.total {
                break;
            }
        }
        best.map(|(_, id, rel)| (id, rel))
    }

    /// Creates an empty file, or a folder, at `name` in the folder `folder`
    /// (empty: the project), with the folders missing before it
    /// (`ui/button.ts`); its path.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], `PATH_EXISTS`.
    pub fn create(
        &self,
        project: &str,
        folder: &str,
        name: &str,
        is_folder: bool,
    ) -> Result<String, AppError> {
        let created = self.root(project)?.create_at(folder, name, is_folder);
        // Folders may have been created before a failure.
        self.changed(project, &[folder]);
        created
    }

    /// Moves a file or a folder into the folder `folder`; its new path. The
    /// favourites inside follow it.
    ///
    /// # Errors
    ///
    /// Those of [`Files::create`].
    pub fn move_into(&self, project: &str, path: &str, folder: &str) -> Result<String, AppError> {
        let moved = self.root(project)?.move_into(path, folder)?;
        let kept = self.follow(project, path, &moved);
        self.changed(project, &[nexora_files::parent_of(path), folder]);
        kept.map(|()| moved)
    }

    /// Copies a file or a folder into the folder `folder`; the path of the
    /// copy.
    ///
    /// # Errors
    ///
    /// Those of [`Files::duplicate`].
    pub fn copy_into(&self, project: &str, path: &str, folder: &str) -> Result<String, AppError> {
        let copy = self.root(project)?.copy_into(path, folder)?;
        self.changed(project, &[folder]);
        Ok(copy)
    }

    /// Copies files and folders of the computer (dropped, or copied in the
    /// Explorer) into the folder `folder`; the path of the last one.
    ///
    /// # Errors
    ///
    /// Those of [`Files::duplicate`]; what was copied before stays.
    pub fn import(
        &self,
        project: &str,
        sources: &[PathBuf],
        folder: &str,
    ) -> Result<Option<String>, AppError> {
        let root = self.root(project)?;
        let copied = sources
            .iter()
            .try_fold(None, |_, source| root.import(source, folder).map(Some));
        self.changed(project, &[folder]);
        copied
    }

    /// Gives a file or a folder the name `name`; its new path. The
    /// favourites inside follow it.
    ///
    /// # Errors
    ///
    /// Those of [`Files::create`].
    pub fn rename(&self, project: &str, path: &str, name: &str) -> Result<String, AppError> {
        let renamed = self.root(project)?.rename(path, name)?;
        let kept = self.follow(project, path, &renamed);
        self.changed(project, &[nexora_files::parent_of(path)]);
        kept.map(|()| renamed)
    }

    /// The favourites that are `old`, or inside it, are now at `new`.
    fn follow(&self, project: &str, old: &str, new: &str) -> Result<(), AppError> {
        if old != new {
            for favorite in self.favorites_in(project, old) {
                let moved = format!("{new}{}", &favorite[old.len()..]);
                self.favorites.set(project, &favorite, false)?;
                self.favorites.set(project, &moved, true)?;
            }
        }
        Ok(())
    }

    /// Copies a file or a folder beside it; the path of the copy.
    ///
    /// # Errors
    ///
    /// Those of [`Files::create`], `INVALID_ARGUMENT` (`field`: `size`)
    /// for a folder too large.
    pub fn duplicate(&self, project: &str, path: &str) -> Result<String, AppError> {
        let copy = self.root(project)?.duplicate(path)?;
        self.changed(project, &[nexora_files::parent_of(path)]);
        Ok(copy)
    }

    /// Moves a file or a folder to the recycle bin; it leaves the
    /// favourites. The view asks for a confirmation first.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], `CANCELLED`, `TRASH_FAILED`.
    pub fn trash(&self, project: &str, path: &str) -> Result<(), AppError> {
        self.root(project)?
            .trash(path, nexora_platform::shell::move_to_trash)?;
        for favorite in self.favorites_in(project, path) {
            self.favorites.set(project, &favorite, false)?;
        }
        self.changed(project, &[nexora_files::parent_of(path)]);
        Ok(())
    }

    /// The favourites that are `path` or inside it.
    fn favorites_in(&self, project: &str, path: &str) -> Vec<String> {
        let inside = format!("{path}/");
        self.favorites
            .list(project)
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f == path || f.starts_with(&inside))
            .collect()
    }

    /// Tells the views at once, before the watcher.
    fn changed(&self, project: &str, folders: &[&str]) {
        self.bus.publish(
            FILES_CHANGED,
            FilesChanged {
                project_id: project.to_string(),
                folders: Some(folders.iter().map(ToString::to_string).collect()),
            },
        );
    }

    /// Announces the changes on the disk ([`FILES_CHANGED`]) until the
    /// watcher is dropped.
    ///
    /// # Errors
    ///
    /// Those of [`Files::preview`], `INTERNAL` when Windows refuses.
    pub fn watch(&self, project: &str) -> Result<Watcher, AppError> {
        let (bus, project_id) = (self.bus.clone(), project.to_string());
        Watcher::new(&self.root(project)?, WATCH_DEBOUNCE, move |folders| {
            bus.publish(
                FILES_CHANGED,
                FilesChanged {
                    project_id: project_id.clone(),
                    folders: folders.map(|f| f.into_iter().collect()),
                },
            );
        })
    }
}

/// The path of `file` inside `root`, with `/`, the case of the names
/// ignored as Windows does; `None` outside, or for `root` itself.
fn inside(root: &std::path::Path, file: &std::path::Path) -> Option<String> {
    let same = |a: &std::ffi::OsStr, b: &std::ffi::OsStr| {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    };
    let mut parts = file.components();
    for part in root.components() {
        if !same(part.as_os_str(), parts.next()?.as_os_str()) {
            return None;
        }
    }
    let rest: Vec<String> = parts
        .map(|p| p.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!rest.is_empty()).then(|| rest.join("/"))
}

/// What a replacement in the project did.
#[derive(Debug, Default)]
pub struct Replaced {
    /// Files written.
    pub files: usize,
    /// Matches replaced.
    pub count: usize,
    /// Files left as they were, and why.
    pub failed: Vec<(String, AppError)>,
}

/// A text written in place of a range: lines and UTF-16 units, from 0.
pub type PlaceEdit = (std::ops::Range<(usize, usize)>, String);

/// A file of the project, and what changes in it.
pub type FileEdits = (String, Vec<PlaceEdit>);

fn edits_of(buffer: &nexora_editor::Buffer, edits: &[PlaceEdit]) -> Vec<nexora_editor::Edit> {
    let pos = |(line, unit): (usize, usize)| {
        if line >= buffer.len() {
            return buffer.end();
        }
        let col = nexora_lsp::Place { line, unit }.byte(buffer.line(line));
        nexora_editor::Pos::new(line, col)
    };
    edits
        .iter()
        .map(|(at, text)| nexora_editor::Edit::new(pos(at.start)..pos(at.end), text.replace("\r\n", "\n")))
        .collect()
}

/// The changed lines of `file` that fall in `lines` of the new version
/// (from 0): those added there, and those removed just before or inside.
fn lines_of(file: &nexora_git::FileDiff, lines: &std::ops::Range<usize>) -> HashSet<nexora_git::LineAt> {
    let mut picked = HashSet::new();
    for (h, hunk) in file.hunks.iter().enumerate() {
        // The next line of the new version, from 0.
        let mut next = if hunk.new_lines == 0 {
            hunk.new_start as usize
        } else {
            (hunk.new_start as usize).saturating_sub(1)
        };
        for (i, line) in hunk.lines.iter().enumerate() {
            match line.kind {
                nexora_git::LineKind::Deleted => {
                    if (lines.start..=lines.end).contains(&next) {
                        picked.insert((h, i));
                    }
                }
                nexora_git::LineKind::Added => {
                    next = line.new as usize;
                    if lines.contains(&(next - 1)) {
                        picked.insert((h, i));
                    }
                }
                nexora_git::LineKind::Context => next = line.new as usize,
            }
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::inside;

    #[test]
    fn a_file_is_found_in_its_project() {
        let root = Path::new(r"C:\Code\App");
        assert_eq!(
            inside(root, Path::new(r"C:\Code\App\src\main.rs")).as_deref(),
            Some("src/main.rs")
        );
        assert_eq!(
            inside(root, Path::new(r"c:\code\app\README.md")).as_deref(),
            Some("README.md")
        );
        assert_eq!(inside(root, Path::new(r"C:\Code\Apple\a.rs")), None);
        assert_eq!(inside(root, Path::new(r"C:\Code\App")), None);
        assert_eq!(inside(root, Path::new(r"D:\Code\App\a.rs")), None);
    }
}
