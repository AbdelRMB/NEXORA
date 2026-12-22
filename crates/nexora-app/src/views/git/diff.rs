//! Drawing of a diff: unified or side by side, coloured, with the words
//! changed inside a line highlighted. Used for a changed file, a commit
//! and a stash entry.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, FontWeight, HighlightStyle, Hsla, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, StyledText, Toggled, Window, div,
    prelude::FluentBuilder, uniform_list,
};
use nexora_git::{DiffLine, FileDiff, FileStatus, LineAction, LineAt, LineKind};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant};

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

/// Called with a line, whether Shift is held.
type OnLine = Rc<dyn Fn(LineAt, bool, &mut Window, &mut App)>;

/// Called with a hunk and what to do with it.
type OnHunk = Rc<dyn Fn(usize, LineAction, &mut Window, &mut App)>;

/// Lets the changed lines of the only file of a diff be chosen.
#[derive(Clone)]
pub struct Picking {
    /// The lines chosen.
    pub lines: Rc<HashSet<LineAt>>,
    /// What can be done with them.
    pub actions: &'static [LineAction],
    /// A line is clicked.
    pub on_line: OnLine,
    /// An action of a hunk is clicked.
    pub on_hunk: OnHunk,
}

impl std::fmt::Debug for Picking {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picking")
            .field("lines", &self.lines)
            .field("actions", &self.actions)
            .finish_non_exhaustive()
    }
}

impl Picking {
    /// The buttons of the header of a hunk.
    fn hunk_buttons(&self, hunk: usize) -> impl Iterator<Item = Button> + '_ {
        self.actions.iter().map(move |&action| {
            let (id, label) = match action {
                LineAction::Stage => ("stage", msg!("git-lines-stageHunk")),
                LineAction::Unstage => ("unstage", msg!("git-lines-unstageHunk")),
                LineAction::Discard => ("discard", msg!("git-lines-discardHunk")),
            };
            let run = self.on_hunk.clone();
            Button::new(SharedString::from(format!("git-hunk-{id}-{hunk}")), label)
                .size(ButtonSize::Xs)
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, window, cx| run(hunk, action, window, cx))
        })
    }

    /// Makes `row` a line that can be chosen.
    fn line(&self, row: Div, at: LineAt, line: &DiffLine, colors: &Colors, cx: &App) -> AnyElement {
        let chosen = self.lines.contains(&at);
        let number = i64::from(line.old.max(line.new));
        let name = if line.kind == LineKind::Added {
            msg!("git-lines-added", line = number)
        } else {
            msg!("git-lines-deleted", line = number)
        };
        let run = self.on_line.clone();
        row.id(SharedString::from(format!("git-line-{}-{}", at.0, at.1)))
            .accessible(Role::CheckBox, t(&name, cx))
            .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
            .cursor_pointer()
            .border_l_2()
            .border_color(if chosen {
                colors.accent
            } else {
                gpui::transparent_black()
            })
            .when(chosen, |d| d.bg(colors.chosen))
            .on_click(move |event, window, cx| run(at, event.modifiers().shift, window, cx))
            .into_any_element()
    }
}

/// A line of a diff for a comment: its file, its side and its number in
/// that version of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineRef {
    /// Index of the file in the diff.
    pub file: usize,
    /// The old version (a removed line).
    pub left: bool,
    /// Its number in that version.
    pub line: u32,
}

/// Called with a line, whether Shift is held.
type OnComment = Rc<dyn Fn(LineRef, bool, &mut Window, &mut App)>;

/// Called with a file and whether it is now viewed.
type OnViewed = Rc<dyn Fn(usize, bool, &mut Window, &mut App)>;

/// Lets the lines of a diff be chosen to comment them, shows how many
/// comments each has, and lets each file be marked viewed.
#[derive(Clone)]
pub struct Commenting {
    /// The lines chosen: file, side (old), first and last.
    pub chosen: Option<(usize, bool, u32, u32)>,
    /// Comments by path, side (old) and line.
    pub marks: Rc<HashMap<(String, bool, u32), usize>>,
    /// The paths marked viewed.
    pub viewed: Rc<HashSet<String>>,
    /// A line is clicked.
    pub on_line: OnComment,
    /// The viewed box of a file is clicked.
    pub on_viewed: OnViewed,
}

impl std::fmt::Debug for Commenting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Commenting")
            .field("chosen", &self.chosen)
            .finish_non_exhaustive()
    }
}

/// The side and number a comment on `line` refers to.
#[must_use]
pub fn line_ref(file: usize, line: &DiffLine) -> LineRef {
    let left = line.kind == LineKind::Deleted;
    LineRef {
        file,
        left,
        line: if left { line.old } else { line.new },
    }
}

impl Commenting {
    /// Makes `row` a line that can be commented.
    fn line(&self, row: Div, path: &str, at: LineRef, colors: &Colors, cx: &App) -> AnyElement {
        let chosen = self.chosen.is_some_and(|(f, left, from, to)| {
            f == at.file && left == at.left && (from..=to).contains(&at.line)
        });
        let count = self
            .marks
            .get(&(path.to_string(), at.left, at.line))
            .copied()
            .unwrap_or(0);
        let run = self.on_line.clone();
        let side = if at.left { "l" } else { "r" };
        row.id(SharedString::from(format!(
            "github-line-{}-{side}{}",
            at.file, at.line
        )))
        .accessible(
            Role::Button,
            t(
                &msg!(
                    "github-review-line",
                    path = path.to_string(),
                    line = i64::from(at.line)
                ),
                cx,
            ),
        )
        .cursor_pointer()
        .border_l_2()
        .border_color(if chosen {
            colors.accent
        } else {
            gpui::transparent_black()
        })
        .when(chosen, |d| d.bg(colors.chosen))
        .when(count > 0, |d| {
            d.child(
                div()
                    .flex_none()
                    .px(px(6.0))
                    .mr(px(6.0))
                    .rounded_full()
                    .bg(colors.accent)
                    .text_color(colors.on_accent)
                    .child(count.to_string()),
            )
        })
        .on_click(move |event, window, cx| run(at, event.modifiers().shift, window, cx))
        .into_any_element()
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
    accent: Hsla,
    on_accent: Hsla,
    chosen: Hsla,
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
            accent: p.info.into(),
            on_accent: p.bg.into(),
            chosen: p.info.alpha(0.25).into(),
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
#[allow(
    clippy::too_many_arguments,
    reason = "the line, then how it is drawn and chosen"
)]
fn cell(
    prepared: &Prepared,
    file: usize,
    at: Option<(usize, usize)>,
    unified: bool,
    picking: Option<&Picking>,
    commenting: Option<&Commenting>,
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
    let row = row
        .child(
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
        });
    match (picking, commenting) {
        (Some(p), _) if line.kind != LineKind::Context => p.line(row, (h, i), line, colors, cx),
        (_, Some(c)) if line_ref(file, line).line > 0 => {
            c.line(row, &prepared.files[file].path, line_ref(file, line), colors, cx)
        }
        _ => row.into_any_element(),
    }
}

fn row_element(
    prepared: &Prepared,
    row: &Row,
    picking: Option<&Picking>,
    commenting: Option<&Commenting>,
    colors: &Colors,
    cx: &App,
) -> AnyElement {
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(prepared.files[f].path.clone()),
            )
            .children(commenting.map(|c| {
                let path = &prepared.files[f].path;
                let run = c.on_viewed.clone();
                nexora_widgets::choice::Checkbox::new(
                    SharedString::from(format!("github-viewed-{f}")),
                    msg!("github-review-viewed"),
                    c.viewed.contains(path),
                )
                .on_change(move |on, window, cx| run(f, on, window, cx))
            }))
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(prepared.files[f].hunks[h].header.clone()),
            )
            .children(picking.into_iter().flat_map(|p| p.hunk_buttons(h)))
            .into_any_element(),
        Row::Line(f, h, i) => base
            .child(cell(
                prepared,
                f,
                Some((h, i)),
                true,
                picking,
                commenting,
                colors,
                cx,
            ))
            .into_any_element(),
        Row::Pair { file, left, right } => base
            .child(cell(prepared, file, left, false, picking, commenting, colors, cx))
            .child(div().w(px(1.0)).h_full().bg(colors.border))
            .child(cell(
                prepared, file, right, false, picking, commenting, colors, cx,
            ))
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
    render_with(id, prepared, layout, None, theme)
}

/// The diff as a scrolling list whose lines can be chosen.
pub fn render_with(
    id: impl Into<SharedString>,
    prepared: &Rc<Prepared>,
    layout: Layout,
    picking: Option<Picking>,
    theme: &Theme,
) -> AnyElement {
    draw(id, prepared, layout, picking, None, theme)
}

/// The diff as a scrolling list whose lines can be commented.
pub fn render_commenting(
    id: impl Into<SharedString>,
    prepared: &Rc<Prepared>,
    layout: Layout,
    commenting: Commenting,
    theme: &Theme,
) -> AnyElement {
    draw(id, prepared, layout, None, Some(commenting), theme)
}

fn draw(
    id: impl Into<SharedString>,
    prepared: &Rc<Prepared>,
    layout: Layout,
    picking: Option<Picking>,
    commenting: Option<Commenting>,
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
            .map(|i| {
                row_element(
                    &prepared,
                    &rows[i],
                    picking.as_ref(),
                    commenting.as_ref(),
                    &colors,
                    cx,
                )
            })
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
