//! Staging, unstaging and discarding some lines of a file: the patch git
//! printed is cut down to the chosen lines, then given to `git apply`.

use std::collections::HashSet;

use nexora_core::{AppError, CancelToken};

use crate::diff::{DiffOptions, DiffSide};
use crate::exec::{Command, Git, OpKind};
use crate::ops::invalid;
use crate::patch::{FileDiff, parse_patch};
use crate::paths::check_relative;
use crate::stash::MAX_DIFF;

/// A changed line: index of its hunk, index of the line inside it.
pub type LineAt = (usize, usize);

/// What to do with the chosen lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineAction {
    /// Add them to the index (from the working tree).
    Stage,
    /// Remove them from the index.
    Unstage,
    /// Give them up in the working tree.
    Discard,
}

impl LineAction {
    /// The side of the diff the action starts from.
    const fn accepts(self, side: DiffSide) -> bool {
        matches!(
            (self, side),
            (Self::Stage, DiffSide::Unstaged | DiffSide::Untracked)
                | (Self::Unstage, DiffSide::Staged)
                | (Self::Discard, DiffSide::Unstaged)
        )
    }
}

/// A hunk being cut down.
#[derive(Default)]
struct Cut {
    body: Vec<u8>,
    old: usize,
    new: usize,
    changed: bool,
    /// The last line kept on each side ends the file without a line break.
    old_ended: bool,
    new_ended: bool,
}

impl Cut {
    /// Adds a line; false when it would follow the end of the file, which
    /// `git apply` would join to the line before.
    fn push(&mut self, kind: u8, rest: &[u8]) -> bool {
        let (old, new) = (kind != b'+', kind != b'-');
        if (old && self.old_ended) || (new && self.new_ended) {
            return false;
        }
        self.old += usize::from(old);
        self.new += usize::from(new);
        self.body.push(kind);
        self.body.extend_from_slice(rest);
        self.body.push(b'\n');
        true
    }
}

/// Where a side of a hunk starts, from 0.
const fn position(start: usize, count: usize) -> usize {
    if count == 0 {
        start
    } else {
        start.saturating_sub(1)
    }
}

/// The number printed for a side of a hunk.
const fn printed(position: usize, count: usize) -> usize {
    if count == 0 { position } else { position + 1 }
}

/// Keeps only the `picked` lines of the patch of one file. `reverse` is for
/// a patch applied backwards: the lines left out must then be those of the
/// new version. `None` when nothing is picked or when the result cannot be
/// written as a patch.
pub(crate) fn cut_patch(raw: &[u8], picked: &HashSet<LineAt>, reverse: bool) -> Option<Vec<u8>> {
    let text = raw.strip_suffix(b"\n").unwrap_or(raw);
    let mut lines = text.split(|b| *b == b'\n').peekable();
    let mut header: Vec<&[u8]> = Vec::new();
    while let Some(line) = lines.next_if(|l| !l.starts_with(b"@@")) {
        header.push(line);
    }
    let mut hunks = Vec::new();
    let (mut total_old, mut total_new) = (0, 0);
    let mut index = 0;
    while let Some(head) = lines.next() {
        let (old_start, old_count, new_start, new_count) = ranges(head)?;
        let mut cut = Cut::default();
        let (mut at, mut kept, mut kind) = (0, false, b' ');
        while let Some(line) = lines.next_if(|l| !l.starts_with(b"@@")) {
            let (first, rest) = line.split_first().map_or((b' ', line), |(f, r)| (*f, r));
            match first {
                b'\\' => {
                    if kept {
                        cut.body.extend_from_slice(line);
                        cut.body.push(b'\n');
                        cut.old_ended |= kind != b'+';
                        cut.new_ended |= kind != b'-';
                    }
                    continue;
                }
                b'+' | b'-' if picked.contains(&(index, at)) => {
                    (kept, kind) = (true, first);
                    cut.changed = true;
                }
                // Left out: the side the patch is applied to keeps it.
                b'+' | b'-' => (kept, kind) = ((first == b'+') == reverse, b' '),
                _ => (kept, kind) = (true, b' '),
            }
            at += 1;
            if kept && !cut.push(kind, rest) {
                return None;
            }
        }
        index += 1;
        if !cut.changed {
            continue;
        }
        // The side the patch is applied to does not move; the other one
        // follows the lines added and removed before.
        let (old, new) = if reverse {
            let new = position(new_start, new_count);
            ((new + total_old).checked_sub(total_new)?, new)
        } else {
            let old = position(old_start, old_count);
            (old, (old + total_new).checked_sub(total_old)?)
        };
        total_old += cut.old;
        total_new += cut.new;
        hunks.extend_from_slice(
            format!(
                "@@ -{},{} +{},{} @@\n",
                printed(old, cut.old),
                cut.old,
                printed(new, cut.new),
                cut.new
            )
            .as_bytes(),
        );
        hunks.append(&mut cut.body);
    }
    if hunks.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for line in head_of(&header, total_old > 0, total_new > 0) {
        out.extend_from_slice(&line);
        out.push(b'\n');
    }
    out.append(&mut hunks);
    Some(out)
}

/// The header of the cut patch: a file created or deleted in part is a file
/// modified.
fn head_of(header: &[&[u8]], has_old: bool, has_new: bool) -> Vec<Vec<u8>> {
    let value = |prefix: &[u8]| header.iter().find_map(|l| l.strip_prefix(prefix));
    let other = |path: &[u8], to: u8| {
        let mut path = path.to_vec();
        // `a/…`, or `"a/…` when quoted.
        if let Some(side) = path.iter_mut().find(|b| **b != b'"') {
            *side = to;
        }
        path
    };
    let created = has_old && header.iter().any(|l| l.starts_with(b"new file mode "));
    let deleted = has_new && header.iter().any(|l| l.starts_with(b"deleted file mode "));
    header
        .iter()
        .filter(|l| {
            !(l.starts_with(b"index ")
                || created && l.starts_with(b"new file mode ")
                || deleted && l.starts_with(b"deleted file mode "))
        })
        .map(|l| match (l.strip_prefix(b"--- "), l.strip_prefix(b"+++ ")) {
            (Some(_), _) if created => {
                [b"--- ".to_vec(), other(value(b"+++ ").unwrap_or_default(), b'a')].concat()
            }
            (_, Some(_)) if deleted => {
                [b"+++ ".to_vec(), other(value(b"--- ").unwrap_or_default(), b'b')].concat()
            }
            _ => l.to_vec(),
        })
        .collect()
}

/// Reads `@@ -1,3 +1,4 @@`.
fn ranges(head: &[u8]) -> Option<(usize, usize, usize, usize)> {
    let text = String::from_utf8_lossy(head);
    let mut parts = text.split(' ').skip(1);
    let mut side = |sign: char| {
        let part = parts.next()?.strip_prefix(sign)?;
        let (start, count) = part.split_once(',').unwrap_or((part, "1"));
        Some((start.parse().ok()?, count.parse().ok()?))
    };
    let (old, new): ((usize, usize), (usize, usize)) = (side('-')?, side('+')?);
    Some((old.0, old.1, new.0, new.1))
}

impl Git {
    /// Stages, unstages or discards the `picked` lines of the diff `shown`,
    /// read with `o`. Nothing is done when the file changed since.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`lines` when they cannot be taken alone, `diff`
    /// when the file changed since), `PATH_INVALID`, and the `GIT_*` codes.
    pub fn apply_lines(
        &self,
        dir: &str,
        o: &DiffOptions,
        shown: &FileDiff,
        picked: &HashSet<LineAt>,
        action: LineAction,
        cancel: &CancelToken,
    ) -> Result<(), AppError> {
        check_relative(&o.path)?;
        if !action.accepts(o.side) || o.ignore_whitespace {
            return Err(invalid("lines"));
        }
        let raw = self.run(&Self::diff_command(dir, o).max_output(MAX_DIFF), cancel)?;
        let now = parse_patch(&raw.stdout_text()).into_iter().next();
        if now.is_none_or(|f| f.hunks != shown.hunks) {
            return Err(invalid("diff"));
        }
        let reverse = action != LineAction::Stage;
        let patch = cut_patch(&raw.stdout, picked, reverse).ok_or_else(|| invalid("lines"))?;
        let mut c = Command::new(OpKind::Write, Some(dir), &["apply", "--whitespace=nowarn"]);
        if action != LineAction::Discard {
            c = c.arg("--cached");
        }
        if reverse {
            c = c.arg("--reverse");
        }
        self.write(&c.arg("-").stdin(patch), cancel).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(raw: &str, picked: &[LineAt], reverse: bool) -> Option<String> {
        cut_patch(raw.as_bytes(), &picked.iter().copied().collect(), reverse)
            .map(|b| String::from_utf8(b).unwrap())
    }

    const PATCH: &str = "diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n\
        @@ -1,3 +1,3 @@ fn\n a\n-b\n+B\n c\n@@ -10,2 +10,3 @@\n j\n+J\n k\n";

    #[test]
    fn the_lines_left_out_stay_on_the_side_applied_to() {
        let head = "diff --git a/f b/f\n--- a/f\n+++ b/f\n";
        assert_eq!(
            cut(PATCH, &[(0, 2), (1, 1)], false).unwrap(),
            format!("{head}@@ -1,3 +1,4 @@\n a\n b\n+B\n c\n@@ -10,2 +11,3 @@\n j\n+J\n k\n")
        );
        assert_eq!(
            cut(PATCH, &[(0, 1)], true).unwrap(),
            format!("{head}@@ -1,4 +1,3 @@\n a\n-b\n B\n c\n")
        );
        assert_eq!(cut(PATCH, &[], false), None);
        assert_eq!(cut(PATCH, &[(0, 0)], false), None, "a line that did not change");
    }

    #[test]
    fn nothing_follows_the_end_of_a_file() {
        let patch = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1,2 @@\n-a\n\
            \\ No newline at end of file\n+a\n+b\n\\ No newline at end of file\n";
        assert_eq!(cut(patch, &[(0, 2)], false), None, "it would give \"ab\"");
        assert_eq!(cut(patch, &[(0, 0)], true), None);
        assert!(cut(patch, &[(0, 0), (0, 1), (0, 2)], false).is_some());
    }

    #[test]
    fn a_file_created_in_part_is_modified() {
        let patch = "diff --git \"a/\\303\\251\" \"b/\\303\\251\"\nnew file mode 100644\nindex 0..1\n\
            --- /dev/null\n+++ \"b/\\303\\251\"\n@@ -0,0 +1,2 @@\n+x\n+y\n";
        let back = cut(patch, &[(0, 1)], true).unwrap();
        assert_eq!(
            back,
            "diff --git \"a/\\303\\251\" \"b/\\303\\251\"\n--- \"a/\\303\\251\"\n+++ \"b/\\303\\251\"\n\
             @@ -1,1 +1,2 @@\n x\n+y\n"
        );
        let staged = cut(patch, &[(0, 1)], false).unwrap();
        assert!(staged.contains("new file mode") && staged.ends_with("@@ -0,0 +1,1 @@\n+y\n"));
    }
}
