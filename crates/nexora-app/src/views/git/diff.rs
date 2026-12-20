//! Drawing of a diff: unified or side by side, coloured, with the words
//! changed inside a line highlighted. Used for a changed file, a commit
//! and a stash entry.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, FontWeight, HighlightStyle, Hsla, IntoElement, ParentElement, SharedString, Styled,
    StyledText, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_git::{FileDiff, FileStatus, LineKind};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::scroll::Scrollable as _;

use super::model::{SplitRow, intra_line, line_pairs, split_rows};

/// How a diff is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// One column, deletions then additions.
    #[default]
    Unified,
    /// Old version on the left, new on the right.
    Split,
}

/// A row of the drawn diff.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    /// The path of a file (several files only).
    File(usize),
    /// A sentence about a file (binary, rename, mode, empty).
    Note(usize, Note),
    /// The header of a hunk.
    Hunk(usize, usize),
    /// A line in the unified layout (file, hunk, line).
    Line(usize, usize, usize),
    /// A row of the side-by-side layout.
    Pair {
        file: usize,
        left: Option<(usize, usize)>,
        right: Option<(usize, usize)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    Binary,
    Renamed,
    Copied,
    Mode,
    Empty,
}

/// A diff ready to draw: its rows in both layouts, and the changed words.
#[derive(Debug)]
pub struct Prepared {
    files: Vec<FileDiff>,
    unified: Vec<Row>,
    split: Vec<Row>,
    /// (file, hunk, line) → byte ranges changed inside the line.
    words: HashMap<(usize, usize, usize), Vec<Range<usize>>>,
}

impl Prepared {
    /// The files of the diff.
    #[must_use]
    pub fn files(&self) -> &[FileDiff] {
        &self.files
    }

    /// Nothing to show.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

fn notes(file: &FileDiff) -> Vec<Note> {
    let mut notes = Vec::new();
    match file.status {
        FileStatus::Renamed if !file.old_path.is_empty() => notes.push(Note::Renamed),
        FileStatus::Copied if !file.old_path.is_empty() => notes.push(Note::Copied),
        _ => {}
    }
    if !file.old_mode.is_empty() && !file.new_mode.is_empty() && file.old_mode != file.new_mode {
        notes.push(Note::Mode);
    }
    if file.binary {
        notes.push(Note::Binary);
    } else if file.hunks.is_empty() && notes.is_empty() {
        notes.push(Note::Empty);
    }
    notes
}

/// Computes the rows of `files`; `headers` shows the path of each file.
#[must_use]
pub fn prepare(files: Vec<FileDiff>, headers: bool) -> Prepared {
    let mut unified = Vec::new();
    let mut split = Vec::new();
    let mut words = HashMap::new();
    for (f, file) in files.iter().enumerate() {
        if headers {
            unified.push(Row::File(f));
            split.push(Row::File(f));
        }
        for note in notes(file) {
            unified.push(Row::Note(f, note));
            split.push(Row::Note(f, note));
        }
        for (h, hunk) in file.hunks.iter().enumerate() {
            unified.push(Row::Hunk(f, h));
            unified.extend((0..hunk.lines.len()).map(|i| Row::Line(f, h, i)));
            for (old, new) in line_pairs(&hunk.lines) {
                let (removed, added) = intra_line(&hunk.lines[old].text, &hunk.lines[new].text);
                if !removed.is_empty() || !added.is_empty() {
                    words.insert((f, h, old), removed);
                    words.insert((f, h, new), added);
                }
            }
        }
        for row in split_rows(&file.hunks) {
            split.push(match row {
                SplitRow::Header(h) => Row::Hunk(f, h),
                SplitRow::Lines { left, right } => Row::Pair { file: f, left, right },
            });
        }
    }
    Prepared {
        files,
        unified,
        split,
        words,
    }
}

/// Height of a row.
const ROW: f32 = 20.0;
/// Width of a line number.
const GUTTER: f32 = 44.0;

struct Colors {
    added_bg: Hsla,
    deleted_bg: Hsla,
    added_word: Hsla,
    deleted_word: Hsla,
    hunk_bg: Hsla,
    empty_bg: Hsla,
    text: Hsla,
    muted: Hsla,
    faint: Hsla,
    border: Hsla,
    added: Hsla,
    deleted: Hsla,
}

impl Colors {
    fn of(theme: &Theme) -> Self {
        let p = theme.palette;
        Self {
            added_bg: p.git_added.alpha(0.12).into(),
            deleted_bg: p.git_deleted.alpha(0.12).into(),
            added_word: p.git_added.alpha(0.35).into(),
            deleted_word: p.git_deleted.alpha(0.35).into(),
            hunk_bg: p.info.alpha(0.08).into(),
            empty_bg: p.bg_subtle.into(),
            text: p.text.into(),
            muted: p.text_muted.into(),
            faint: p.text_faint.into(),
            border: p.border.into(),
            added: p.git_added.into(),
            deleted: p.git_deleted.into(),
        }
    }
}

fn note_text(file: &FileDiff, note: Note) -> Msg {
    match note {
        Note::Binary => msg!("git-diff-binary"),
        Note::Empty => msg!("git-diff-empty"),
        Note::Mode => msg!(
            "git-diff-mode",
            from = file.old_mode.clone(),
            to = file.new_mode.clone()
        ),
        Note::Renamed => msg!(
            "git-diff-renamed",
            from = file.old_path.clone(),
            to = file.path.clone(),
            similarity = i64::from(file.similarity)
        ),
        Note::Copied => msg!(
            "git-diff-copied",
            from = file.old_path.clone(),
            to = file.path.clone(),
            similarity = i64::from(file.similarity)
        ),
    }
}

fn number(n: u32, colors: &Colors) -> impl IntoElement {
    div()
        .w(px(GUTTER))
        .flex_none()
        .pr(px(6.0))
        .flex()
        .justify_end()
        .text_color(colors.faint)
        .when(n > 0, |d| d.child(n.to_string()))
}

/// The text of a line with its changed words.
fn line_text(text: &str, words: Option<&Vec<Range<usize>>>, word_bg: Hsla) -> AnyElement {
    let shown: SharedString = text.trim_end_matches(['\r', '\n']).replace('\t', "    ").into();
    match words {
        Some(ranges) if !ranges.is_empty() && !text.contains('\t') => {
            let highlights = ranges
                .iter()
                .filter(|r| r.end <= shown.len())
                .map(|r| {
                    (
                        r.clone(),
                        HighlightStyle {
                            background_color: Some(word_bg),
                            ..HighlightStyle::default()
                        },
                    )
                })
                .collect::<Vec<_>>();
            StyledText::new(shown)
                .with_highlights(highlights)
                .into_any_element()
        }
        _ => div().child(shown).into_any_element(),
    }
}

fn sign_of(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Added => "+",
        LineKind::Deleted => "-",
        LineKind::Context => " ",
    }
}

/// One side of a row (or the whole row in the unified layout).
fn cell(
    prepared: &Prepared,
    file: usize,
    at: Option<(usize, usize)>,
    unified: bool,
    colors: &Colors,
    cx: &App,
) -> AnyElement {
    let Some((h, i)) = at else {
        return div().flex_1().h_full().bg(colors.empty_bg).into_any_element();
    };
    let line = &prepared.files[file].hunks[h].lines[i];
    let (bg, word_bg, sign_color) = match line.kind {
        LineKind::Added => (Some(colors.added_bg), colors.added_word, colors.added),
        LineKind::Deleted => (Some(colors.deleted_bg), colors.deleted_word, colors.deleted),
        LineKind::Context => (None, colors.added_word, colors.faint),
    };
    let mut row = div()
        .flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .items_center()
        .overflow_hidden()
        .when_some(bg, Styled::bg);
    if unified {
        row = row
            .child(number(line.old, colors))
            .child(number(line.new, colors));
    } else {
        let n = if line.kind == LineKind::Deleted || (line.kind == LineKind::Context && line.new == 0) {
            line.old
        } else if line.kind == LineKind::Added {
            line.new
        } else {
            line.old
        };
        row = row.child(number(n, colors));
    }
    row.child(
        div()
            .w(px(14.0))
            .flex_none()
            .text_color(sign_color)
            .child(sign_of(line.kind)),
    )
    .child(
        div()
            .flex_1()
            .min_w_0()
            .whitespace_nowrap()
            .overflow_hidden()
            .text_color(colors.text)
            .child(line_text(&line.text, prepared.words.get(&(file, h, i)), word_bg)),
    )
    .when(line.no_newline, |d| {
        d.child(
            div()
                .px(px(6.0))
                .text_color(colors.faint)
                .child(t(&msg!("git-diff-noNewline"), cx)),
        )
    })
    .into_any_element()
}

fn row_element(prepared: &Prepared, row: &Row, colors: &Colors, cx: &App) -> AnyElement {
    let base = div()
        .h(px(ROW))
        .w_full()
        .flex()
        .items_center()
        .text_size(text_px(text::XS.size));
    match *row {
        Row::File(f) => base
            .px(px(8.0))
            .border_t_1()
            .border_color(colors.border)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.text)
            .child(prepared.files[f].path.clone())
            .into_any_element(),
        Row::Note(f, note) => base
            .px(px(8.0))
            .text_color(colors.muted)
            .child(t(&note_text(&prepared.files[f], note), cx))
            .into_any_element(),
        Row::Hunk(f, h) => base
            .px(px(8.0))
            .bg(colors.hunk_bg)
            .text_color(colors.muted)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(prepared.files[f].hunks[h].header.clone())
            .into_any_element(),
        Row::Line(f, h, i) => base
            .child(cell(prepared, f, Some((h, i)), true, colors, cx))
            .into_any_element(),
        Row::Pair { file, left, right } => base
            .child(cell(prepared, file, left, false, colors, cx))
            .child(div().w(px(1.0)).h_full().bg(colors.border))
            .child(cell(prepared, file, right, false, colors, cx))
            .into_any_element(),
    }
}

/// The diff as a scrolling list.
pub fn render(
    id: impl Into<SharedString>,
    prepared: &Rc<Prepared>,
    layout: Layout,
    theme: &Theme,
) -> AnyElement {
    let count = match layout {
        Layout::Unified => prepared.unified.len(),
        Layout::Split => prepared.split.len(),
    };
    let prepared = prepared.clone();
    let colors = Rc::new(Colors::of(theme));
    let font = nexora_ui::fonts::mono();
    uniform_list(id.into(), count, move |range, _: &mut Window, cx: &mut App| {
        let rows = match layout {
            Layout::Unified => &prepared.unified,
            Layout::Split => &prepared.split,
        };
        range
            .map(|i| row_element(&prepared, &rows[i], &colors, cx))
            .collect::<Vec<_>>()
    })
    .font(font)
    .size_full()
    .scrollbar()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use nexora_git::{DiffLine, Hunk};

    use super::*;

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine {
            kind,
            text: text.into(),
            old: 1,
            new: 1,
            no_newline: false,
        }
    }

    #[test]
    fn rows_cover_both_layouts_and_changed_words() {
        let file = FileDiff {
            path: "a.rs".into(),
            status: FileStatus::Modified,
            hunks: vec![Hunk {
                header: "@@ -1 +1 @@".into(),
                lines: vec![
                    line(LineKind::Deleted, "let a = 1;"),
                    line(LineKind::Added, "let a = 2;"),
                ],
                ..Hunk::default()
            }],
            ..FileDiff::default()
        };
        let binary = FileDiff {
            path: "b.png".into(),
            binary: true,
            ..FileDiff::default()
        };
        let p = prepare(vec![file, binary], true);
        assert_eq!(
            p.unified,
            [
                Row::File(0),
                Row::Hunk(0, 0),
                Row::Line(0, 0, 0),
                Row::Line(0, 0, 1),
                Row::File(1),
                Row::Note(1, Note::Binary)
            ]
        );
        assert_eq!(p.split.len(), 5);
        assert_eq!(p.words.get(&(0, 0, 0)), Some(&vec![Range { start: 8, end: 9 }]));
        let empty = prepare(vec![FileDiff::default()], false);
        assert_eq!(empty.unified, [Row::Note(0, Note::Empty)]);
    }
}
