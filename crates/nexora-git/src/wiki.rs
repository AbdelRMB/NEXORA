//! The wiki of a GitHub repository: a repository of its own, whose pages are
//! files. The copy kept here is only ever what GitHub has: a change that
//! cannot be sent is not kept in it.

use std::path::{Path, PathBuf};

use nexora_core::pathguard::Guard;
use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::desktop::valid_folder_name;
use crate::exec::{Command, Git, OpKind};
use crate::ops::PushOptions;
use crate::paths::repo_file;

/// Largest page read or written.
pub const MAX_WIKI_PAGE: u64 = 1024 * 1024;
/// Most pages listed.
pub const MAX_WIKI_PAGES: usize = 5_000;
/// How deep the folders of a wiki are read.
const MAX_DEPTH: usize = 8;

const MARKDOWN: &[&str] = &["md", "markdown", "mdown", "mkdn", "mkd"];
/// The other languages GitHub accepts, shown as they are written.
const OTHERS: &[&str] = &[
    "adoc",
    "asc",
    "asciidoc",
    "creole",
    "mediawiki",
    "org",
    "pod",
    "rdoc",
    "rst",
    "textile",
    "wiki",
];

/// A page of a wiki.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WikiPage {
    /// Its file, relative to the wiki, with `/`.
    pub path: String,
    /// Its title: the name of the file, dashes read as spaces.
    pub title: String,
    /// Written in Markdown.
    pub markdown: bool,
}

/// The text of a page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WikiText {
    /// The page.
    pub page: WikiPage,
    /// What it says.
    pub text: String,
    /// Not UTF-8: saving it would damage it.
    pub damaged: bool,
}

/// A page to save.
#[derive(Clone, Debug, Default)]
pub struct WikiEdit {
    /// The page changed, and its text when it was read; none for a new one.
    pub before: Option<(String, String)>,
    /// Its title.
    pub title: String,
    /// Its text.
    pub text: String,
    /// The message of the commit.
    pub message: String,
}

/// What became of a page to save or to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WikiOutcome {
    /// It is on GitHub, in this file.
    Done(String),
    /// Nothing was done: the page changed on GitHub since it was read. This
    /// is its text now, or nothing when it was deleted.
    Changed(Option<String>),
}

/// The address of the wiki of the repository at `url`.
#[must_use]
pub fn wiki_url(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    format!("{}.wiki.git", url.strip_suffix(".git").unwrap_or(url))
}

/// The page a link leads to: by title or by file name, whatever the case,
/// with spaces or dashes.
#[must_use]
pub fn wiki_page_named<'a>(pages: &'a [WikiPage], target: &str) -> Option<&'a WikiPage> {
    let name = target.split('#').next().unwrap_or_default();
    let name = name.rsplit('/').next().unwrap_or_default();
    let wanted = describe(name).map_or_else(|| name.replace('-', " "), |p| p.title);
    let wanted = wanted.trim().to_lowercase();
    pages.iter().find(|p| p.title.to_lowercase() == wanted)
}

/// The page in the file `path`, if it is one.
fn describe(path: &str) -> Option<WikiPage> {
    let name = path.rsplit('/').next().unwrap_or_default();
    let (stem, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    let markdown = MARKDOWN.contains(&extension.as_str());
    if stem.is_empty() || !(markdown || OTHERS.contains(&extension.as_str())) {
        return None;
    }
    Some(WikiPage {
        path: path.to_string(),
        title: stem.replace('-', " "),
        markdown,
    })
}

/// The file of a page titled `title`, next to `before` and in its language.
fn file_of(title: &str, before: Option<&str>) -> Result<String, AppError> {
    let bad = || AppError::new(ErrorCode::InvalidArgument).param("field", "title");
    let title = title.split_whitespace().collect::<Vec<_>>().join("-");
    if title.starts_with('.') || title.ends_with('.') || title.chars().any(char::is_control) {
        return Err(bad());
    }
    valid_folder_name(title.trim_start_matches('-')).map_err(|_| bad())?;
    if title.len() > 200 {
        return Err(bad());
    }
    let before = before.unwrap_or("Home.md");
    let folder = before.rfind('/').map_or("", |i| &before[..=i]);
    let extension = before.rsplit_once('.').map_or("md", |(_, e)| e);
    Ok(format!("{folder}{title}.{extension}"))
}

/// Home first, then by title; the parts drawn around every page at the end.
fn rank(page: &WikiPage) -> (u8, String) {
    let place = match page.title.as_str() {
        "Home" => 0,
        t if t.starts_with('_') => 2,
        _ => 1,
    };
    (place, page.title.to_lowercase())
}

fn list(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<WikiPage>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_WIKI_PAGES {
            return;
        }
        let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
            continue;
        };
        let path = format!("{prefix}{name}");
        if kind.is_dir() && depth < MAX_DEPTH && !name.eq_ignore_ascii_case(".git") {
            list(&entry.path(), &format!("{path}/"), depth + 1, out);
        } else if kind.is_file()
            && let Some(page) = describe(&path)
        {
            out.push(page);
        }
    }
}

fn read(dir: &str, path: &str) -> Result<WikiText, AppError> {
    let page = describe(path).ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
    let file = repo_file(dir, path)?;
    let failed = |e| {
        AppError::new(ErrorCode::PathAccessDenied)
            .param("path", path)
            .with_cause(e)
    };
    if std::fs::metadata(&file).map_err(failed)?.len() > MAX_WIKI_PAGE {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
    }
    let bytes = std::fs::read(&file).map_err(failed)?;
    let (text, damaged) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(e) => (String::from_utf8_lossy(e.as_bytes()).into_owned(), true),
    };
    Ok(WikiText {
        page,
        text: text.replace("\r\n", "\n"),
        damaged,
    })
}

impl Git {
    /// The copy of the wiki at `url` in `root/owner/name`, made or brought up
    /// to date. The error of an update is given with the copy already there.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `PATH_*` and the `GIT_*` codes: a wiki without any
    /// page has no repository, and Git cannot tell it from one it may not
    /// read (`GIT_FAILED` or `GIT_AUTH_REQUIRED`).
    pub fn open_wiki(
        &self,
        url: &str,
        root: &Path,
        (owner, name): (&str, &str),
        cancel: &CancelToken,
    ) -> Result<(PathBuf, Option<AppError>), AppError> {
        crate::validate_clone_url(url)?;
        self.open_wiki_checked(url, root, (owner, name), cancel)
    }

    /// [`Git::open_wiki`] of a URL already checked (tests use local paths).
    pub(crate) fn open_wiki_checked(
        &self,
        url: &str,
        root: &Path,
        (owner, name): (&str, &str),
        cancel: &CancelToken,
    ) -> Result<(PathBuf, Option<AppError>), AppError> {
        valid_folder_name(owner)?;
        valid_folder_name(name)?;
        let parent = root.join(owner);
        let dir = parent.join(name);
        let denied = |e| AppError::new(ErrorCode::PathAccessDenied).with_cause(e);
        if dir.join(".git").is_dir() {
            let updated = self.mirror(&dir.to_string_lossy(), cancel);
            return Ok((dir, updated.err()));
        }
        if dir.exists() {
            // A clone that was interrupted.
            std::fs::remove_dir_all(&dir).map_err(denied)?;
        }
        std::fs::create_dir_all(&parent).map_err(denied)?;
        let dir = self.clone_checked(url, &parent.to_string_lossy(), name, None, cancel)?;
        Ok((dir, None))
    }

    /// Makes the copy what GitHub has.
    fn mirror(&self, dir: &str, cancel: &CancelToken) -> Result<(), AppError> {
        self.fetch(dir, "origin", None, cancel)?;
        self.undo(dir, cancel)
    }

    /// Gives up what GitHub does not have.
    fn undo(&self, dir: &str, cancel: &CancelToken) -> Result<(), AppError> {
        let reset = Command::new(
            OpKind::Write,
            Some(dir),
            &["reset", "-q", "--hard", "@{upstream}"],
        );
        self.write(&reset, cancel).map(drop)
    }

    /// The pages of the wiki copied in `dir`.
    #[must_use]
    pub fn wiki_pages(&self, dir: &Path) -> Vec<WikiPage> {
        let mut pages = Vec::new();
        list(dir, "", 0, &mut pages);
        pages.sort_by_cached_key(rank);
        pages
    }

    /// The text of a page of the copy.
    ///
    /// # Errors
    ///
    /// `NOT_FOUND`, `INVALID_ARGUMENT` (`size`: over [`MAX_WIKI_PAGE`]),
    /// `PATH_*`.
    pub fn wiki_text(&self, dir: &str, path: &str) -> Result<WikiText, AppError> {
        read(dir, path)
    }

    /// Writes a page and sends it. Whatever fails, the copy stays what
    /// GitHub has.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`title`, `size`), `CONFLICT` (another page has
    /// this title), `PATH_*`, `GIT_*`.
    pub fn save_wiki_page(
        &self,
        dir: &str,
        edit: &WikiEdit,
        cancel: &CancelToken,
    ) -> Result<WikiOutcome, AppError> {
        if edit.text.len() as u64 > MAX_WIKI_PAGE {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "size"));
        }
        let before = edit.before.as_ref().map(|(path, _)| path.as_str());
        let path = file_of(&edit.title, before)?;
        self.mirror(dir, cancel)?;
        if let Some((old, seen)) = &edit.before
            && let Some(changed) = changed(dir, old, seen)
        {
            return Ok(WikiOutcome::Changed(changed));
        }
        let moved = before != Some(path.as_str());
        let taken = describe(&path).is_some_and(|new| {
            let pages = self.wiki_pages(Path::new(dir));
            wiki_page_named(&pages, &new.title).is_some_and(|p| Some(p.path.as_str()) != before)
        });
        if moved && taken {
            return Err(AppError::new(ErrorCode::Conflict).param("path", path));
        }
        let written = (|| {
            if let Some(old) = before.filter(|_| moved) {
                remove(dir, old)?;
            }
            let file = Guard::new(&[dir])?.resolve_new(&Path::new(dir).join(&path).to_string_lossy())?;
            std::fs::write(&file, &edit.text).map_err(|e| {
                AppError::new(ErrorCode::PathAccessDenied)
                    .param("path", &path)
                    .with_cause(e)
            })
        })();
        self.send(dir, written, &edit.message, cancel)?;
        Ok(WikiOutcome::Done(path))
    }

    /// Deletes a page, read as `seen`, and sends it.
    ///
    /// # Errors
    ///
    /// `PATH_*`, `GIT_*`.
    pub fn delete_wiki_page(
        &self,
        dir: &str,
        (path, seen): (&str, &str),
        message: &str,
        cancel: &CancelToken,
    ) -> Result<WikiOutcome, AppError> {
        self.mirror(dir, cancel)?;
        if let Some(changed) = changed(dir, path, seen) {
            return Ok(WikiOutcome::Changed(changed));
        }
        self.send(dir, remove(dir, path), message, cancel)?;
        Ok(WikiOutcome::Done(path.to_string()))
    }

    /// Commits what was `written`, and pushes it.
    fn send(
        &self,
        dir: &str,
        written: Result<(), AppError>,
        message: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let sent = written
            .and_then(|()| self.stage_all(dir, cancel))
            .and_then(|()| self.commit(dir, message, false, cancel))
            .and_then(|_| self.push(dir, &PushOptions::default(), None, cancel));
        match sent {
            Err(e) if e.code() == ErrorCode::GitNothingToCommit => Ok(()),
            Err(e) => {
                // Even when the operation was cancelled.
                if let Err(e) = self.undo(dir, &CancelToken::new()) {
                    tracing::warn!(error = %e, "copy of the wiki not restored");
                }
                Err(e)
            }
            Ok(()) => Ok(()),
        }
    }
}

/// What the page says now, when it is not what was `seen`.
#[allow(clippy::option_option, reason = "the page changed, or was deleted")]
fn changed(dir: &str, path: &str, seen: &str) -> Option<Option<String>> {
    let now = read(dir, path).ok().map(|t| t.text);
    (now.as_deref() != Some(seen)).then_some(now)
}

fn remove(dir: &str, path: &str) -> Result<(), AppError> {
    std::fs::remove_file(repo_file(dir, path)?).map_err(|e| {
        AppError::new(ErrorCode::PathAccessDenied)
            .param("path", path)
            .with_cause(e)
    })
}
