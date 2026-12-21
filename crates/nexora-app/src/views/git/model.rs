//! What the Git view computes without drawing: the sections of the
//! changes, their folder tree, the side-by-side rows of a diff, the words
//! changed inside a line, and the commit drafts kept between sessions.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;
use std::path::Path;

use imara_diff::{Algorithm, Diff, InternedInput};
use nexora_git::{DiffLine, Entry, EntryKind, Hunk, LineKind};

/// A part of the changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    /// Files in conflict.
    Conflicts,
    /// Staged changes.
    Staged,
    /// Changes not staged.
    Changes,
    /// New files.
    Untracked,
}

impl Section {
    /// The sections, in the order shown.
    pub const ALL: [Section; 4] = [
        Section::Conflicts,
        Section::Staged,
        Section::Changes,
        Section::Untracked,
    ];

    /// Stable identifier (keys, translation suffix).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Section::Conflicts => "conflicts",
            Section::Staged => "staged",
            Section::Changes => "changes",
            Section::Untracked => "untracked",
        }
    }
}

/// A changed file in one section; a file staged and changed again is in
/// two sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeItem {
    /// `section:path`.
    pub key: String,
    /// Its section.
    pub section: Section,
    /// The path, `/`-separated.
    pub path: String,
    /// Source of a rename or a copy.
    pub orig_path: String,
    /// `M`, `A`, `D`, `R`, `C`, `T`, `U` (conflict) or `?` (untracked).
    pub letter: char,
}

/// The letter shown for a side of an entry.
fn letter_of(entry: &Entry, section: Section) -> char {
    match section {
        Section::Conflicts => 'U',
        Section::Untracked => '?',
        Section::Staged | Section::Changes => {
            let raw = if section == Section::Staged {
                entry.index
            } else {
                entry.worktree
            };
            if raw == nexora_git::UNCHANGED || raw == 0 {
                'M'
            } else {
                char::from(raw)
            }
        }
    }
}

/// Splits the changed files into sections, keeping those whose path
/// contains `filter` (case ignored).
#[must_use]
pub fn items_of(entries: &[Entry], filter: &str) -> Vec<ChangeItem> {
    let needle = filter.trim().to_lowercase();
    let mut items = Vec::new();
    for entry in entries {
        if !needle.is_empty() && !entry.path.to_lowercase().contains(&needle) {
            continue;
        }
        let sections: &[Section] = match entry.kind {
            EntryKind::Ignored => &[],
            EntryKind::Unmerged => &[Section::Conflicts],
            EntryKind::Untracked => &[Section::Untracked],
            _ => match (entry.staged(), entry.unstaged()) {
                (true, true) => &[Section::Staged, Section::Changes],
                (true, false) => &[Section::Staged],
                (false, true) => &[Section::Changes],
                (false, false) => &[],
            },
        };
        for &section in sections {
            items.push(ChangeItem {
                key: format!("{}:{}", section.id(), entry.path),
                section,
                path: entry.path.clone(),
                orig_path: entry.orig_path.clone(),
                letter: letter_of(entry, section),
            });
        }
    }
    items
}

/// Whether `entry` leaves the list once staged; otherwise it is changed as
/// git is about to.
fn stage_entry(entry: &mut Entry) -> bool {
    match entry.kind {
        EntryKind::Untracked => {
            entry.kind = EntryKind::Changed;
            entry.index = b'A';
            entry.worktree = nexora_git::UNCHANGED;
        }
        EntryKind::Changed if entry.worktree == b'D' && entry.index == b'A' => return true,
        EntryKind::Changed if entry.unstaged() => {
            if entry.index == nexora_git::UNCHANGED || entry.worktree == b'D' {
                entry.index = entry.worktree;
            }
            entry.worktree = nexora_git::UNCHANGED;
        }
        _ => {}
    }
    false
}

/// Whether `entry` leaves the list once unstaged; otherwise it is changed
/// as git is about to.
fn unstage_entry(entry: &mut Entry) -> bool {
    if entry.kind != EntryKind::Changed || !entry.staged() {
        return false;
    }
    if entry.index == b'A' {
        if entry.worktree == b'D' {
            return true;
        }
        entry.kind = EntryKind::Untracked;
        entry.index = b'?';
        entry.worktree = b'?';
        return false;
    }
    if entry.worktree == nexora_git::UNCHANGED {
        entry.worktree = entry.index;
    }
    entry.index = nexora_git::UNCHANGED;
    false
}

/// The changes as they will be once `paths` (all of them when `None`) are
/// staged, or unstaged: shown at once, until git is read again. What cannot
/// be told for sure (conflicts, renames, submodules) is left as it is.
#[must_use]
pub fn after_index_change(entries: &[Entry], paths: Option<&[String]>, stage: bool) -> Vec<Entry> {
    let chosen: Option<HashSet<&str>> = paths.map(|p| p.iter().map(String::as_str).collect());
    let mut seen = HashSet::new();
    // A file deleted from the index and present again is listed twice.
    let twice: HashSet<&str> = entries
        .iter()
        .map(|e| e.path.as_str())
        .filter(|p| !seen.insert(*p))
        .collect();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut entry = entry.clone();
        let concerned = chosen.as_ref().is_none_or(|c| c.contains(entry.path.as_str()))
            && entry.submodule.is_none()
            && !twice.contains(entry.path.as_str());
        let gone = concerned
            && if stage {
                stage_entry(&mut entry)
            } else {
                unstage_entry(&mut entry)
            };
        if !gone {
            out.push(entry);
        }
    }
    // The order of git: tracked files, conflicts, then new files.
    out.sort_by(|a, b| {
        let rank = |e: &Entry| match e.kind {
            EntryKind::Unmerged => 1,
            EntryKind::Untracked => 2,
            EntryKind::Ignored => 3,
            _ => 0,
        };
        rank(a).cmp(&rank(b)).then_with(|| a.path.cmp(&b.path))
    });
    out
}

/// The colour family of a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetterTone {
    /// Added, untracked.
    Added,
    /// Modified, type changed.
    Modified,
    /// Deleted.
    Deleted,
    /// Renamed, copied.
    Renamed,
    /// In conflict.
    Conflict,
}

/// The tone of a letter.
#[must_use]
pub fn tone_of(letter: char) -> LetterTone {
    match letter {
        'A' | '?' => LetterTone::Added,
        'D' => LetterTone::Deleted,
        'U' => LetterTone::Conflict,
        'R' | 'C' => LetterTone::Renamed,
        _ => LetterTone::Modified,
    }
}

/// `src/app/main.rs` → (`src/app`, `main.rs`).
#[must_use]
pub fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// A row of a section shown as a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeRow {
    /// A folder: its path (key of its expanded state), its name, its depth.
    Folder {
        /// `/`-separated path.
        path: String,
        /// Last part, or the chain of folders that hold a single folder.
        name: String,
        /// Indentation level.
        depth: usize,
        /// Its content is shown.
        expanded: bool,
    },
    /// A file: its index in the items given, its depth.
    File {
        /// Index in the items.
        item: usize,
        /// Indentation level.
        depth: usize,
    },
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<usize>,
}

/// The rows of `items` as a tree of folders (folders first, by name; a
/// chain of folders holding one folder is shown on one row). The folders
/// of `collapsed` hide their content.
#[must_use]
pub fn tree_rows<S: std::hash::BuildHasher>(
    items: &[&ChangeItem],
    indexes: &[usize],
    collapsed: &HashSet<String, S>,
) -> Vec<TreeRow> {
    let mut root = Folder::default();
    for (&item, &index) in items.iter().zip(indexes) {
        let (dir, _) = split_path(&item.path);
        let mut folder = &mut root;
        if !dir.is_empty() {
            for part in dir.split('/') {
                folder = folder.folders.entry(part.to_string()).or_default();
            }
        }
        folder.files.push(index);
    }
    let mut rows = Vec::new();
    walk(&root, "", 0, items, indexes, collapsed, &mut rows);
    rows
}

fn walk<S: std::hash::BuildHasher>(
    folder: &Folder,
    prefix: &str,
    depth: usize,
    items: &[&ChangeItem],
    indexes: &[usize],
    collapsed: &HashSet<String, S>,
    rows: &mut Vec<TreeRow>,
) {
    for (name, mut child) in &folder.folders {
        let mut path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let mut label = name.clone();
        while child.files.is_empty() && child.folders.len() == 1 {
            let Some((next, inner)) = child.folders.iter().next() else {
                break;
            };
            path = format!("{path}/{next}");
            label = format!("{label}/{next}");
            child = inner;
        }
        let expanded = !collapsed.contains(&path);
        rows.push(TreeRow::Folder {
            path: path.clone(),
            name: label,
            depth,
            expanded,
        });
        if expanded {
            walk(child, &path, depth + 1, items, indexes, collapsed, rows);
        }
    }
    let mut files = folder.files.clone();
    let name_of = |index: &usize| {
        indexes
            .iter()
            .position(|i| i == index)
            .map(|p| split_path(&items[p].path).1.to_lowercase())
    };
    files.sort_by_key(|i| name_of(i));
    rows.extend(files.into_iter().map(|item| TreeRow::File { item, depth }));
}

/// A row of a side-by-side diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SplitRow {
    /// The header of a hunk.
    Header(usize),
    /// A line on each side, or on one side only (hunk, line).
    Lines {
        /// The old line: hunk and line indexes.
        left: Option<(usize, usize)>,
        /// The new line.
        right: Option<(usize, usize)>,
    },
}

/// Pairs the lines of the hunks: context on both sides, then each run of
/// deleted lines next to the run of added lines that follows.
#[must_use]
pub fn split_rows(hunks: &[Hunk]) -> Vec<SplitRow> {
    let mut rows = Vec::new();
    for (h, hunk) in hunks.iter().enumerate() {
        rows.push(SplitRow::Header(h));
        let lines = &hunk.lines;
        let mut i = 0;
        while i < lines.len() {
            if lines[i].kind == LineKind::Context {
                rows.push(SplitRow::Lines {
                    left: Some((h, i)),
                    right: Some((h, i)),
                });
                i += 1;
                continue;
            }
            let deleted_start = i;
            while i < lines.len() && lines[i].kind == LineKind::Deleted {
                i += 1;
            }
            let added_start = i;
            while i < lines.len() && lines[i].kind == LineKind::Added {
                i += 1;
            }
            let (deleted, added) = (added_start - deleted_start, i - added_start);
            for k in 0..deleted.max(added) {
                rows.push(SplitRow::Lines {
                    left: (k < deleted).then_some((h, deleted_start + k)),
                    right: (k < added).then_some((h, added_start + k)),
                });
            }
        }
    }
    rows
}

/// Lines longer than this are not compared word by word.
const MAX_INTRA_LINE: usize = 1000;

/// The pairs of a hunk compared word by word: each deleted line of a run
/// with the added line at the same place in the run that follows.
#[must_use]
pub fn line_pairs(lines: &[DiffLine]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind != LineKind::Deleted {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && lines[i].kind == LineKind::Deleted {
            i += 1;
        }
        let added = i;
        while i < lines.len() && lines[i].kind == LineKind::Added {
            i += 1;
        }
        pairs.extend((0..(added - start).min(i - added)).map(|k| (start + k, added + k)));
    }
    pairs
}

/// Words, runs of spaces and single punctuation marks.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let mut previous: Option<u8> = None;
    for (i, c) in text.char_indices() {
        let k = class(c);
        if previous.is_some_and(|p| p != k || k == 2) {
            out.push(&text[start..i]);
            start = i;
        }
        previous = Some(k);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// The byte ranges that differ between an old and a new line, word by
/// word; nothing when the lines are long or share almost nothing.
#[must_use]
pub fn intra_line(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    if old.len() > MAX_INTRA_LINE || new.len() > MAX_INTRA_LINE || old == new {
        return (Vec::new(), Vec::new());
    }
    let (before, after) = (words(old), words(new));
    let mut input = InternedInput::default();
    input.update_before(before.iter().copied());
    input.update_after(after.iter().copied());
    let diff = Diff::compute(Algorithm::Histogram, &input);
    let offsets = |tokens: &[&str]| {
        let mut at = 0;
        let mut out = Vec::with_capacity(tokens.len() + 1);
        for t in tokens {
            out.push(at);
            at += t.len();
        }
        out.push(at);
        out
    };
    let (ob, oa) = (offsets(&before), offsets(&after));
    let mut removed = Vec::new();
    let mut added = Vec::new();
    for hunk in diff.hunks() {
        let (b, a) = (hunk.before, hunk.after);
        if b.start < b.end {
            removed.push(ob[b.start as usize]..ob[b.end as usize]);
        }
        if a.start < a.end {
            added.push(oa[a.start as usize]..oa[a.end as usize]);
        }
    }
    let changed: usize = removed.iter().chain(&added).map(ExactSizeIterator::len).sum();
    // Lines rewritten from end to end read better without highlights.
    if changed * 10 > (old.len() + new.len()) * 7 {
        return (Vec::new(), Vec::new());
    }
    (removed, added)
}

/// The conventional length of a commit title, and the length after which
/// it is too long.
pub const TITLE_SOFT: usize = 50;
/// See [`TITLE_SOFT`].
pub const TITLE_MAX: usize = 72;

/// The message given to git: title, blank line, body.
#[must_use]
pub fn commit_message(title: &str, body: &str) -> String {
    let (title, body) = (title.trim(), body.trim());
    if body.is_empty() {
        title.to_string()
    } else {
        format!("{title}\n\n{body}")
    }
}

/// A commit message being written.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Draft {
    /// First line.
    pub title: String,
    /// The rest.
    pub body: String,
}

/// The commit messages being written, per project, kept between sessions
/// in `commit-drafts.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Drafts {
    /// By project.
    pub drafts: BTreeMap<String, Draft>,
}

/// The file of the drafts.
#[must_use]
pub fn drafts_file(data: &Path) -> std::path::PathBuf {
    data.join("commit-drafts.json")
}

impl Drafts {
    /// The drafts saved in `path`; none when it is missing or damaged.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    /// Saves the draft of a project (an empty one is forgotten).
    ///
    /// # Errors
    ///
    /// I/O errors.
    pub fn save(path: &Path, project_id: &str, draft: &Draft) -> std::io::Result<()> {
        let mut drafts = Self::load(path);
        if draft.title.trim().is_empty() && draft.body.trim().is_empty() {
            if drafts.drafts.remove(project_id).is_none() {
                return Ok(());
            }
        } else {
            drafts.drafts.insert(project_id.to_string(), draft.clone());
        }
        let data = serde_json::to_vec_pretty(&drafts)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

#[cfg(test)]
mod tests {
    use nexora_git::DiffLine;

    use super::*;

    fn entry(kind: EntryKind, path: &str, index: u8, worktree: u8) -> Entry {
        Entry {
            kind,
            path: path.into(),
            orig_path: String::new(),
            index,
            worktree,
            score: 0,
            submodule: None,
        }
    }

    #[test]
    fn entries_are_split_into_sections() {
        let entries = [
            entry(EntryKind::Changed, "src/a.rs", b'M', b'M'),
            entry(EntryKind::Changed, "b.rs", b'.', b'D'),
            entry(EntryKind::Unmerged, "c.rs", b'U', b'U'),
            entry(EntryKind::Untracked, "new.txt", b'?', b'?'),
            entry(EntryKind::Ignored, "target", b'!', b'!'),
        ];
        let items = items_of(&entries, "");
        let got: Vec<_> = items
            .iter()
            .map(|i| (i.section, i.path.as_str(), i.letter))
            .collect();
        assert_eq!(
            got,
            [
                (Section::Staged, "src/a.rs", 'M'),
                (Section::Changes, "src/a.rs", 'M'),
                (Section::Changes, "b.rs", 'D'),
                (Section::Conflicts, "c.rs", 'U'),
                (Section::Untracked, "new.txt", '?'),
            ]
        );
        assert_eq!(items_of(&entries, " SRC ").len(), 2);
        assert_eq!(tone_of('?'), LetterTone::Added);
        assert_eq!(tone_of('R'), LetterTone::Renamed);
        assert_eq!(split_path("a/b/c.rs"), ("a/b", "c.rs"));
        assert_eq!(split_path("c.rs"), ("", "c.rs"));
    }

    #[test]
    fn an_index_change_is_shown_before_git_is_read() {
        let entries = [
            entry(EntryKind::Changed, "a.rs", b'.', b'M'),
            entry(EntryKind::Changed, "b.rs", b'M', b'D'),
            entry(EntryKind::Changed, "c.rs", b'A', b'D'),
            entry(EntryKind::Changed, "z.rs", b'M', b'.'),
            entry(EntryKind::Unmerged, "k.rs", b'U', b'U'),
            entry(EntryKind::Untracked, "new.rs", b'?', b'?'),
        ];
        let show = |entries: &[Entry]| {
            entries
                .iter()
                .map(|e| format!("{}{} {}", char::from(e.index), char::from(e.worktree), e.path))
                .collect::<Vec<_>>()
        };
        let staged = after_index_change(&entries, None, true);
        assert_eq!(
            show(&staged),
            ["M. a.rs", "D. b.rs", "A. new.rs", "M. z.rs", "UU k.rs"]
        );
        let one = after_index_change(&entries, Some(&["new.rs".into()]), true);
        assert_eq!(
            show(&one),
            [".M a.rs", "MD b.rs", "AD c.rs", "A. new.rs", "M. z.rs", "UU k.rs"]
        );
        assert_eq!(
            show(&after_index_change(&staged, None, false)),
            [".M a.rs", ".D b.rs", ".M z.rs", "UU k.rs", "?? new.rs"]
        );
        // Listed twice: only git knows what it becomes.
        let twice = [
            entry(EntryKind::Changed, "a.rs", b'D', b'.'),
            entry(EntryKind::Untracked, "a.rs", b'?', b'?'),
        ];
        assert_eq!(after_index_change(&twice, None, true), twice);
    }

    #[test]
    fn a_tree_groups_folders_and_collapses_chains() {
        let paths = [
            "src/app/main.rs",
            "src/app/lib.rs",
            "src/z.rs",
            "README.md",
            "a/b/c/d.rs",
        ];
        let items: Vec<ChangeItem> = paths
            .iter()
            .map(|p| ChangeItem {
                key: (*p).into(),
                section: Section::Changes,
                path: (*p).into(),
                orig_path: String::new(),
                letter: 'M',
            })
            .collect();
        let refs: Vec<&ChangeItem> = items.iter().collect();
        let indexes: Vec<usize> = (0..items.len()).collect();
        let rows = tree_rows(&refs, &indexes, &HashSet::new());
        let shown: Vec<String> = rows
            .iter()
            .map(|r| match r {
                TreeRow::Folder { name, depth, .. } => format!("{depth}:{name}/"),
                TreeRow::File { item, depth } => format!("{depth}:{}", split_path(&items[*item].path).1),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "0:a/b/c/",
                "1:d.rs",
                "0:src/",
                "1:app/",
                "2:lib.rs",
                "2:main.rs",
                "1:z.rs",
                "0:README.md"
            ]
        );
        let collapsed = HashSet::from(["src".to_string()]);
        let rows = tree_rows(&refs, &indexes, &collapsed);
        assert_eq!(rows.len(), 4);
        assert!(matches!(&rows[2], TreeRow::Folder { expanded: false, .. }));
    }

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine {
            kind,
            text: text.into(),
            old: 0,
            new: 0,
            no_newline: false,
        }
    }

    #[test]
    fn side_by_side_rows_pair_deletions_with_additions() {
        let hunk = Hunk {
            lines: vec![
                line(LineKind::Context, "a"),
                line(LineKind::Deleted, "b"),
                line(LineKind::Deleted, "c"),
                line(LineKind::Added, "B"),
                line(LineKind::Context, "d"),
                line(LineKind::Added, "e"),
            ],
            ..Hunk::default()
        };
        let rows = split_rows(std::slice::from_ref(&hunk));
        assert_eq!(
            rows,
            [
                SplitRow::Header(0),
                SplitRow::Lines {
                    left: Some((0, 0)),
                    right: Some((0, 0))
                },
                SplitRow::Lines {
                    left: Some((0, 1)),
                    right: Some((0, 3))
                },
                SplitRow::Lines {
                    left: Some((0, 2)),
                    right: None
                },
                SplitRow::Lines {
                    left: Some((0, 4)),
                    right: Some((0, 4))
                },
                SplitRow::Lines {
                    left: None,
                    right: Some((0, 5))
                },
            ]
        );
        assert_eq!(line_pairs(&hunk.lines), [(1, 3)]);
    }

    #[test]
    fn changed_words_are_found_inside_a_line() {
        let (old, new) = intra_line("let total = count + 1;", "let total = count + 2;");
        assert_eq!(old, [Range { start: 20, end: 21 }]);
        assert_eq!(new, [Range { start: 20, end: 21 }]);
        let (old, new) = intra_line("fn a()", "fn a()");
        assert!(old.is_empty() && new.is_empty());
        let (old, _) = intra_line("completely different", "nothing alike here at all");
        assert_eq!(old.len(), 0);
        let long = "x".repeat(2000);
        assert_eq!(intra_line(&long, "y").0.len(), 0);
        let (old, new) = intra_line("café crème", "café noir");
        assert_eq!(&"café crème"[old[0].clone()], "crème");
        assert_eq!(&"café noir"[new[0].clone()], "noir");
    }

    #[test]
    fn drafts_are_kept_per_project() {
        let dir = tempfile::tempdir().unwrap();
        let path = drafts_file(dir.path());
        assert_eq!(Drafts::load(&path), Drafts::default());
        let draft = Draft {
            title: "feat: x".into(),
            body: "why".into(),
        };
        Drafts::save(&path, "p1", &draft).unwrap();
        assert_eq!(Drafts::load(&path).drafts.get("p1"), Some(&draft));
        Drafts::save(&path, "p1", &Draft::default()).unwrap();
        assert!(Drafts::load(&path).drafts.is_empty());
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(Drafts::load(&path), Drafts::default());
        assert_eq!(commit_message(" t ", "\n b \n"), "t\n\nb");
        assert_eq!(commit_message("t", "  "), "t");
    }
}
