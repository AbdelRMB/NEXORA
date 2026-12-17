//! `git status --porcelain=v2 --branch -z`.

use std::fmt;

use nexora_core::{AppError, CancelToken};

use crate::exec::{Command, Git, OpKind};

/// The current position of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// Short branch name; empty when detached.
    pub branch: String,
    /// Commit id; empty when the repository has no commit yet.
    pub commit: String,
    /// `HEAD` points to a commit, not to a branch.
    pub detached: bool,
    /// No commit yet (new repository, or orphan branch).
    pub unborn: bool,
}

/// Kind of a status entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// `1`: modified, added, deleted, type changed.
    Changed,
    /// `2` with `R`.
    Renamed,
    /// `2` with `C`.
    Copied,
    /// `u`: conflict.
    Unmerged,
    /// `?`.
    Untracked,
    /// `!`.
    Ignored,
}

impl EntryKind {
    /// The stable name of the kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Renamed => "renamed",
            Self::Copied => "copied",
            Self::Unmerged => "unmerged",
            Self::Untracked => "untracked",
            Self::Ignored => "ignored",
        }
    }

    /// Whether entries of this kind have a staged and an unstaged side.
    const fn tracked(self) -> bool {
        matches!(self, Self::Changed | Self::Renamed | Self::Copied)
    }
}

/// State of an entry that is a submodule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Submodule {
    /// The recorded commit differs.
    pub commit_changed: bool,
    /// Tracked changes inside the submodule.
    pub modified: bool,
    /// Untracked files inside the submodule.
    pub untracked: bool,
}

/// State letter of an unchanged side of an entry.
pub const UNCHANGED: u8 = b'.';

/// One changed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What happened to the path.
    pub kind: EntryKind,
    /// Path relative to the repository, `/`-separated.
    pub path: String,
    /// Source of a rename or a copy; empty otherwise.
    pub orig_path: String,
    /// Porcelain letter of the staged side (X): `M` modified, `T` type
    /// changed, `A` added, `D` deleted, `R` renamed, `C` copied, `U`
    /// unmerged, `.` unchanged.
    pub index: u8,
    /// Porcelain letter of the unstaged side (Y).
    pub worktree: u8,
    /// Similarity of a rename or a copy, in percent.
    pub score: u32,
    /// Set when the path is a submodule.
    pub submodule: Option<Submodule>,
}

impl Entry {
    /// Whether the entry has staged changes.
    #[must_use]
    pub fn staged(&self) -> bool {
        self.kind.tracked() && self.index != UNCHANGED
    }

    /// Whether the entry has changes in the working tree that are not
    /// staged.
    #[must_use]
    pub fn unstaged(&self) -> bool {
        self.kind.tracked() && self.worktree != UNCHANGED
    }
}

/// Commits ahead of and behind the upstream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AheadBehind {
    /// Local commits not on the upstream.
    pub ahead: u32,
    /// Upstream commits not on the local branch.
    pub behind: u32,
}

/// The parsed status of a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Branch and commit.
    pub head: Head,
    /// The tracked branch (`origin/main`); empty when none.
    pub upstream: String,
    /// `None` when there is no upstream, or when it is gone.
    pub ahead_behind: Option<AheadBehind>,
    /// Changed paths, in the order of git.
    pub entries: Vec<Entry>,
}

/// Number of entries in each state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Entries with staged changes.
    pub staged: usize,
    /// Entries with unstaged changes.
    pub unstaged: usize,
    /// Untracked paths.
    pub untracked: usize,
    /// Paths in conflict.
    pub conflicts: usize,
    /// Ignored paths (only when asked for).
    pub ignored: usize,
}

impl Status {
    /// The number of entries in each state. An entry can be both staged
    /// and unstaged.
    #[must_use]
    pub fn counts(&self) -> Counts {
        let mut c = Counts::default();
        for e in &self.entries {
            match e.kind {
                EntryKind::Untracked => c.untracked += 1,
                EntryKind::Ignored => c.ignored += 1,
                EntryKind::Unmerged => c.conflicts += 1,
                _ => {
                    c.staged += usize::from(e.staged());
                    c.unstaged += usize::from(e.unstaged());
                }
            }
        }
        c
    }

    /// Whether nothing is staged, modified, untracked or in conflict.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        let c = self.counts();
        c.staged == 0 && c.unstaged == 0 && c.untracked == 0 && c.conflicts == 0
    }
}

/// Output of git that does not follow the expected format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MalformedOutput(String);

impl fmt::Display for MalformedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed git output: {}", self.0)
    }
}

impl std::error::Error for MalformedOutput {}

impl MalformedOutput {
    pub(crate) fn new(what: impl Into<String>) -> Self {
        Self(what.into())
    }
}

fn malformed(what: impl Into<String>) -> MalformedOutput {
    MalformedOutput::new(what)
}

/// Parses the output of `git status --porcelain=v2 --branch -z`:
/// NUL-terminated records, headers first. Paths are taken as they are (no
/// quoting with `-z`).
///
/// # Errors
///
/// [`MalformedOutput`] for an unknown or incomplete record.
pub fn parse_status(data: &[u8]) -> Result<Status, MalformedOutput> {
    let mut s = Status::default();
    let mut records = data.split(|b| *b == 0).map(String::from_utf8_lossy);
    while let Some(rec) = records.next() {
        let Some(first) = rec.chars().next() else {
            continue; // trailing terminator
        };
        match first {
            '#' => s.parse_header(&rec)?,
            '1' => s.parse_changed(&rec)?,
            '2' => {
                let orig = records
                    .next()
                    .ok_or_else(|| malformed("rename without its original path"))?;
                s.parse_renamed(&rec, &orig)?;
            }
            'u' => s.parse_unmerged(&rec)?,
            '?' => s.parse_simple(&rec, EntryKind::Untracked)?,
            '!' => s.parse_simple(&rec, EntryKind::Ignored)?,
            other => return Err(malformed(format!("unknown record {other:?}"))),
        }
    }
    Ok(s)
}

/// Splits `rec` into `n` space-separated fields; the last one (a path) may
/// contain spaces.
fn fields(rec: &str, n: usize) -> Result<Vec<&str>, MalformedOutput> {
    let parts: Vec<&str> = rec.splitn(n, ' ').collect();
    if parts.len() != n || parts[n - 1].is_empty() {
        return Err(malformed(format!(
            "record {:?} has {} fields, want {n}",
            &rec[..1],
            parts.len()
        )));
    }
    Ok(parts)
}

fn parse_xy(xy: &str) -> Result<(u8, u8), MalformedOutput> {
    match xy.as_bytes() {
        [x, y] => Ok((*x, *y)),
        _ => Err(malformed(format!("state {xy:?}"))),
    }
}

fn parse_submodule(sub: &str) -> Result<Option<Submodule>, MalformedOutput> {
    match sub.as_bytes() {
        b"N..." => Ok(None),
        [b'S', c, m, u] => Ok(Some(Submodule {
            commit_changed: *c == b'C',
            modified: *m == b'M',
            untracked: *u == b'U',
        })),
        _ => Err(malformed(format!("submodule state {sub:?}"))),
    }
}

impl Status {
    fn parse_header(&mut self, rec: &str) -> Result<(), MalformedOutput> {
        let rest = rec.strip_prefix("# ").unwrap_or(rec);
        let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
        match name {
            "branch.oid" if value == "(initial)" => self.head.unborn = true,
            "branch.oid" => self.head.commit = value.to_string(),
            "branch.head" if value == "(detached)" => self.head.detached = true,
            "branch.head" => self.head.branch = value.to_string(),
            "branch.upstream" => self.upstream = value.to_string(),
            "branch.ab" => {
                let parsed = value.split_once(' ').and_then(|(a, b)| {
                    Some(AheadBehind {
                        ahead: a.strip_prefix('+').unwrap_or(a).parse().ok()?,
                        behind: b.strip_prefix('-').unwrap_or(b).parse().ok()?,
                    })
                });
                self.ahead_behind = Some(parsed.ok_or_else(|| malformed(format!("branch.ab {value:?}")))?);
            }
            // Other headers (stash…) are ignored.
            _ => {}
        }
        Ok(())
    }

    fn parse_changed(&mut self, rec: &str) -> Result<(), MalformedOutput> {
        let f = fields(rec, 9)?; // 1 XY sub mH mI mW hH hI path
        self.add(EntryKind::Changed, f[8], "", 0, f[1], f[2])
    }

    fn parse_renamed(&mut self, rec: &str, orig: &str) -> Result<(), MalformedOutput> {
        let f = fields(rec, 10)?; // 2 XY sub mH mI mW hH hI Xscore path
        let score = f[8];
        if orig.is_empty() || score.len() < 2 {
            return Err(malformed(format!("rename {score:?}")));
        }
        let kind = if score.starts_with('C') {
            EntryKind::Copied
        } else {
            EntryKind::Renamed
        };
        let value = score
            .get(1..)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| malformed(format!("rename score {score:?}")))?;
        self.add(kind, f[9], orig, value, f[1], f[2])
    }

    fn parse_unmerged(&mut self, rec: &str) -> Result<(), MalformedOutput> {
        let f = fields(rec, 11)?; // u XY sub m1 m2 m3 mW h1 h2 h3 path
        self.add(EntryKind::Unmerged, f[10], "", 0, f[1], f[2])
    }

    fn add(
        &mut self,
        kind: EntryKind,
        path: &str,
        orig_path: &str,
        score: u32,
        xy: &str,
        sub: &str,
    ) -> Result<(), MalformedOutput> {
        let (index, worktree) = parse_xy(xy)?;
        let submodule = parse_submodule(sub)?;
        self.entries.push(Entry {
            kind,
            path: path.to_string(),
            orig_path: orig_path.to_string(),
            index,
            worktree,
            score,
            submodule,
        });
        Ok(())
    }

    fn parse_simple(&mut self, rec: &str, kind: EntryKind) -> Result<(), MalformedOutput> {
        let path = rec
            .get(1..)
            .and_then(|r| r.strip_prefix(' '))
            .filter(|p| !p.is_empty())
            .ok_or_else(|| malformed(format!("record {:?} without path", &rec[..1])))?;
        self.entries.push(Entry {
            kind,
            path: path.to_string(),
            orig_path: String::new(),
            index: UNCHANGED,
            worktree: UNCHANGED,
            score: 0,
            submodule: None,
        });
        Ok(())
    }
}

/// The status command (GIT-010). Submodules only report changed commits,
/// not their own dirty files: it keeps the command fast.
const STATUS_ARGS: &[&str] = &[
    "status",
    "--porcelain=v2",
    "--branch",
    "-z",
    "--untracked-files=all",
    "--ignore-submodules=dirty",
];

impl Git {
    /// Reads the state of the repository at `dir`: branch, upstream, ahead
    /// and behind counts, and changed paths.
    ///
    /// # Errors
    ///
    /// The `GIT_*` codes of the executor, `INTERNAL` for an output that
    /// cannot be read.
    pub fn status(&self, dir: &str, cancel: &CancelToken) -> Result<Status, AppError> {
        let output = self.run(&Command::new(OpKind::Read, Some(dir), STATUS_ARGS), cancel)?;
        parse_status(&output.stdout).map_err(AppError::internal)
    }
}
