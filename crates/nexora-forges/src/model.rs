//! What the forges have in common.

use nexora_core::{AppError, ErrorCode};

/// Things of a page.
pub const PAGE: usize = 50;
/// Characters kept of a description or a comment.
pub const MAX_BODY: usize = 100_000;
/// Characters kept of a title or a name.
const MAX_LINE: usize = 500;

/// A kind of forge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// gitlab.com, or a server of GitLab.
    GitLab,
    /// bitbucket.org.
    Bitbucket,
}

impl Kind {
    /// Stable identifier.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Kind::GitLab => "gitlab",
            Kind::Bitbucket => "bitbucket",
        }
    }

    /// The kind of an identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        [Kind::GitLab, Kind::Bitbucket].into_iter().find(|k| k.id() == id)
    }

    /// Its name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kind::GitLab => "GitLab",
            Kind::Bitbucket => "Bitbucket",
        }
    }

    /// Its public server.
    #[must_use]
    pub const fn public(self) -> &'static str {
        match self {
            Kind::GitLab => "gitlab.com",
            Kind::Bitbucket => "bitbucket.org",
        }
    }
}

/// The name of a server, checked: a domain, never a port nor a path.
pub(crate) fn host(text: &str) -> Result<String, AppError> {
    let text = text.trim().to_ascii_lowercase();
    let name = text.strip_prefix("https://").unwrap_or(&text);
    let name = name.strip_suffix('/').unwrap_or(name);
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b == b'-' || b.is_ascii_alphanumeric())
    };
    if name.len() <= 253 && name.contains('.') && name.split('.').all(label) {
        Ok(name.to_string())
    } else {
        Err(AppError::new(ErrorCode::InvalidArgument).param("field", "host"))
    }
}

/// A repository, by its address.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// What answers there.
    pub kind: Kind,
    /// The name of its server.
    pub host: String,
    /// `owner/name`, with every group on GitLab.
    pub path: String,
}

impl Place {
    /// The repository `owner/name` of a server.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`host`, `repository`).
    pub fn new(kind: Kind, server: &str, owner: &str, name: &str) -> Result<Self, AppError> {
        let path = format!("{owner}/{name}");
        let part = |p: &str| {
            !p.is_empty()
                && !p.starts_with('.')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        };
        let parts = path.split('/').count();
        let known = path.len() <= 500 && path.split('/').all(part) && (kind == Kind::GitLab || parts == 2);
        if !known {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "repository"));
        }
        Ok(Self {
            kind,
            host: host(server)?,
            path,
        })
    }

    /// Its page, for the browser.
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://{}/{}", self.host, self.path)
    }

    /// The page of a change.
    #[must_use]
    pub fn change_url(&self, number: u64) -> String {
        match self.kind {
            Kind::GitLab => format!("{}/-/merge_requests/{number}", self.url()),
            Kind::Bitbucket => format!("{}/pull-requests/{number}", self.url()),
        }
    }

    /// The page of an issue.
    #[must_use]
    pub fn issue_url(&self, number: u64) -> String {
        format!("{}/-/issues/{number}", self.url())
    }

    /// The page of a pipeline.
    #[must_use]
    pub fn run_url(&self, number: u64) -> String {
        match self.kind {
            Kind::GitLab => format!("{}/-/pipelines/{number}", self.url()),
            Kind::Bitbucket => format!("{}/pipelines/results/{number}", self.url()),
        }
    }
}

/// A repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repository {
    /// What it is about.
    pub description: String,
    /// Its default branch.
    pub branch: String,
    /// Seen only by some people.
    pub private: bool,
    /// Whether it has issues that can be read.
    pub issues: bool,
}

/// Where a change or an issue is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Open.
    #[default]
    Open,
    /// Merged.
    Merged,
    /// Closed.
    Closed,
}

/// A merge request, or a pull request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its description, in Markdown.
    pub body: String,
    /// Where it is.
    pub stage: Stage,
    /// Not ready to be reviewed.
    pub draft: bool,
    /// Who opened it.
    pub author: String,
    /// The branch it comes from.
    pub source: String,
    /// The branch it goes to.
    pub target: String,
    /// Its last change, Unix milliseconds.
    pub updated: i64,
    /// How many comments it has.
    pub comments: u64,
}

/// An issue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Issue {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its description, in Markdown.
    pub body: String,
    /// Where it is.
    pub stage: Stage,
    /// Who opened it.
    pub author: String,
    /// Its labels.
    pub labels: Vec<String>,
    /// Its last change, Unix milliseconds.
    pub updated: i64,
    /// How many comments it has.
    pub comments: u64,
}

/// How a pipeline goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunState {
    /// Not started.
    #[default]
    Waiting,
    /// It runs.
    Running,
    /// It went well.
    Passed,
    /// It failed.
    Failed,
    /// Stopped, or skipped.
    Stopped,
}

/// A pipeline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// Its number, as in its address.
    pub number: u64,
    /// How it goes.
    pub state: RunState,
    /// The branch or the tag.
    pub branch: String,
    /// The commit, shortened.
    pub commit: String,
    /// When it was created, Unix milliseconds.
    pub created: i64,
}

/// A comment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// Who wrote it.
    pub author: String,
    /// What, in Markdown.
    pub body: String,
    /// When, Unix milliseconds.
    pub created: i64,
}

/// What comments are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// A change, by its number.
    Change(u64),
    /// An issue, by its number.
    Issue(u64),
}

/// Some things, and whether there are more after them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<T> {
    /// The things.
    pub list: Vec<T>,
    /// Whether another page follows.
    pub more: bool,
}

/// One line written by someone else, for the interface: without what moves
/// or hides text.
pub(crate) fn line(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    text.chars().filter(|c| !hidden(*c)).take(MAX_LINE).collect()
}

/// A text of several lines.
pub(crate) fn body(text: &str) -> String {
    text.chars().take(MAX_BODY).collect()
}
