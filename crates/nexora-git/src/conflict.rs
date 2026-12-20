//! A file in conflict: what each side did, the blocks left to resolve,
//! and the resolution written back.

use std::ops::Range;

use nexora_core::{AppError, CancelToken, ErrorCode};

use crate::desktop::Side;
use crate::diff::MAX_FILE_VERSION;
use crate::exec::{Command, Git, OpKind};
use crate::patch::{Hunk, parse_patch};
use crate::paths::{check_relative, repo_file};

/// What both sides did to a file in conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConflictKind {
    /// Changed on both sides.
    BothModified,
    /// Added on both sides.
    BothAdded,
    /// Deleted on both sides (a rename on each).
    BothDeleted,
    /// Deleted by us, changed by them.
    DeletedByUs,
    /// Changed by us, deleted by them.
    DeletedByThem,
    /// Added by us only.
    AddedByUs,
    /// Added by them only.
    AddedByThem,
}

impl ConflictKind {
    /// From the versions recorded in the index: base, ours, theirs.
    const fn of(base: bool, ours: bool, theirs: bool) -> Option<Self> {
        Some(match (base, ours, theirs) {
            (true, true, true) => Self::BothModified,
            (false, true, true) => Self::BothAdded,
            (true, false, false) => Self::BothDeleted,
            (true, false, true) => Self::DeletedByUs,
            (true, true, false) => Self::DeletedByThem,
            (false, true, false) => Self::AddedByUs,
            (false, false, true) => Self::AddedByThem,
            (false, false, false) => return None,
        })
    }

    /// Whether `side` still has the file: otherwise keeping that side
    /// deletes it.
    #[must_use]
    pub const fn has(self, side: Side) -> bool {
        match side {
            Side::Ours => matches!(
                self,
                Self::BothModified | Self::BothAdded | Self::DeletedByThem | Self::AddedByUs
            ),
            Side::Theirs => matches!(
                self,
                Self::BothModified | Self::BothAdded | Self::DeletedByUs | Self::AddedByThem
            ),
        }
    }
}

/// Lines changed on both sides. Every text keeps its line endings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConflictBlock {
    /// Our lines.
    pub ours: String,
    /// The lines both sides started from, when known.
    pub base: Option<String>,
    /// Their lines.
    pub theirs: String,
    /// What git calls our side (`HEAD`).
    pub ours_label: String,
    /// What git calls their side (a branch, a commit).
    pub theirs_label: String,
}

/// A part of a file in conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictPart {
    /// Lines without conflict.
    Common(String),
    /// Lines to resolve.
    Block(ConflictBlock),
}

/// The content of a file in conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictContent {
    /// A text, cut at its conflict markers (no block: already resolved).
    Text {
        /// The file as read: a resolution is refused once it changed.
        text: String,
        /// Its parts, in order.
        parts: Vec<ConflictPart>,
    },
    /// A text whose conflict markers do not match.
    BrokenMarkers,
    /// Not a text, too large, a link or a submodule, or deleted on one
    /// side: only a whole side can be kept.
    Whole,
}

/// A file in conflict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// What both sides did.
    pub kind: ConflictKind,
    /// Its content.
    pub content: ConflictContent,
}

/// The label of a marker line (`<<<<<<< HEAD`), when `line` is one.
fn marker(line: &str, sign: char) -> Option<&str> {
    let rest = line.trim_end_matches(['\r', '\n']);
    let rest = rest.strip_prefix(sign.to_string().repeat(7).as_str())?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix(' ')
    }
}

/// Cuts a text at its conflict markers; `None` when they do not match.
#[must_use]
pub fn parse_conflicts(text: &str) -> Option<Vec<ConflictPart>> {
    #[derive(Clone, Copy, PartialEq)]
    enum In {
        Common,
        Ours,
        Base,
        Theirs,
    }
    let mut parts = Vec::new();
    let mut common = String::new();
    let mut block = ConflictBlock::default();
    let mut at = In::Common;
    for line in text.split_inclusive('\n') {
        match at {
            In::Common => {
                if let Some(label) = marker(line, '<') {
                    if !common.is_empty() {
                        parts.push(ConflictPart::Common(std::mem::take(&mut common)));
                    }
                    block.ours_label = label.to_string();
                    at = In::Ours;
                } else if marker(line, '>').is_some() {
                    return None;
                } else {
                    common.push_str(line);
                }
            }
            In::Ours if marker(line, '|').is_some() => {
                block.base = Some(String::new());
                at = In::Base;
            }
            In::Ours | In::Base if marker(line, '=') == Some("") => at = In::Theirs,
            In::Theirs if marker(line, '>').is_some() => {
                block.theirs_label = marker(line, '>').unwrap_or_default().to_string();
                parts.push(ConflictPart::Block(std::mem::take(&mut block)));
                at = In::Common;
            }
            _ if marker(line, '<').is_some() || marker(line, '>').is_some() => return None,
            In::Ours => block.ours.push_str(line),
            In::Base => block.base.get_or_insert_default().push_str(line),
            In::Theirs => block.theirs.push_str(line),
        }
    }
    if at != In::Common {
        return None;
    }
    if !common.is_empty() {
        parts.push(ConflictPart::Common(common));
    }
    Some(parts)
}

fn lines_of(text: &str) -> Vec<&str> {
    text.lines().collect()
}

fn index(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// Old and new lines of a hunk without context, from 0.
fn ranges(h: &Hunk) -> (Range<usize>, Range<usize>) {
    // Without lines, git gives the line before.
    let range = |start: u32, count: u32| {
        let start = if count == 0 {
            index(start)
        } else {
            index(start).saturating_sub(1)
        };
        start..start.saturating_add(index(count))
    };
    (range(h.old_start, h.old_lines), range(h.new_start, h.new_lines))
}

/// Whether the hunk over `new` changes the lines `at`.
fn touches(new: &Range<usize>, at: &Range<usize>) -> bool {
    if new.is_empty() {
        at.start <= new.start && new.start <= at.end
    } else {
        new.start < at.end && new.end > at.start
    }
}

/// One side of the file, with what it changed from the base.
struct SideLines<'a> {
    lines: Vec<&'a str>,
    hunks: Vec<(Range<usize>, Range<usize>)>,
    /// Lines already matched to a block.
    cursor: usize,
}

impl SideLines<'_> {
    /// The lines of the base behind the next block, whose lines are
    /// `wanted` on this side.
    fn base_of(&mut self, wanted: &str) -> Option<Range<usize>> {
        let wanted = lines_of(wanted);
        if wanted.is_empty() {
            return None;
        }
        let at = (self.cursor..self.lines.len().checked_sub(wanted.len())? + 1)
            .map(|i| i..i + wanted.len())
            .find(|r| {
                self.lines[r.clone()] == wanted[..] && self.hunks.iter().any(|(_, new)| touches(new, r))
            })?;
        self.cursor = at.end;
        let before = |r: &&(Range<usize>, Range<usize>)| !touches(&r.1, &at) && r.1.end <= at.start;
        let (added, removed) = self
            .hunks
            .iter()
            .filter(before)
            .fold((0, 0), |(a, d), (old, new)| (a + new.len(), d + old.len()));
        let mut base = (at.start + removed).checked_sub(added)?..0;
        let touched: Vec<_> = self.hunks.iter().filter(|(_, new)| touches(new, &at)).collect();
        let (first, last) = (touched.first()?, touched.last()?);
        base.start = base.start.min(first.0.start);
        // After the last hunk, the lines follow each other on both sides.
        base.end = last.0.end + at.end.saturating_sub(last.1.end);
        Some(base)
    }
}

/// Fills the base of the blocks that git wrote without it.
fn fill_bases(parts: &mut [ConflictPart], base: &str, mut ours: SideLines<'_>, mut theirs: SideLines<'_>) {
    let lines = lines_of(base);
    for part in parts {
        let ConflictPart::Block(b) = part else { continue };
        if b.base.is_some() {
            continue;
        }
        let range = match (ours.base_of(&b.ours), theirs.base_of(&b.theirs)) {
            // Ranges apart: one of them was matched to the wrong lines.
            (Some(a), Some(b)) if a.start <= b.end && b.start <= a.end => {
                a.start.min(b.start)..a.end.max(b.end)
            }
            (Some(a), None) if b.theirs.is_empty() => a,
            (None, Some(a)) if b.ours.is_empty() => a,
            _ => continue,
        };
        b.base = lines
            .get(range)
            .map(|l| l.iter().flat_map(|l| [*l, "\n"]).collect());
    }
}

/// What the index records of a path in conflict.
struct Stages {
    kind: ConflictKind,
    /// Every version is a regular file.
    regular: bool,
}

impl Git {
    fn stages(&self, dir: &str, path: &str, cancel: &CancelToken) -> Result<Stages, AppError> {
        check_relative(path)?;
        let c = Command::new(OpKind::Read, Some(dir), &["ls-files", "--unmerged", "-z"]).paths(&[path]);
        let out = self.run(&c, cancel)?.stdout_text();
        let mut present = [false; 3];
        let mut regular = true;
        // `<mode> <hash> <stage>\t<path>`
        for record in out.split('\0').filter(|r| !r.is_empty()) {
            let fields: Vec<&str> = record.split(['\t', ' ']).take(3).collect();
            let [mode, _, stage] = fields[..] else { continue };
            regular &= mode.starts_with("100");
            if let Some(p) = stage
                .parse::<usize>()
                .ok()
                .and_then(|s| present.get_mut(s.wrapping_sub(1)))
            {
                *p = true;
            }
        }
        let kind = ConflictKind::of(present[0], present[1], present[2])
            .ok_or_else(|| AppError::new(ErrorCode::NotFound))?;
        Ok(Stages { kind, regular })
    }

    /// Reads a file in conflict: what both sides did and its blocks, from
    /// the file on the disk (blocks resolved elsewhere are kept so).
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `NOT_FOUND` (not in conflict), `GIT_*`.
    pub fn conflict(&self, dir: &str, path: &str, cancel: &CancelToken) -> Result<Conflict, AppError> {
        let Stages { kind, regular } = self.stages(dir, path, cancel)?;
        let whole = Conflict {
            kind,
            content: ConflictContent::Whole,
        };
        if !regular || !kind.has(Side::Ours) || !kind.has(Side::Theirs) {
            return Ok(whole);
        }
        let Some(text) = read_text(dir, path) else {
            return Ok(whole);
        };
        let Some(mut parts) = parse_conflicts(&text) else {
            return Ok(Conflict {
                kind,
                content: ConflictContent::BrokenMarkers,
            });
        };
        let missing = |p: &ConflictPart| matches!(p, ConflictPart::Block(b) if b.base.is_none());
        if kind == ConflictKind::BothModified && parts.iter().any(missing) {
            self.add_bases(dir, path, &mut parts, cancel);
        }
        Ok(Conflict {
            kind,
            content: ConflictContent::Text { text, parts },
        })
    }

    /// Best effort: without the base, both sides are still shown.
    fn add_bases(&self, dir: &str, path: &str, parts: &mut [ConflictPart], cancel: &CancelToken) {
        let rel = path.replace('\\', "/");
        let version = |stage: u8| {
            self.blob(dir, &format!(":{stage}:{rel}"), cancel)
                .and_then(|b| String::from_utf8(b).ok())
        };
        let hunks = |stage: u8| {
            let c = Command::new(
                OpKind::Read,
                Some(dir),
                &[
                    "diff",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--unified=0",
                ],
            )
            .arg(format!(":1:{rel}"))
            .arg(format!(":{stage}:{rel}"));
            let out = self.run(&c, cancel).ok()?.stdout_text();
            let file = parse_patch(&out).into_iter().next()?;
            Some(file.hunks.iter().map(ranges).collect::<Vec<_>>())
        };
        let (Some(base), Some(ours), Some(theirs)) = (version(1), version(2), version(3)) else {
            return;
        };
        let (Some(our_hunks), Some(their_hunks)) = (hunks(2), hunks(3)) else {
            return;
        };
        let side = |text, hunks| SideLines {
            lines: lines_of(text),
            hunks,
            cursor: 0,
        };
        fill_bases(parts, &base, side(&ours, our_hunks), side(&theirs, their_hunks));
    }

    /// Writes the resolution of a file in conflict and marks it resolved.
    /// `before` is the text it was made from: a file changed since is left
    /// alone.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (conflict markers left, too large), `CONFLICT`
    /// (changed since), `NOT_FOUND` (not in conflict), `PATH_*`, `GIT_*`.
    pub fn save_resolution(
        &self,
        dir: &str,
        path: &str,
        before: &str,
        after: &str,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        let resolved = parse_conflicts(after)
            .is_some_and(|parts| !parts.iter().any(|p| matches!(p, ConflictPart::Block(_))));
        if !resolved || after.len() > MAX_FILE_VERSION || after.contains('\0') {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "content"));
        }
        if !self.stages(dir, path, cancel)?.regular {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "path"));
        }
        let file = repo_file(dir, path)?;
        {
            let _guard = self.lock_repository(dir, cancel)?;
            if read_text(dir, path).as_deref() != Some(before) {
                return Err(AppError::new(ErrorCode::Conflict).param("path", path));
            }
            if after != before {
                std::fs::write(&file, after).map_err(|e| {
                    AppError::new(ErrorCode::PathAccessDenied)
                        .param("path", file.to_string_lossy())
                        .with_cause(e)
                })?;
            }
        }
        self.write(
            &Command::new(OpKind::Write, Some(dir), &["add"]).paths(&[path]),
            cancel,
        )
        .map(drop)
    }

    /// Keeps one side of a file in conflict and marks it resolved; a side
    /// that deleted the file deletes it.
    ///
    /// # Errors
    ///
    /// `PATH_INVALID`, `NOT_FOUND` (not in conflict), `GIT_*`.
    pub fn resolve_conflict(
        &self,
        dir: &str,
        path: &str,
        side: Side,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        if !self.stages(dir, path, cancel)?.kind.has(side) {
            // Forced: git refuses a file that differs from the last commit.
            let c = Command::new(OpKind::Write, Some(dir), &["rm", "--quiet", "--force"]).paths(&[path]);
            return self.write(&c, cancel).map(drop);
        }
        let flag = match side {
            Side::Ours => "--ours",
            Side::Theirs => "--theirs",
        };
        self.write(
            &Command::new(OpKind::Write, Some(dir), &["checkout", flag]).paths(&[path]),
            cancel,
        )?;
        self.write(
            &Command::new(OpKind::Write, Some(dir), &["add"]).paths(&[path]),
            cancel,
        )
        .map(drop)
    }
}

/// The text of a file of the repository; `None` when it is missing, too
/// large or not a text.
fn read_text(dir: &str, path: &str) -> Option<String> {
    let file = repo_file(dir, path).ok()?;
    let meta = std::fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_VERSION as u64 {
        return None;
    }
    let text = String::from_utf8(std::fs::read(file).ok()?).ok()?;
    (!text.contains('\0')).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::{ConflictPart, parse_conflicts};

    #[test]
    fn the_markers_cut_a_text_in_parts() {
        let text = "a\r\n<<<<<<< HEAD\r\nb\r\n||||||| 123\r\no\r\n=======\r\nc\r\n>>>>>>> topic x\r\nd";
        let parts = parse_conflicts(text).unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], ConflictPart::Common("a\r\n".into()));
        let ConflictPart::Block(b) = &parts[1] else {
            panic!("{parts:?}")
        };
        assert_eq!((b.ours.as_str(), b.theirs.as_str()), ("b\r\n", "c\r\n"));
        assert_eq!(b.base.as_deref(), Some("o\r\n"));
        assert_eq!(
            (b.ours_label.as_str(), b.theirs_label.as_str()),
            ("HEAD", "topic x")
        );
        assert_eq!(parts[2], ConflictPart::Common("d".into()));
    }

    #[test]
    fn markers_that_do_not_match_are_refused() {
        for bad in [
            "<<<<<<< HEAD\na\n",
            "<<<<<<< HEAD\na\n=======\nb\n",
            ">>>>>>> x\n",
            "<<<<<<< a\n<<<<<<< b\n=======\n>>>>>>> c\n",
        ] {
            assert!(parse_conflicts(bad).is_none(), "{bad:?}");
        }
        // Not markers: a title, an arrow.
        let plain = "Title\n=======\n<<<<<<<<\n";
        assert_eq!(
            parse_conflicts(plain).unwrap(),
            [ConflictPart::Common(plain.into())]
        );
        assert!(parse_conflicts("").unwrap().is_empty());
    }
}
