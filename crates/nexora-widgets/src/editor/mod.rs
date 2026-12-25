//! The editor of a file: its lines drawn as they are scrolled to, numbered
//! and coloured, several cursors, find and replace, go to a line, and the
//! lines changed since the last commit beside their numbers. The text and
//! its commands are [`nexora_editor::Document`].

mod element;
mod layout;
mod minimap;
mod popup;
mod shown;
mod squiggle;

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseDownEvent, MouseMoveEvent, ParentElement,
    Pixels, Point, Render, Role, ScrollEvent, ShapedLine, SharedString, StatefulInteractiveElement, Styled,
    Subscription, UTF16Selection, Window, div, point, prelude::FluentBuilder,
};
use nexora_editor::search::nearest;
use nexora_editor::{
    Cursor, Document, Edit, Finder, Format, Indent, Kind, LineEnding, Pos, Query, QueryError,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::{px, text_px};
use nexora_ui::spoken::{Place, SpokenLines, SpokenText};
use nexora_ui::text_input::{Changed, Submitted, count_as_field, keep_keys};
use nexora_ui::theme::text;

use crate::IconName;
use crate::button::{ButtonSize, IconButton};
use crate::code::LineColours;
use crate::input::TextField;
use crate::style::{theme, tr};

use element::EditorElement;
use layout::Rows;
pub use popup::Choice;
use shown::Shown;
pub use squiggle::{Level, Note, Squiggle};

/// Height of a line.
const ROW: f32 = 20.0;
/// Room around the numbers of the lines.
const GAP: f32 = 12.0;
/// Width of the Git marks beside the numbers.
const MARK: f32 = 3.0;
/// Room before the text.
const PAD: f32 = 6.0;
/// Width of the scroll bar.
const BAR: f32 = 10.0;
/// Width of the fold arrows beside the numbers.
const FOLD: f32 = 14.0;

/// What the editor tells its owner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditorEvent {
    /// The text changed.
    Changed,
    /// The cursors moved.
    Moved,
    /// Ctrl+S: save the file.
    Save,
    /// A Git mark clicked: the first line of its block.
    MarkClicked(usize),
    /// Ctrl+click on the note after the line of the cursor.
    NoteOpened,
    /// A character was typed.
    Typed(char),
    /// This row of the list offered is the one to describe.
    ChoiceShown(usize),
    /// This row of the list offered was chosen.
    Chosen(usize),
    /// The pointer rests on the name at this place.
    Rested(Pos),
    /// Ctrl+click: go to what the name under the cursor is.
    Followed,
    /// The right button: the menu of the text, there.
    MenuAsked(Point<Pixels>),
    /// Alt+Z: long lines to wrap, or not (the owner keeps the choice).
    ToggleWrap,
}

/// How the text is drawn.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "one per setting")]
pub struct Look {
    /// The font; `None`: the monospace one of the interface.
    pub family: Option<SharedString>,
    /// The size of the text, in pixels at 100 %.
    pub size: f32,
    /// The height of a line, in percent of the size.
    pub line_height: f32,
    /// Spaces and tabs drawn as dots and arrows.
    pub whitespace: bool,
    /// A line at each level of indentation.
    pub guides: bool,
    /// Long lines wrap at the width of the view.
    pub wrap: bool,
    /// Signs that follow each other drawn as one, with a font that can.
    pub ligatures: bool,
    /// The whole text in small at the right.
    pub minimap: bool,
    /// The indentation of a text that does not tell its own.
    pub indent: Indent,
}

/// How the settings ask every editor to draw its text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditorLook(pub Look);

impl gpui::Global for EditorLook {}

/// The look the settings ask, the default one before they are read.
pub(crate) fn shared_look(cx: &App) -> Look {
    cx.try_global::<EditorLook>()
        .map_or_else(Look::default, |l| l.0.clone())
}

impl Default for Look {
    fn default() -> Self {
        Self {
            family: None,
            size: text::SM.size,
            line_height: 150.0,
            whitespace: false,
            guides: true,
            wrap: false,
            ligatures: true,
            minimap: false,
            indent: Indent::default(),
        }
    }
}

impl Look {
    /// The font of the text.
    #[must_use]
    pub fn font(&self) -> gpui::Font {
        let mono = nexora_ui::fonts::mono();
        let mut font = match &self.family {
            Some(family) => gpui::Font {
                fallbacks: mono.fallbacks,
                ..gpui::font(family.clone())
            },
            None => mono,
        };
        if !self.ligatures {
            font.features = gpui::FontFeatures::disable_ligatures();
        }
        font
    }

    /// The height of a line, in pixels at 100 %.
    #[must_use]
    pub fn row(&self) -> f32 {
        (self.size * self.line_height / 100.0).round().max(self.size)
    }
}

/// The columns drawn by the indentation of `line`; `None` for a blank
/// line.
pub(super) fn indent_width(line: &str, tab: usize) -> Option<usize> {
    let mut width = 0;
    for c in line.chars() {
        match c {
            ' ' => width += 1,
            '\t' => width += tab,
            '\r' => {}
            _ => return Some(width),
        }
    }
    None
}

/// Whether line `i` opens a fold: the next line written is indented more.
pub(super) fn opens_fold(doc: &Document, i: usize, tab: usize) -> bool {
    let buffer = doc.buffer();
    let Some(base) = indent_width(buffer.line(i), tab) else {
        return false;
    };
    (i + 1..buffer.len().min(i + 200))
        .find_map(|j| indent_width(buffer.line(j), tab))
        .is_some_and(|w| w > base)
}

/// The last line folded by line `i`: the lines after it indented more
/// (blank lines inside included).
pub(super) fn fold_end(doc: &Document, i: usize, tab: usize) -> Option<usize> {
    let buffer = doc.buffer();
    let base = indent_width(buffer.line(i), tab)?;
    let mut end = None;
    for j in i + 1..buffer.len() {
        match indent_width(buffer.line(j), tab) {
            None => {}
            Some(w) if w > base => end = Some(j),
            Some(_) => break,
        }
    }
    end
}

/// The indentation of line `i`: a blank line takes that of the next line
/// written, so guides run through it.
pub(super) fn indent_of(doc: &Document, i: usize, tab: usize) -> usize {
    let buffer = doc.buffer();
    (i..buffer.len().min(i + 200))
        .find_map(|j| indent_width(buffer.line(j), tab))
        .unwrap_or(0)
}

/// The brackets of `line` outside its strings and comments: byte offset
/// and whether it opens.
pub(super) fn brackets(line: &str, tokens: Option<&[crate::code::Token]>) -> Vec<(usize, bool)> {
    let quiet = |at: usize| {
        tokens.is_some_and(|t| {
            t.iter().any(|(r, k)| {
                r.contains(&at)
                    && matches!(
                        k,
                        crate::code::TokenKind::String | crate::code::TokenKind::Comment
                    )
            })
        })
    };
    line.char_indices()
        .filter_map(|(i, c)| match c {
            '(' | '[' | '{' => Some((i, true)),
            ')' | ']' | '}' => Some((i, false)),
            _ => None,
        })
        .filter(|(i, _)| !quiet(*i))
        .collect()
}

impl Editor {
    /// Reads the depth of brackets up to line `until`, as far as the lines
    /// are coloured.
    pub(super) fn read_depths(&mut self, until: usize) {
        let buffer = self.doc.buffer();
        if self.depths.is_empty() {
            self.depths.push(0);
        }
        while self.depths.len() <= until.min(buffer.len().saturating_sub(1)) {
            let k = self.depths.len() - 1;
            let tokens = match &self.colours {
                Some(colours) => match colours.line(k) {
                    Some(t) => Some(t),
                    None => return,
                },
                None => None,
            };
            let mut depth = self.depths[k];
            for (_, opens) in brackets(buffer.line(k), tokens) {
                depth = if opens { depth + 1 } else { depth.saturating_sub(1) };
            }
            self.depths.push(depth);
        }
    }
}

/// How lines differ from the last commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMark {
    /// New lines.
    Added,
    /// Changed lines.
    Modified,
    /// Lines removed before this one (the range is empty).
    Removed,
}

/// What the mouse is dragging.
#[derive(Clone, Debug)]
enum Drag {
    /// A selection from `from`: by character, word or line, or columns.
    Text {
        from: Pos,
        columns: bool,
    },
    Words(Range<Pos>),
    Lines(usize),
    /// The selected text, dropped at `to` (copied with Ctrl).
    Move {
        text: Range<Pos>,
        to: Option<Pos>,
    },
    /// The scroll bar, grabbed at `grab` below the top of its thumb.
    Bar(Pixels),
    /// The part in sight on the minimap.
    Map(Pixels),
}

/// The bar above the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Find,
    Replace,
    GoTo,
}

/// The scroll bar as drawn: its track, thumb height and the scroll it covers.
#[derive(Clone, Copy, Debug, Default)]
struct ScrollBar {
    top: Pixels,
    track: Pixels,
    thumb: Pixels,
    max: Pixels,
}

impl ScrollBar {
    /// Where a press at `y` holds the thumb, its middle when beside it.
    fn grab(self, y: Pixels, scroll: Pixels) -> Pixels {
        let top = self.top + (self.track - self.thumb) * (scroll / self.max);
        if y >= top && y <= top + self.thumb {
            y - top
        } else {
            self.thumb / 2.0
        }
    }
}

/// The editor.
#[allow(clippy::struct_excessive_bools, reason = "independent states of the view")]
pub struct Editor {
    label: Text,
    /// In a form: no margin, and this shown while it is empty.
    placeholder: Option<Text>,
    /// The next Tab leaves the field.
    leaving: Rc<std::cell::Cell<bool>>,
    /// The lines told to a screen reader.
    told: SpokenLines,
    doc: Document,
    /// The language of the text, as given to `open`.
    language: String,
    colours: Option<LineColours>,
    /// The depth of brackets at the start of each line read so far.
    depths: Vec<usize>,
    read_only: bool,
    focus: FocusHandle,
    scroll: Point<Pixels>,
    /// The main cursor is shown at the next frame.
    reveal: bool,
    /// The whole view and the text, as drawn last.
    view: gpui::Bounds<Pixels>,
    area: gpui::Bounds<Pixels>,
    row: Pixels,
    look: Look,
    char_width: Pixels,
    widest: Pixels,
    bar: ScrollBar,
    /// The part in sight on the minimap, and where the map is.
    map: ScrollBar,
    map_left: Pixels,
    /// Told after the line of the cursor, and where it was drawn.
    note: Option<Note>,
    /// The problems of the text.
    squiggles: Vec<Squiggle>,
    popups: popup::Popups,
    /// Types and names told in the lines, by line.
    hints: std::collections::HashMap<usize, Vec<(usize, SharedString)>>,
    note_at: Option<gpui::Bounds<Pixels>>,
    /// The rows drawn last: row, piece of line, as drawn.
    drawn: Vec<(usize, layout::Piece, Shown, ShapedLine)>,
    /// The first lines of the folds closed.
    folded: std::collections::BTreeSet<usize>,
    /// The rows of the text, and the columns they wrap at.
    rows: Rows,
    rows_cols: Option<usize>,
    /// The rows are to build again (the text or the folds changed).
    rows_stale: bool,
    /// Lines of the text at the last change, to move the folds below.
    line_count: usize,
    drag: Option<Drag>,
    /// The text being composed (IME).
    marked: Option<Range<Pos>>,
    marks: Rc<Vec<(Range<usize>, LineMark)>>,
    /// The text copied last as whole lines.
    copied_lines: Option<String>,
    panel: Option<Panel>,
    query: Entity<TextField>,
    replacement: Entity<TextField>,
    line: Entity<TextField>,
    case: bool,
    word: bool,
    regex: bool,
    found: Rc<Vec<Range<Pos>>>,
    current: Option<usize>,
    invalid: bool,
    /// The places found are to look for again.
    stale: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Editor")
            .field("lines", &self.doc.buffer().len())
            .field("read_only", &self.read_only)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Largest text given whole to a screen reader, in bytes; by lines above.
const MAX_VALUE: usize = 256 * 1024;

/// The editors alive, to tell their unsaved changes before quitting.
#[derive(Default)]
struct OpenEditors(Vec<gpui::WeakEntity<Editor>>);

impl gpui::Global for OpenEditors {}

/// How many editors hold changes not saved.
#[must_use]
pub fn unsaved(cx: &App) -> usize {
    cx.try_global::<OpenEditors>().map_or(0, |open| {
        open.0
            .iter()
            .filter_map(gpui::WeakEntity::upgrade)
            .filter(|e| e.read(cx).is_modified())
            .count()
    })
}

/// The keys the editor keeps from the shortcuts of the window.
fn kept(key: &gpui::Keystroke) -> bool {
    let m = key.modifiers;
    (key.key == "tab" && !m.control && !m.alt) || (m.control && key.key == "/")
}

impl Editor {
    /// An empty editor, named `label` for screen readers.
    #[allow(clippy::too_many_lines, reason = "one field after the other")]
    pub fn new(label: impl Into<Text>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        count_as_field(&focus, cx);
        let leaving = Rc::new(std::cell::Cell::new(false));
        let left = leaving.clone();
        keep_keys(
            &focus,
            move |key, _| kept(key) && !(key.key == "tab" && left.get()),
            cx,
        );
        let me = cx.weak_entity();
        let open = cx.default_global::<OpenEditors>();
        open.0.retain(|e| e.upgrade().is_some());
        open.0.push(me);
        let field = |name: Text, hint: Text, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(name, hint, window, cx))
        };
        let query = field(
            msg!("ui-textEditor-find").into(),
            msg!("ui-textEditor-find").into(),
            window,
            cx,
        );
        let replacement = field(
            msg!("ui-textEditor-replace").into(),
            msg!("ui-textEditor-replace").into(),
            window,
            cx,
        );
        let line = field(
            msg!("ui-textEditor-goTo").into(),
            msg!("ui-textEditor-goToHint").into(),
            window,
            cx,
        );
        let subscriptions = vec![
            cx.subscribe(&query, |this, _, _: &Changed, cx| {
                this.stale = true;
                this.find_again(true, cx);
            }),
            cx.subscribe_in(&query, window, |this, _, _: &Submitted, window, cx| {
                let back = window.modifiers().shift;
                this.step(if back { -1 } else { 1 }, cx);
            }),
            cx.subscribe(&replacement, |this, _, _: &Submitted, cx| this.replace_one(cx)),
            cx.subscribe_in(&line, window, |this, _, _: &Submitted, window, cx| {
                this.go_to_typed(window, cx);
            }),
            cx.observe_global::<EditorLook>(|this, cx| {
                let look = shared_look(cx);
                this.set_look(look, cx);
            }),
        ];
        let look = shared_look(cx);
        Self {
            label: label.into(),
            placeholder: None,
            leaving,
            told: SpokenLines::default(),
            doc: Document::new(""),
            language: String::new(),
            colours: None,
            depths: Vec::new(),
            read_only: false,
            focus,
            scroll: Point::default(),
            reveal: false,
            view: gpui::Bounds::default(),
            area: gpui::Bounds::default(),
            row: px(ROW),
            look,
            char_width: px(8.0),
            widest: Pixels::ZERO,
            bar: ScrollBar::default(),
            map: ScrollBar::default(),
            map_left: Pixels::ZERO,
            note: None,
            squiggles: Vec::new(),
            popups: popup::Popups::default(),
            hints: std::collections::HashMap::new(),
            note_at: None,
            drawn: Vec::new(),
            folded: std::collections::BTreeSet::new(),
            rows: Rows::default(),
            rows_cols: None,
            rows_stale: true,
            line_count: 0,
            drag: None,
            marked: None,
            marks: Rc::default(),
            copied_lines: None,
            panel: None,
            query,
            replacement,
            line,
            case: false,
            word: false,
            regex: false,
            found: Rc::default(),
            current: None,
            invalid: false,
            stale: false,
            _subscriptions: subscriptions,
        }
    }

    /// A field of a form: no margin, long lines wrapped, `placeholder`
    /// while it is empty. Its changes are those of the form, not of a file.
    #[must_use]
    pub fn as_field(mut self, placeholder: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        let me = cx.weak_entity();
        cx.default_global::<OpenEditors>().0.retain(|e| *e != me);
        self.placeholder = Some(placeholder.into());
        self.look.wrap = true;
        self
    }

    /// Colours the text for another language.
    pub fn set_language(&mut self, language: &str, cx: &mut Context<Self>) {
        self.doc.comments = nexora_editor::Comments::of(language);
        self.colours = LineColours::new(language);
        self.language = language.to_string();
        self.depths.clear();
        self.parse_soon(cx);
        cx.notify();
    }

    /// Shows `text`, written in `language` (an extension or a name), laid
    /// out as `format` asks; history and scroll start again.
    pub fn open(
        &mut self,
        text: &str,
        language: &str,
        read_only: bool,
        format: &Format,
        cx: &mut Context<Self>,
    ) {
        let mut doc = Document::new(text);
        let found = Indent::detect(doc.buffer(), self.look.indent);
        doc.indent = Indent {
            tabs: format.tabs.unwrap_or(found.tabs),
            size: format.size.unwrap_or(found.size).clamp(1, 16),
        };
        doc.comments = nexora_editor::Comments::of(language);
        self.doc = doc;
        self.colours = LineColours::new(language);
        self.language = language.to_string();
        self.depths.clear();
        self.parse_soon(cx);
        self.read_only = read_only;
        self.scroll = Point::default();
        self.marked = None;
        self.marks = Rc::default();
        self.drag = None;
        self.found = Rc::default();
        self.current = None;
        self.stale = true;
        self.folded.clear();
        self.rows_stale = true;
        self.line_count = self.doc.buffer().len();
        self.find_again(false, cx);
        cx.notify();
    }

    /// Parses the text again by its tree on the background pool, when it is
    /// coloured by one; the colours change when the parse is done.
    fn parse_soon(&mut self, cx: &mut Context<Self>) {
        let Some(job) = self.colours.as_mut().and_then(LineColours::tree_job) else {
            return;
        };
        let text = self.doc.buffer().lines().join("\n");
        let run = cx.background_spawn(async move { crate::code::run_tree_job(&job, &text) });
        cx.spawn(async move |this, cx| {
            let result = run.await;
            let _ = this.update(cx, |e, cx| {
                let Some(colours) = &mut e.colours else { return };
                let (first, again) = colours.tree_done(result);
                if let Some(first) = first {
                    // The depth of brackets is read again from there.
                    e.depths.truncate(first + 1);
                }
                if again {
                    e.parse_soon(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Closes the fold that starts at `line`, or opens it.
    pub fn toggle_fold(&mut self, line: usize, cx: &mut Context<Self>) {
        if !self.folded.remove(&line) && opens_fold(&self.doc, line, self.doc.indent.size) {
            self.folded.insert(line);
        }
        self.rows_stale = true;
        cx.notify();
    }

    /// Closes the fold the main cursor is in (its line, or the nearest
    /// line above that opens one around it).
    fn fold_here(&mut self, cx: &mut Context<Self>) {
        let tab = self.doc.indent.size;
        let line = self.doc.main().head.line;
        let start = (0..=line).rev().find(|&s| {
            !self.folded.contains(&s)
                && opens_fold(&self.doc, s, tab)
                && fold_end(&self.doc, s, tab).is_some_and(|end| end >= line)
        });
        if let Some(start) = start {
            self.folded.insert(start);
            if line != start {
                self.doc.set_cursors(vec![Cursor::at(Pos::new(
                    start,
                    self.doc.buffer().line(start).len(),
                ))]);
            }
            self.rows_stale = true;
            self.moved(cx);
        }
    }

    /// Opens the folds on the lines of the cursors.
    fn unfold_here(&mut self, cx: &mut Context<Self>) {
        let lines: Vec<usize> = self.doc.cursors().iter().map(|c| c.head.line).collect();
        let before = self.folded.len();
        self.folded.retain(|s| !lines.contains(s));
        if self.folded.len() != before {
            self.rows_stale = true;
            cx.notify();
        }
    }

    /// Closes every fold, or opens them all.
    pub fn fold_all(&mut self, close: bool, cx: &mut Context<Self>) {
        self.folded.clear();
        if close {
            let tab = self.doc.indent.size;
            let mut i = 0;
            let count = self.doc.buffer().len();
            while i < count {
                // The outer folds only: what they hold is hidden anyway.
                if opens_fold(&self.doc, i, tab)
                    && let Some(end) = fold_end(&self.doc, i, tab)
                {
                    self.folded.insert(i);
                    i = end + 1;
                } else {
                    i += 1;
                }
            }
            let line = self.doc.main().head.line;
            if let Some(&start) = self.folded.range(..=line).next_back()
                && line != start
            {
                self.doc.set_cursors(vec![Cursor::at(Pos::new(start, 0))]);
            }
        }
        self.rows_stale = true;
        self.moved(cx);
    }

    /// Opens the folds that hide a cursor.
    fn reveal_cursors(&mut self) {
        if self.folded.is_empty() {
            return;
        }
        let tab = self.doc.indent.size;
        let heads: Vec<usize> = self.doc.cursors().iter().map(|c| c.head.line).collect();
        let hiding: Vec<usize> = self
            .folded
            .iter()
            .copied()
            .filter(|&s| {
                fold_end(&self.doc, s, tab).is_none_or(|end| heads.iter().any(|h| (s + 1..=end).contains(h)))
            })
            .collect();
        for s in hiding {
            self.folded.remove(&s);
            self.rows_stale = true;
        }
    }

    /// Builds the rows again when the text, the folds or the width changed.
    fn layout_rows(&mut self, cols: Option<usize>) {
        self.reveal_cursors();
        if !self.rows_stale && self.rows_cols == cols && self.rows.len() > 0 {
            return;
        }
        let tab = self.doc.indent.size;
        let doc = &self.doc;
        self.rows = Rows::build(doc.buffer().lines(), tab, cols, &self.folded, |s| {
            fold_end(doc, s, tab)
        });
        self.rows_cols = cols;
        self.rows_stale = false;
    }

    /// Moves the cursors by `by` rows drawn (folds skipped, wrapped lines
    /// walked piece by piece).
    fn move_rows(&mut self, by: isize, extend: bool) {
        let buffer = self.doc.buffer();
        let tab = self.doc.indent.size;
        let rows = &self.rows;
        let last = rows.len().saturating_sub(1);
        let cursors: Vec<Cursor> = self
            .doc
            .cursors()
            .iter()
            .map(|c| {
                let r = rows.row_of(c.head);
                let piece = rows.get(r);
                let text = buffer.line(piece.line);
                let to = piece.to.min(text.len());
                let goal = c.goal.unwrap_or_else(|| {
                    Shown::new(&text[piece.from..to], tab)
                        .to_drawn(c.head.col.clamp(piece.from, to) - piece.from)
                });
                let target = r.saturating_add_signed(by);
                let head = if by < 0 && r == 0 {
                    Pos::new(0, 0)
                } else if target > last {
                    buffer.end()
                } else {
                    let p = rows.get(target);
                    let line = buffer.line(p.line);
                    let end = p.to.min(line.len());
                    let mut col = p.from + Shown::new(&line[p.from..end], tab).col_at(goal);
                    if col == end && end < line.len() {
                        // The end of a wrapped piece is drawn at the start
                        // of the next: stay on this one.
                        col = line[..end]
                            .char_indices()
                            .next_back()
                            .map_or(p.from, |(at, _)| at);
                    }
                    Pos::new(p.line, col)
                };
                Cursor {
                    anchor: if extend { c.anchor } else { head },
                    head,
                    goal: Some(goal),
                }
            })
            .collect();
        self.doc.set_cursors(cursors);
    }

    /// The text read again from the disk: what was typed is replaced, and
    /// Ctrl+Z gives it back.
    pub fn reload(&mut self, text: &str, cx: &mut Context<Self>) {
        self.doc.reload(text);
        self.changed(false, cx);
    }

    /// Changes not saved given back: the text differs from the file until
    /// saved, and Ctrl+Z gives the file back.
    pub fn restore(&mut self, text: &str, cx: &mut Context<Self>) {
        self.doc.restore(text);
        self.changed(false, cx);
    }

    /// The text, as written in the file.
    #[must_use]
    pub fn text(&self) -> String {
        self.doc.text()
    }

    /// The lines, without their ends.
    #[must_use]
    pub fn lines(&self) -> &[String] {
        self.doc.buffer().lines()
    }

    /// Changed since opened or saved.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.doc.is_modified()
    }

    /// Shown only.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// The line endings written.
    #[must_use]
    pub fn ending(&self) -> LineEnding {
        self.doc.buffer().ending()
    }

    /// Writes other line endings.
    pub fn set_ending(&mut self, ending: LineEnding, cx: &mut Context<Self>) {
        self.doc.set_ending(ending);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// How a level is indented.
    #[must_use]
    pub fn indent(&self) -> Indent {
        self.doc.indent
    }

    /// The main cursor: line and column, from 1, the column in characters;
    /// and the number of cursors.
    #[must_use]
    pub fn position(&self) -> (usize, usize, usize) {
        let head = self.doc.main().head;
        let line = self.doc.buffer().line(head.line);
        let col = line.get(..head.col).map_or(head.col, |l| l.chars().count());
        (head.line + 1, col + 1, self.doc.cursors().len())
    }

    /// The text is as on the disk now.
    pub fn mark_saved(&mut self, cx: &mut Context<Self>) {
        self.doc.mark_saved();
        cx.notify();
    }

    /// Before writing: spaces at the ends of lines removed and the last
    /// line ended, if `format` asks for it (one step of history).
    pub fn prepare_save(&mut self, format: &Format, automatic: bool, cx: &mut Context<Self>) {
        let buffer = self.doc.buffer();
        let mut edits = Vec::new();
        // Saved by itself, the line being typed is left alone.
        let typed = |line: usize| automatic && self.doc.cursors().iter().any(|c| c.head.line == line);
        if format.trim == Some(true) {
            for (i, line) in buffer.lines().iter().enumerate() {
                let body = line.strip_suffix('\r').unwrap_or(line);
                let kept = body.trim_end_matches([' ', '\t']).len();
                if kept < body.len() && !typed(i) {
                    edits.push(Edit::new(Pos::new(i, kept)..Pos::new(i, body.len()), ""));
                }
            }
        }
        let last = buffer.len() - 1;
        match format.final_newline {
            Some(true) if !buffer.line(last).is_empty() && !typed(last) => {
                edits.push(Edit::insert(buffer.end(), "\n"));
            }
            Some(false) if last > 0 && buffer.line(last).is_empty() && !typed(last) => {
                let before = Pos::new(last - 1, buffer.line(last - 1).len());
                edits.push(Edit::new(before..buffer.end(), ""));
            }
            _ => {}
        }
        if !edits.is_empty() {
            self.doc.edit(&edits, Kind::Other);
            self.changed(false, cx);
        }
    }

    /// Draws the text with `look`.
    pub fn set_look(&mut self, mut look: Look, cx: &mut Context<Self>) {
        look.wrap |= self.placeholder.is_some();
        if self.look != look {
            self.look = look;
            self.reveal = true;
            cx.notify();
        }
    }

    /// The first line of the Git block at `line`: changed there, or
    /// removed just before or after it.
    fn mark_at(&self, line: usize) -> Option<usize> {
        self.marks.iter().find_map(|(range, mark)| {
            let hit = match mark {
                LineMark::Removed => range.start == line || range.start == line + 1,
                LineMark::Added | LineMark::Modified => range.contains(&line),
            };
            hit.then_some(range.start)
        })
    }

    /// Replaces the lines `lines` by `with` (Ctrl+Z gives them back).
    pub fn replace_lines(&mut self, lines: Range<usize>, with: &[String], cx: &mut Context<Self>) {
        let buffer = self.doc.buffer();
        let count = buffer.len();
        let edit = if lines.end < count {
            let text = with.iter().fold(String::new(), |mut out, l| {
                out.push_str(l);
                out.push('\n');
                out
            });
            Edit::new(Pos::new(lines.start, 0)..Pos::new(lines.end, 0), text)
        } else if lines.start >= count {
            Edit::insert(buffer.end(), format!("\n{}", with.join("\n")))
        } else if with.is_empty() && lines.start > 0 {
            // The last lines removed, with the break before them.
            let before = Pos::new(lines.start - 1, buffer.line(lines.start - 1).len());
            Edit::new(before..buffer.end(), "")
        } else {
            Edit::new(Pos::new(lines.start, 0)..buffer.end(), with.join("\n"))
        };
        self.doc.edit(&[edit], Kind::Other);
        self.changed(false, cx);
    }

    /// The lines changed since the last commit.
    pub fn set_marks(&mut self, marks: Vec<(Range<usize>, LineMark)>, cx: &mut Context<Self>) {
        self.marks = Rc::new(marks);
        cx.notify();
    }

    /// The problems to draw under the text.
    pub fn set_squiggles(&mut self, squiggles: Vec<Squiggle>, cx: &mut Context<Self>) {
        if self.squiggles != squiggles {
            self.squiggles = squiggles;
            cx.notify();
        }
    }

    /// Tells `note` after the line of the cursor.
    pub fn set_note(&mut self, note: Option<Note>, cx: &mut Context<Self>) {
        if self.note != note {
            self.note = note;
            cx.notify();
        }
    }

    /// Opens the search in the text.
    pub fn show_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_panel(Panel::Find, window, cx);
    }

    /// Puts the cursor at the start of `line` (from 1) and shows it.
    pub fn go_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.go_to(line, 1, cx);
    }

    /// The place of the main cursor.
    #[must_use]
    pub fn cursor(&self) -> Pos {
        self.doc.main().head
    }

    /// What the main cursor selects.
    #[must_use]
    pub fn selection(&self) -> Range<Pos> {
        self.doc.main().range()
    }

    /// Puts the only cursor at `pos` and shows it.
    pub fn put_cursor(&mut self, pos: Pos, cx: &mut Context<Self>) {
        self.doc.set_cursors(vec![Cursor::at(pos)]);
        self.moved(cx);
    }

    /// The point under `pos`, in the window, when it is drawn.
    #[must_use]
    pub fn point_under(&self, pos: Pos) -> Option<Point<Pixels>> {
        Some(point(self.x_at(pos)?, self.top_at(pos) + self.row))
    }

    /// Writes `text` in place of `range`, then selects the bytes `select`
    /// of it.
    pub fn write(&mut self, range: Range<Pos>, text: &str, select: Range<usize>, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let start = range.start;
        self.doc.edit(&[Edit::new(range, text)], Kind::Other);
        let at = |byte: usize| after_text(start, text.get(..byte).unwrap_or(text));
        self.doc
            .set_cursors(vec![Cursor::select(at(select.start), at(select.end))]);
        self.changed(true, cx);
    }

    /// Changes places (lines and UTF-16 units, from 0) in one step; the
    /// cursors follow the text around them.
    pub fn apply_edits(&mut self, edits: &[(Range<(usize, usize)>, String)], cx: &mut Context<Self>) {
        if self.read_only || edits.is_empty() {
            return;
        }
        let edits: Vec<Edit> = edits
            .iter()
            .map(|(at, text)| {
                Edit::new(
                    self.pos_of(at.start)..self.pos_of(at.end),
                    text.replace("\r\n", "\n"),
                )
            })
            .collect();
        self.doc.edit(&edits, Kind::Other);
        self.changed(false, cx);
    }

    /// Puts the cursor on `line` before the character `column` (both from
    /// 1; beyond the end: at the end) and shows it.
    pub fn go_to(&mut self, line: usize, column: usize, cx: &mut Context<Self>) {
        let line = line.clamp(1, self.doc.buffer().len().max(1)) - 1;
        let text = self.doc.buffer().line(line);
        let col = text
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(text.len(), |(at, _)| at);
        self.doc.set_cursors(vec![Cursor::at(Pos::new(line, col))]);
        self.moved(cx);
    }

    fn changed(&mut self, reveal: bool, cx: &mut Context<Self>) {
        if let Some(line) = self.doc.take_changed() {
            // The folds below the change follow the lines added or removed.
            let count = self.doc.buffer().len();
            self.move_hints(line, count.cast_signed() - self.line_count.cast_signed());
            if count != self.line_count && !self.folded.is_empty() {
                let delta = count.cast_signed() - self.line_count.cast_signed();
                let tab = self.doc.indent.size;
                self.folded = std::mem::take(&mut self.folded)
                    .into_iter()
                    .filter_map(|s| {
                        // On the line changed: it stays if it still opens
                        // the fold, or else it was pushed down.
                        let stays = s < line || (s == line && opens_fold(&self.doc, s, tab));
                        if stays {
                            Some(s)
                        } else {
                            s.checked_add_signed(delta)
                        }
                    })
                    .filter(|&s| s < count && opens_fold(&self.doc, s, tab))
                    .collect();
            }
            self.line_count = count;
            self.rows_stale = true;
            self.depths.truncate(line + 1);
            if let Some(colours) = &mut self.colours {
                colours.changed_from(line);
            }
            self.parse_soon(cx);
        }
        self.stale = true;
        if self.panel.is_some() {
            self.find_again(false, cx);
        }
        self.reveal |= reveal;
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.reveal = true;
        cx.emit(EditorEvent::Moved);
        cx.notify();
    }

    fn bell(window: &Window) {
        window.play_system_bell();
    }

    /// Runs an edit unless the text is shown only.
    fn edit(&mut self, window: &Window, cx: &mut Context<Self>, run: impl FnOnce(&mut Document)) {
        if self.read_only {
            Self::bell(window);
            return;
        }
        self.marked = None;
        run(&mut self.doc);
        self.changed(true, cx);
    }

    /// Its selection is the one a command reads.
    fn offer_selection(cx: &mut Context<Self>) {
        let editor = cx.weak_entity();
        nexora_ui::selection::used(
            move |cx| {
                let editor = editor.upgrade()?;
                let editor = editor.read(cx);
                let (text, whole) = editor.doc.copied();
                (!whole).then(|| nexora_ui::selection::Selected {
                    text,
                    language: editor.language.clone(),
                })
            },
            cx,
        );
    }

    /// Copies the selection, or the line.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let (text, whole) = self.doc.copied();
        let text = match self.ending() {
            LineEnding::CrLf => text.replace('\n', "\r\n"),
            LineEnding::Lf => text,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.copied_lines = whole.then_some(text);
    }

    /// Cuts the selection, or the line.
    pub fn cut(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.copy(cx);
        self.edit(window, cx, Document::cut);
    }

    /// Pastes the clipboard.
    pub fn paste(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let whole = self.copied_lines.as_deref() == Some(text.as_str());
        let text = text.replace("\r\n", "\n");
        self.edit(window, cx, |doc| doc.paste(&text, whole));
    }

    #[allow(clippy::too_many_lines, reason = "one table of keys")]
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        let (c, s, a) = (m.control, m.shift, m.alt);
        if s || (c && key == "a") {
            Self::offer_selection(cx);
        }
        let panel_keys = match (key, c, s, a) {
            ("f", true, false, false) => {
                self.show_panel(Panel::Find, window, cx);
                true
            }
            ("h", true, false, false) => {
                self.show_panel(
                    if self.read_only {
                        Panel::Find
                    } else {
                        Panel::Replace
                    },
                    window,
                    cx,
                );
                true
            }
            ("g", true, false, false) => {
                self.show_panel(Panel::GoTo, window, cx);
                true
            }
            ("f3", false, _, false) => {
                self.find_again(false, cx);
                self.step(if s { -1 } else { 1 }, cx);
                true
            }
            ("s", true, false, false) => {
                cx.emit(EditorEvent::Save);
                true
            }
            ("z", false, false, true) => {
                cx.emit(EditorEvent::ToggleWrap);
                true
            }
            ("escape", false, false, false) if self.panel.is_some() => {
                self.close_panel(window, cx);
                true
            }
            _ => false,
        };
        if panel_keys {
            cx.stop_propagation();
            return;
        }
        if !self.focus.is_focused(window) {
            return;
        }
        if key != "tab" && key != "escape" && key != "shift" {
            self.leaving.set(false);
        }
        if self.popup_key(key, !(c || s || a), cx) {
            cx.stop_propagation();
            return;
        }
        let page = isize::try_from(line_at(self.area.size.height, self.row).max(2) - 1).unwrap_or(1);
        let handled = match (key, c, s, a) {
            ("escape", false, false, false) => {
                let several = self.doc.cursors().len() > 1 || self.doc.main().has_selection();
                if several {
                    self.doc.single_cursor();
                    self.moved(cx);
                }
                let leaves = !several && self.placeholder.is_some() && !self.leaving.replace(true);
                several || leaves
            }
            ("left" | "right", _, _, false) => {
                if c {
                    self.doc.move_word(key == "right", s);
                } else {
                    self.doc.move_char(key == "right", s);
                }
                self.moved(cx);
                true
            }
            ("up" | "down", false, _, false) => {
                let by = if key == "up" { -1 } else { 1 };
                if self.look.wrap || !self.folded.is_empty() {
                    self.move_rows(by, s);
                } else {
                    self.doc.move_lines_by(by, s);
                }
                self.moved(cx);
                true
            }
            ("up" | "down", false, false, true) => {
                self.edit(window, cx, |d| d.move_lines(key == "down"));
                true
            }
            ("up" | "down", false, true, true) => {
                self.edit(window, cx, Document::duplicate_lines);
                true
            }
            ("up" | "down", true, false, true) => {
                self.doc.add_cursor_vertically(key == "down");
                self.moved(cx);
                true
            }
            ("up" | "down", true, false, false) => {
                let by = if key == "up" { -self.row } else { self.row };
                self.scroll.y += by;
                cx.notify();
                true
            }
            ("pageup" | "pagedown", false, _, false) => {
                let by = if key == "pageup" { -page } else { page };
                if self.look.wrap || !self.folded.is_empty() {
                    self.move_rows(by, s);
                } else {
                    self.doc.move_lines_by(by, s);
                }
                #[allow(clippy::cast_precision_loss, reason = "a page of lines")]
                let shift = self.row * by as f32;
                self.scroll.y += shift;
                self.moved(cx);
                true
            }
            ("home" | "end", _, _, false) => {
                let last = key == "end";
                if c {
                    self.doc.edge(last, s);
                } else if last {
                    self.doc.end(s);
                } else {
                    self.doc.home(s);
                }
                self.moved(cx);
                true
            }
            ("backspace", _, _, false) => {
                self.edit(
                    window,
                    cx,
                    |d| if c { d.delete_word(false) } else { d.backspace() },
                );
                true
            }
            ("delete", _, false, false) => {
                self.edit(window, cx, |d| if c { d.delete_word(true) } else { d.delete() });
                true
            }
            ("enter", false, _, false) => {
                self.edit(window, cx, Document::newline);
                true
            }
            ("tab", false, _, false) if !self.leaving.get() => {
                self.edit(window, cx, |d| if s { d.indent_lines(false) } else { d.tab() });
                true
            }
            ("a", true, false, false) => {
                self.doc.select_all();
                cx.notify();
                true
            }
            ("l", true, false, false) => {
                self.doc.select_line();
                self.moved(cx);
                true
            }
            ("d", true, false, false) => {
                self.doc.add_next();
                self.moved(cx);
                true
            }
            ("c" | "insert", true, false, false) => {
                self.copy(cx);
                true
            }
            ("x", true, false, false) => {
                self.cut(window, cx);
                true
            }
            ("v", true, false, false) | ("insert", false, true, false) => {
                self.paste(window, cx);
                true
            }
            ("z", true, false, false) => {
                self.edit(window, cx, |d| {
                    d.undo();
                });
                true
            }
            ("y", true, false, false) | ("z", true, true, false) => {
                self.edit(window, cx, |d| {
                    d.redo();
                });
                true
            }
            ("/", true, _, false) => {
                self.edit(window, cx, Document::toggle_comment);
                true
            }
            ("k", true, true, false) => {
                self.edit(window, cx, Document::delete_lines);
                true
            }
            ("[", true, true, false) => {
                self.fold_here(cx);
                true
            }
            ("]", true, true, false) => {
                self.unfold_here(cx);
                true
            }
            ("[" | "]", true, false, true) => {
                self.fold_all(key == "[", cx);
                true
            }
            ("]" | "[", true, false, false) => {
                self.edit(window, cx, |d| d.indent_lines(key == "]"));
                true
            }
            ("\\", true, true, false) => {
                if let Some((_, other)) = self.doc.matching_bracket() {
                    self.doc.set_cursors(vec![Cursor::at(other)]);
                    self.moved(cx);
                }
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    /// The place drawn at `at` (window coordinates).
    fn pos_at(&self, at: Point<Pixels>, window: &Window) -> Pos {
        let buffer = self.doc.buffer();
        let y = at.y - self.area.top() + self.scroll.y;
        if y < Pixels::ZERO {
            return Pos::default();
        }
        let r = line_at(y, self.row);
        if r >= self.rows.len().max(1) || buffer.is_empty() {
            return buffer.end();
        }
        let x = at.x - self.area.left() - px(PAD) + self.scroll.x;
        if let Some((_, piece, shown, shaped)) = self.drawn.iter().find(|(row, ..)| *row == r) {
            return Pos::new(
                piece.line,
                piece.from + shown.col_at(shaped.closest_index_for_x(x)),
            );
        }
        let piece = self.rows.get(r);
        let text = buffer.line(piece.line);
        let to = piece.to.min(text.len());
        let shown = self.shown_of(piece.line, piece.from, to);
        let shaped = shape_plain(&shown, window);
        Pos::new(
            piece.line,
            piece.from + shown.col_at(shaped.closest_index_for_x(x)),
        )
    }

    /// Where `pos` is drawn, if its row is.
    fn x_at(&self, pos: Pos) -> Option<Pixels> {
        let (_, piece, shown, shaped) = self
            .drawn
            .iter()
            .find(|(_, p, s, _)| p.line == pos.line && p.from <= pos.col && pos.col <= p.from + s.len())?;
        Some(
            self.area.left() + px(PAD) - self.scroll.x
                + shaped.x_for_index(shown.to_drawn(pos.col - piece.from)),
        )
    }

    /// The top of the row of `pos`, in the window.
    fn top_at(&self, pos: Pos) -> Pixels {
        self.area.top() + top_of(self.rows.row_of(pos), self.row) - self.scroll.y
    }

    fn line_start(&self, line: usize) -> Pos {
        if line < self.doc.buffer().len() {
            Pos::new(line, 0)
        } else {
            self.doc.buffer().end()
        }
    }

    /// Selects what a screen reader asked for.
    fn select_told(&mut self, anchor: Place, head: Place, cx: &mut Context<Self>) {
        let lines = self.doc.buffer().len();
        let pos = |(line, col): Place| {
            let line = line.min(lines.saturating_sub(1));
            let text = self.doc.buffer().line(line);
            let col = col.min(text.len());
            Pos {
                line,
                col: if text.is_char_boundary(col) { col } else { 0 },
            }
        };
        let (anchor, head) = (pos(anchor), pos(head));
        self.doc.set_cursors(vec![Cursor {
            anchor,
            head,
            goal: None,
        }]);
        self.moved(cx);
    }

    fn with_main(&mut self, main: Cursor) {
        let mut cursors = self.doc.cursors().to_vec();
        cursors.pop();
        cursors.push(main);
        self.doc.set_cursors(cursors);
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        Self::offer_selection(cx);
        self.marked = None;
        self.close_popups(cx);
        let at = event.position;
        if self.bar.max > Pixels::ZERO && at.x >= self.view.right() - px(BAR) {
            let grab = self.bar.grab(at.y, self.scroll.y);
            self.drag = Some(Drag::Bar(grab));
            self.drag_bar(self.bar, at, grab, cx);
            return;
        }
        if self.map.max > Pixels::ZERO && at.x >= self.map_left {
            let grab = self.map.grab(at.y, self.scroll.y);
            self.drag = Some(Drag::Map(grab));
            self.drag_bar(self.map, at, grab, cx);
            return;
        }
        if event.modifiers.control && self.note_at.is_some_and(|n| n.contains(&at)) {
            cx.emit(EditorEvent::NoteOpened);
            return;
        }
        let pos = self.pos_at(at, window);
        let m = event.modifiers;
        let marks = self.area.left() - px(MARK) - px(7.0);
        let arrows = marks - px(FOLD);
        if at.x >= arrows && at.x < marks && opens_fold(&self.doc, pos.line, self.doc.indent.size) {
            self.toggle_fold(pos.line, cx);
            return;
        }
        if at.x >= marks
            && at.x < self.area.left()
            && let Some(line) = self.mark_at(pos.line)
        {
            cx.emit(EditorEvent::MarkClicked(line));
            return;
        }
        if at.x < self.area.left() {
            self.doc.set_cursors(vec![Cursor::select(
                Pos::new(pos.line, 0),
                self.line_start(pos.line + 1),
            )]);
            self.drag = Some(Drag::Lines(pos.line));
        } else if event.click_count == 2 {
            let word = self.doc.word_at(pos);
            self.with_main(Cursor::select(word.start, word.end));
            self.drag = Some(Drag::Words(word));
        } else if event.click_count >= 3 {
            self.doc.set_cursors(vec![Cursor::select(
                Pos::new(pos.line, 0),
                self.line_start(pos.line + 1),
            )]);
            self.drag = Some(Drag::Lines(pos.line));
        } else if !m.alt && !m.shift && self.doc.cursors().len() == 1 && {
            let selected = self.doc.main().range();
            !selected.is_empty() && selected.start <= pos && pos < selected.end
        } {
            // A press in the selection: dragged, or a click once released.
            self.drag = Some(Drag::Move {
                text: self.doc.main().range(),
                to: None,
            });
            return;
        } else if m.alt && m.shift {
            let from = self.doc.main().head;
            self.doc.select_columns(from, pos);
            self.drag = Some(Drag::Text { from, columns: true });
        } else if m.alt {
            let mut cursors = self.doc.cursors().to_vec();
            cursors.push(Cursor::at(pos));
            self.doc.set_cursors(cursors);
            self.drag = Some(Drag::Text {
                from: pos,
                columns: false,
            });
        } else if m.shift {
            let anchor = self.doc.main().anchor;
            self.doc.set_cursors(vec![Cursor::select(anchor, pos)]);
            self.drag = Some(Drag::Text {
                from: anchor,
                columns: false,
            });
        } else {
            self.doc.set_cursors(vec![Cursor::at(pos)]);
            self.drag = Some(Drag::Text {
                from: pos,
                columns: false,
            });
        }
        self.moved(cx);
        if m.control && !m.alt && !m.shift && event.click_count == 1 && at.x >= self.area.left() {
            self.drag = None;
            cx.emit(EditorEvent::Followed);
        }
    }

    /// The right button: the cursor goes there, unless it is in the
    /// selection.
    fn menu_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.close_popups(cx);
        let pos = self.pos_at(event.position, window);
        let selected = self.doc.main().range();
        if !(selected.start <= pos && pos < selected.end) {
            self.put_cursor(pos, cx);
        }
        cx.emit(EditorEvent::MenuAsked(event.position));
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.clone() else { return };
        if !event.dragging() {
            self.drag = None;
            return;
        }
        let pos = self.pos_at(event.position, window);
        match drag {
            Drag::Bar(grab) => {
                self.drag_bar(self.bar, event.position, grab, cx);
                return;
            }
            Drag::Map(grab) => {
                self.drag_bar(self.map, event.position, grab, cx);
                return;
            }
            Drag::Move { text, .. } => {
                self.drag = Some(Drag::Move { text, to: Some(pos) });
                cx.notify();
                return;
            }
            Drag::Text { from, columns: true } => self.doc.select_columns(from, pos),
            Drag::Text { from, columns: false } => self.with_main(Cursor::select(from, pos)),
            Drag::Words(word) => {
                let here = self.doc.word_at(pos);
                if pos < word.start {
                    self.with_main(Cursor::select(word.end, here.start));
                } else {
                    self.with_main(Cursor::select(word.start, here.end.max(word.end)));
                }
            }
            Drag::Lines(from) => {
                if pos.line >= from {
                    self.with_main(Cursor::select(Pos::new(from, 0), self.line_start(pos.line + 1)));
                } else {
                    self.with_main(Cursor::select(self.line_start(from + 1), Pos::new(pos.line, 0)));
                }
            }
        }
        self.moved(cx);
    }

    /// Where a dragged text would be dropped.
    pub(super) fn dropping(&self) -> Option<Pos> {
        match &self.drag {
            Some(Drag::Move { text, to: Some(to) }) if !(text.start <= *to && *to <= text.end) => Some(*to),
            _ => None,
        }
    }

    fn mouse_up(&mut self, event: &gpui::MouseUpEvent, window: &Window, cx: &mut Context<Self>) {
        let drag = self.drag.take();
        let Some(Drag::Move { text, to }) = drag else {
            return;
        };
        match to {
            // Released where it was pressed: a click.
            None => {
                let at = self.pos_at(event.position, window);
                self.doc.set_cursors(vec![Cursor::at(at)]);
                self.moved(cx);
            }
            Some(to) if !self.read_only && self.doc.move_text(text, to, event.modifiers.control) => {
                self.changed(true, cx);
            }
            Some(_) => cx.notify(),
        }
    }

    fn drag_bar(&mut self, bar: ScrollBar, at: Point<Pixels>, grab: Pixels, cx: &mut Context<Self>) {
        let room = bar.track - bar.thumb;
        if room > Pixels::ZERO {
            let ratio = ((at.y - bar.top - grab) / room).clamp(0.0, 1.0);
            self.scroll.y = bar.max * ratio;
            cx.notify();
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        self.close_popups(cx);
        let mut delta = event.delta.pixel_delta(self.row * 3.0);
        if event.modifiers.shift && delta.x == Pixels::ZERO {
            delta = point(delta.y, Pixels::ZERO);
        }
        self.scroll.x = (self.scroll.x - delta.x).max(Pixels::ZERO);
        self.scroll.y = (self.scroll.y - delta.y).max(Pixels::ZERO);
        cx.stop_propagation();
        cx.notify();
    }

    // Find, replace, go to.

    fn show_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = Some(panel);
        let field = if panel == Panel::GoTo {
            &self.line
        } else {
            &self.query
        };
        let main = self.doc.main();
        if panel != Panel::GoTo && main.has_selection() && main.anchor.line == main.head.line {
            let text = self.doc.buffer().slice(main.range());
            self.query.update(cx, |q, cx| q.set_text(&text, window, cx));
        }
        let input = field.read(cx).input().clone();
        input.update(cx, nexora_ui::text_input::TextInput::select_all);
        window.focus(&input.focus_handle(cx), cx);
        self.stale = true;
        self.find_again(true, cx);
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        self.found = Rc::default();
        self.current = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn finder(&self, cx: &App) -> Result<Finder, QueryError> {
        Finder::new(&Query {
            text: self.query.read(cx).text(cx).to_string(),
            case: self.case,
            word: self.word,
            regex: self.regex,
        })
    }

    /// Looks again for the query; `select` selects the place nearest the
    /// cursor.
    fn find_again(&mut self, select: bool, cx: &mut Context<Self>) {
        if !self.stale || !matches!(self.panel, Some(Panel::Find | Panel::Replace)) {
            return;
        }
        self.stale = false;
        let found = match self.finder(cx) {
            Ok(finder) => {
                self.invalid = false;
                finder.find(self.doc.buffer())
            }
            Err(e) => {
                self.invalid = e == QueryError::Invalid;
                Vec::new()
            }
        };
        let start = self.doc.main().range().start;
        self.current = nearest(&found, start, true);
        self.found = Rc::new(found);
        if select && let Some(i) = self.current {
            let range = self.found[i].clone();
            self.doc.set_cursors(vec![Cursor::select(range.start, range.end)]);
            self.reveal = true;
        }
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count == 0 {
            return;
        }
        let main = self.doc.main().range();
        // From the selection, unless it is the place found.
        let next = match self.current {
            Some(i) if self.found[i] == main => i.checked_add_signed(by).map_or(count - 1, |n| n % count),
            _ => nearest(&self.found, if by < 0 { main.start } else { main.end }, by > 0).unwrap_or(0),
        };
        self.current = Some(next);
        let range = self.found[next].clone();
        self.doc.set_cursors(vec![Cursor::select(range.start, range.end)]);
        self.moved(cx);
    }

    fn replace_one(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Ok(finder) = self.finder(cx) else { return };
        let Some(range) = self.current.and_then(|i| self.found.get(i)).cloned() else {
            return;
        };
        let with = self.replacement.read(cx).text(cx).to_string();
        let text = finder.replacement(self.doc.buffer(), &range, &with);
        self.doc.set_cursors(vec![Cursor::at(range.start)]);
        self.doc.edit(&[Edit::new(range, text)], Kind::Other);
        self.changed(true, cx);
        self.step(1, cx);
    }

    fn replace_all(&mut self, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Ok(finder) = self.finder(cx) else { return };
        let with = self.replacement.read(cx).text(cx).to_string();
        let edits = finder.replace_all(self.doc.buffer(), &with);
        self.doc.edit(&edits, Kind::Other);
        self.changed(true, cx);
    }

    fn toggle(&mut self, which: u8, cx: &mut Context<Self>) {
        match which {
            0 => self.case = !self.case,
            1 => self.word = !self.word,
            _ => self.regex = !self.regex,
        }
        self.stale = true;
        self.find_again(true, cx);
    }

    fn go_to_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.line.read(cx).text(cx).trim().to_string();
        let mut parts = typed.splitn(2, [':', ',']);
        let Some(Ok(line)) = parts.next().map(str::parse::<usize>) else {
            Self::bell(window);
            return;
        };
        self.go_to_line(line, cx);
        if let Some(Ok(col)) = parts.next().map(str::parse::<usize>) {
            let pos = self.doc.main().head;
            let text = self.doc.buffer().line(pos.line);
            let byte = text
                .char_indices()
                .nth(col.saturating_sub(1))
                .map_or(text.len(), |(at, _)| at);
            self.doc.set_cursors(vec![Cursor::at(Pos::new(pos.line, byte))]);
        }
        self.close_panel(window, cx);
        self.moved(cx);
    }

    #[allow(clippy::too_many_lines, reason = "the two bars")]
    fn panel(&self, panel: Panel, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = theme(cx);
        let button =
            |id: &'static str, icon, label: Text| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        let row = || div().flex().items_center().gap(px(4.0));
        let lines = self.doc.buffer().len();
        if panel == Panel::GoTo {
            return div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    row()
                        .child(div().w(px(220.0)).child(self.line.clone()))
                        .child(
                            div()
                                .text_size(text_px(text::SM.size))
                                .text_color(theme.palette.text_muted)
                                .child(tr(&msg!("ui-textEditor-lines", count = lines).into(), cx)),
                        )
                        .child(div().flex_1())
                        .child(
                            button("editor-close", IconName::X, msg!("ui-textEditor-close").into())
                                .on_click(cx.listener(|this, _, window, cx| this.close_panel(window, cx))),
                        ),
                )
                .into_any_element();
        }
        let count = self.found.len();
        let status = if self.invalid {
            tr(&msg!("ui-textEditor-invalid").into(), cx)
        } else if count == 0 {
            tr(&msg!("ui-textEditor-none").into(), cx)
        } else {
            tr(
                &msg!(
                    "ui-textEditor-count",
                    at = self.current.map_or(0, |i| i + 1),
                    count = count
                )
                .into(),
                cx,
            )
        };
        let replacing = panel == Panel::Replace;
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(360.0))
                            .child(self.query.clone()),
                    )
                    .child(
                        button(
                            "editor-case",
                            IconName::CaseSensitive,
                            msg!("ui-textEditor-case").into(),
                        )
                        .pressed(self.case)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle(0, cx))),
                    )
                    .child(
                        button(
                            "editor-word",
                            IconName::WholeWord,
                            msg!("ui-textEditor-word").into(),
                        )
                        .pressed(self.word)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle(1, cx))),
                    )
                    .child(
                        button(
                            "editor-regex",
                            IconName::Regex,
                            msg!("ui-textEditor-regex").into(),
                        )
                        .pressed(self.regex)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle(2, cx))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(4.0))
                            .text_size(text_px(text::SM.size))
                            .text_color(
                                if self.invalid || (count == 0 && !self.query.read(cx).text(cx).is_empty()) {
                                    theme.palette.danger
                                } else {
                                    theme.palette.text_muted
                                },
                            )
                            .child(status),
                    )
                    .child(div().flex_1())
                    .child(
                        button(
                            "editor-previous",
                            IconName::ChevronUp,
                            msg!("ui-textEditor-previous").into(),
                        )
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
                    )
                    .child(
                        button(
                            "editor-next",
                            IconName::ChevronDown,
                            msg!("ui-textEditor-next").into(),
                        )
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
                    )
                    .child(
                        button("editor-close", IconName::X, msg!("ui-textEditor-close").into())
                            .on_click(cx.listener(|this, _, window, cx| this.close_panel(window, cx))),
                    ),
            )
            .when(replacing, |d| {
                d.child(
                    row()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .max_w(px(360.0))
                                .child(self.replacement.clone()),
                        )
                        .child(
                            button(
                                "editor-replace",
                                IconName::Replace,
                                msg!("ui-textEditor-replaceOne").into(),
                            )
                            .disabled(count == 0)
                            .on_click(cx.listener(|this, _, _, cx| this.replace_one(cx))),
                        )
                        .child(
                            button(
                                "editor-replace-all",
                                IconName::ReplaceAll,
                                msg!("ui-textEditor-replaceAll").into(),
                            )
                            .disabled(count == 0)
                            .on_click(cx.listener(|this, _, _, cx| this.replace_all(cx))),
                        ),
                )
            })
            .into_any_element()
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let label = tr(&self.label, cx);
        let panel = self.panel.map(|p| self.panel(p, cx));
        let spoken = window.is_a11y_active().then(|| {
            let main = self.doc.main();
            let at = |p: Pos| (p.line, p.col);
            SpokenText::new(self.doc.buffer().lines(), at(main.anchor), at(main.head))
        });
        // The whole text too, unless it is too long to be copied each time.
        let value = spoken
            .is_some()
            .then(|| self.doc.buffer().lines())
            .filter(|lines| lines.iter().map(String::len).sum::<usize>() <= MAX_VALUE);
        let value = value.map(|lines| SharedString::from(lines.join("\n")));
        let placeholder = self.placeholder.as_ref().map(|p| tr(p, cx));
        let told = self.told.clone();
        let this = cx.entity().downgrade();
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::on_key))
            .when_some(panel, |d, panel| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .child(panel),
                )
            })
            .child(
                div()
                    .id("text-editor")
                    .accessible(Role::MultilineTextInput, label)
                    .when_some(spoken, |d, spoken| {
                        d.a11y_synthetic_children(move |tree| spoken.describe(&told, tree))
                    })
                    .on_a11y_action(gpui::AccessibleAction::SetTextSelection, move |data, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if let Some((anchor, head)) = this.told.asked(data) {
                                this.select_told(anchor, head, cx);
                            }
                        });
                    })
                    .when_some(value, StatefulInteractiveElement::aria_value)
                    .when_some(placeholder, StatefulInteractiveElement::aria_placeholder)
                    .track_focus(&self.focus)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .font(self.look.font())
                    .text_size(text_px(self.look.size))
                    .text_color(theme.palette.text)
                    .child(EditorElement::new(cx.entity())),
            )
            .children(self.popups(window, cx))
    }
}

/// The IME works on the line of the main cursor: offsets count UTF-16 units
/// in it.
impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let line = self.doc.buffer().line(self.doc.main().head.line);
        let bytes = from_utf16(line, &range);
        actual.replace(to_utf16(line, &bytes));
        Some(line[bytes].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let main = self.doc.main();
        let line = self.doc.buffer().line(main.head.line);
        let range = if main.anchor.line == main.head.line {
            let r = main.range();
            r.start.col..r.end.col
        } else {
            main.head.col..main.head.col
        };
        Some(UTF16Selection {
            range: to_utf16(line, &range),
            reversed: main.head < main.anchor,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let marked = self.marked.as_ref()?;
        let line = self.doc.buffer().line(marked.start.line);
        Some(to_utf16(line, &(marked.start.col..marked.end.col)))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            Self::bell(window);
            return;
        }
        let target = self
            .marked
            .take()
            .or_else(|| range.map(|r| self.on_main_line(&r)));
        match target {
            Some(target) => {
                let end = after_text(target.start, text);
                self.doc.edit(&[Edit::new(target, text)], Kind::Typing);
                self.doc.set_cursors(vec![Cursor::at(end)]);
            }
            None => self.doc.insert(text),
        }
        self.changed(true, cx);
        let mut typed = text.chars();
        if let (Some(c), None) = (typed.next(), typed.next()) {
            cx.emit(EditorEvent::Typed(c));
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            Self::bell(window);
            return;
        }
        let target = self
            .marked
            .take()
            .or_else(|| range.map(|r| self.on_main_line(&r)))
            .unwrap_or_else(|| self.doc.main().range());
        let start = target.start;
        self.doc.edit(&[Edit::new(target, text)], Kind::Typing);
        let end = after_text(start, text);
        self.marked = (!text.is_empty() && end.line == start.line).then_some(start..end);
        let cursor = selected.map_or(end, |r| {
            let bytes = from_utf16(text, &r);
            Pos::new(start.line, start.col + bytes.end)
        });
        self.doc.set_cursors(vec![Cursor::at(cursor)]);
        self.changed(true, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: gpui::Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<gpui::Bounds<Pixels>> {
        let pos = self.on_main_line(&range);
        let top = self.top_at(pos.start);
        let (from, to) = (self.x_at(pos.start)?, self.x_at(pos.end)?);
        Some(gpui::Bounds::from_corners(
            point(from, top),
            point(to.max(from), top + self.row),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let pos = self.pos_at(at, window);
        let main = self.doc.main().head.line;
        (pos.line == main).then(|| to_utf16(self.doc.buffer().line(main), &(0..pos.col)).end)
    }
}

impl Editor {
    /// A range of UTF-16 units of the line of the main cursor.
    fn on_main_line(&self, range: &Range<usize>) -> Range<Pos> {
        let line = self.doc.main().head.line;
        let bytes = from_utf16(self.doc.buffer().line(line), range);
        Pos::new(line, bytes.start)..Pos::new(line, bytes.end)
    }
}

/// The line at `y` below the top of the text, lines being `row` high.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a line number, not negative"
)]
fn line_at(y: Pixels, row: Pixels) -> usize {
    (y / row).floor().max(0.0) as usize
}

/// The top of `line` below the top of the text.
#[allow(clippy::cast_precision_loss, reason = "line numbers")]
fn top_of(line: usize, row: Pixels) -> Pixels {
    row * line as f32
}

/// `shown` laid out in the font of the text, without colours.
fn shape_plain(shown: &Shown, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let runs = shown.runs(&style.font(), (style.color, style.color), &[], None);
    window.text_system().shape_line(
        shown.text.clone(),
        style.font_size.to_pixels(window.rem_size()),
        &runs,
        None,
    )
}

/// Where `text` ends once written at `start`.
fn after_text(start: Pos, text: &str) -> Pos {
    match text.rfind('\n') {
        Some(at) => Pos::new(start.line + text.matches('\n').count(), text.len() - at - 1),
        None => Pos::new(start.line, start.col + text.len()),
    }
}

fn from_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    let to_bytes = |units: usize| {
        let mut count = 0;
        for (at, c) in text.char_indices() {
            if count >= units {
                return at;
            }
            count += c.len_utf16();
        }
        text.len()
    };
    to_bytes(range.start)..to_bytes(range.end)
}

fn to_utf16(text: &str, range: &Range<usize>) -> Range<usize> {
    let units = |bytes: usize| {
        text.get(..bytes.min(text.len()))
            .map_or(0, |t| t.encode_utf16().count())
    };
    units(range.start)..units(range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ime_offsets_count_utf16_units() {
        let line = "a😀é";
        assert_eq!(to_utf16(line, &(0..line.len())), 0..4);
        assert_eq!(from_utf16(line, &(1..3)), 1..5);
        assert_eq!(from_utf16(line, &(3..9)), 5..line.len());
        assert_eq!(after_text(Pos::new(2, 3), "ab"), Pos::new(2, 5));
        assert_eq!(after_text(Pos::new(2, 3), "a\nbc"), Pos::new(3, 2));
    }

    #[gpui::test]
    fn lines_are_replaced_and_given_back(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        let lines = |v: Vec<&str>| v.into_iter().map(String::from).collect::<Vec<_>>();
        let run = |text: &str, range: Range<usize>, with: Vec<&str>, cx: &mut gpui::VisualTestContext| {
            view.update(cx, |e, cx| {
                e.open(text, "txt", false, &Format::default(), cx);
                e.replace_lines(range, &lines(with), cx);
                e.text()
            })
        };
        assert_eq!(run("a\nb\nc", 1..2, vec!["x", "y"], cx), "a\nx\ny\nc");
        assert_eq!(run("a\nb\nc", 1..1, vec!["x"], cx), "a\nx\nb\nc");
        assert_eq!(run("a\nb\nc", 1..3, vec![], cx), "a");
        assert_eq!(run("a\nb\nc", 2..3, vec!["z"], cx), "a\nb\nz");
        assert_eq!(run("a\nb", 2..2, vec!["c"], cx), "a\nb\nc");
        assert_eq!(run("a\nb\nc", 0..1, vec![], cx), "b\nc");
        let back = view.update(cx, |e, _| {
            e.doc.undo();
            e.text()
        });
        assert_eq!(back, "a\nb\nc");
    }

    #[gpui::test]
    fn a_selection_is_dragged_and_dropped(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        cx.simulate_resize(gpui::size(gpui::px(800.0), gpui::px(400.0)));
        view.update(cx, |e, cx| {
            e.open("one two\nthree", "txt", false, &Format::default(), cx);
            e.doc
                .set_cursors(vec![Cursor::select(Pos::new(0, 4), Pos::new(0, 7))]);
            cx.notify();
        });
        cx.run_until_parked();
        let at = |pos: Pos, cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |e, _| {
                let x = e.x_at(pos).unwrap();
                let y = e.area.top() + top_of(pos.line, e.row) - e.scroll.y + e.row / 2.0;
                point(x + gpui::px(1.0), y)
            })
        };
        let (from, to) = (at(Pos::new(0, 5), cx), at(Pos::new(1, 5), cx));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        let text = view.read_with(cx, |e, _| e.text());
        assert_eq!(text, "one \nthreetwo");
        // A press in the selection without moving only places the cursor.
        let inside = at(Pos::new(1, 7), cx);
        cx.simulate_mouse_down(inside, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(inside, MouseButton::Left, Modifiers::none());
        let (text, selected) = view.read_with(cx, |e, _| (e.text(), e.doc.main().range()));
        assert_eq!(text, "one \nthreetwo");
        assert!(selected.is_empty());
    }

    #[gpui::test]
    fn brackets_are_counted_outside_strings(cx: &mut gpui::TestAppContext) {
        use crate::code::TokenKind;
        let tokens = [(5..9, TokenKind::String)];
        assert_eq!(
            brackets("f(a, \"(]\") {", Some(&tokens)),
            [(1, true), (9, false), (11, true)]
        );
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        let depths = view.update(cx, |e, cx| {
            e.open("a {\n  b [(\n  )]\n}\n", "txt", false, &Format::default(), cx);
            if let Some(colours) = &mut e.colours {
                colours.colour(e.doc.buffer().lines(), 10);
            }
            e.read_depths(10);
            e.depths.clone()
        });
        assert_eq!(depths, [0, 1, 3, 1, 0]);
        // An edit reads them again from its line.
        let depths = view.update(cx, |e, cx| {
            e.replace_lines(0..1, &["a".to_string()], cx);
            if let Some(colours) = &mut e.colours {
                colours.colour(e.doc.buffer().lines(), 10);
            }
            e.read_depths(10);
            e.depths.clone()
        });
        assert_eq!(depths, [0, 0, 2, 0, 0]);
    }

    #[test]
    fn blank_lines_take_the_indentation_that_follows() {
        let doc = Document::new("fn a() {\n\tif x {\n\n        y();\n  \n    }\n}");
        let levels: Vec<usize> = (0..7).map(|i| indent_of(&doc, i, 4)).collect();
        assert_eq!(levels, [0, 4, 8, 8, 4, 4, 0]);
        assert_eq!(indent_width("   ", 4), None);
        assert_eq!(indent_width("\t x", 4), Some(5));
    }

    #[test]
    fn the_line_height_follows_the_size() {
        assert!(
            (Look::default().row() - ROW).abs() < f32::EPSILON,
            "same as before"
        );
        let big = Look {
            size: 20.0,
            line_height: 120.0,
            ..Look::default()
        };
        assert!((big.row() - 24.0).abs() < f32::EPSILON);
        let tight = Look {
            line_height: 50.0,
            ..Look::default()
        };
        assert!((tight.row() - 13.0).abs() < f32::EPSILON, "never below the text");
    }

    #[gpui::test]
    fn folds_hide_lines_and_long_lines_wrap(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        cx.simulate_resize(gpui::size(gpui::px(800.0), gpui::px(400.0)));
        view.update(cx, |e, cx| {
            e.open(
                "fn a() {\n    one();\n\n    two();\n}\nend",
                "rs",
                false,
                &Format::default(),
                cx,
            );
        });
        cx.run_until_parked();
        let shown = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |e, _| {
                e.drawn
                    .iter()
                    .map(|(_, p, s, _)| (p.line, s.text.to_string()))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(shown(cx).len(), 6);
        // The fold of line 1 closed: its body is hidden, then shown again.
        view.update(cx, |e, cx| e.toggle_fold(0, cx));
        cx.run_until_parked();
        let lines: Vec<usize> = shown(cx).iter().map(|(l, _)| *l).collect();
        assert_eq!(lines, [0, 4, 5]);
        // Down from the fold goes past what it hides.
        view.update(cx, |e, _| {
            e.doc.set_cursors(vec![Cursor::at(Pos::new(0, 2))]);
            e.move_rows(1, false);
            assert_eq!(e.doc.main().head, Pos::new(4, 1));
        });
        // A cursor sent inside opens the fold.
        view.update(cx, |e, cx| e.go_to_line(2, cx));
        cx.run_until_parked();
        assert_eq!(shown(cx).len(), 6);
        // Folds follow the lines added above them.
        view.update(cx, |e, cx| {
            e.toggle_fold(0, cx);
            e.replace_lines(0..0, &["// head".to_string()], cx);
            assert!(e.folded.contains(&1));
            e.fold_all(false, cx);
        });
        // Wrapping: a long line takes several rows, all of its text drawn.
        let long = "word ".repeat(60);
        view.update(cx, |e, cx| {
            e.open(&long, "txt", false, &Format::default(), cx);
            e.set_look(
                Look {
                    wrap: true,
                    ..Look::default()
                },
                cx,
            );
        });
        cx.run_until_parked();
        let rows = shown(cx);
        assert!(rows.len() > 2, "{rows:?}");
        assert_eq!(rows.iter().map(|(_, t)| t.as_str()).collect::<String>(), long);
        view.update(cx, |e, _| {
            e.doc.set_cursors(vec![Cursor::at(Pos::new(0, 2))]);
            e.move_rows(1, false);
            assert_eq!(e.rows.row_of(e.doc.main().head), 1);
        });
    }

    #[gpui::test]
    fn saving_by_itself_leaves_the_line_typed_alone(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        cx.update(|cx| {
            cx.set_global(EditorLook(Look {
                indent: Indent { tabs: true, size: 8 },
                ..Look::default()
            }));
        });
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        view.update(cx, |v, cx| {
            v.open("a  \nb  ", "txt", false, &Format::default(), cx);
            assert_eq!(
                v.indent(),
                Indent { tabs: true, size: 8 },
                "nothing tells the indentation"
            );
            let tidy = Format {
                trim: Some(true),
                final_newline: Some(true),
                ..Format::default()
            };
            v.go_to(2, 4, cx);
            v.prepare_save(&tidy, true, cx);
            assert_eq!(v.text(), "a\nb  ");
            v.prepare_save(&tidy, false, cx);
            assert_eq!(v.text(), "a\nb\n");
            v.open("a\n  b\n  c", "txt", false, &Format::default(), cx);
            assert_eq!(v.indent(), Indent { tabs: false, size: 2 }, "the text tells");
        });
        cx.update(|_, cx| {
            cx.set_global(EditorLook(Look {
                size: 20.0,
                ..Look::default()
            }));
        });
        view.read_with(cx, |v, _| assert!((v.look.size - 20.0).abs() < f32::EPSILON));
    }

    #[gpui::test]
    fn a_rust_file_is_coloured_by_its_tree_off_the_interface(cx: &mut gpui::TestAppContext) {
        use crate::code::TokenKind;
        cx.update(|cx| cx.set_global(nexora_ui::theme::Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| Editor::new(Text::data("Code"), window, cx));
        view.update(cx, |e, cx| {
            e.open("fn main() {}\nlet x = 1;", "rs", false, &Format::default(), cx);
        });
        cx.run_until_parked();
        let kinds = |cx: &mut gpui::VisualTestContext, line: usize| {
            view.read_with(cx, |e, _| {
                let colours = e.colours.as_ref().unwrap();
                assert!(colours.by_tree());
                colours
                    .line(line)
                    .unwrap_or_default()
                    .iter()
                    .map(|(_, k)| *k)
                    .collect::<Vec<_>>()
            })
        };
        assert!(kinds(cx, 0).contains(&TokenKind::Keyword));
        // A comment typed: parsed again from the previous tree.
        view.update(cx, |e, cx| {
            e.replace_lines(1..2, &["// let x = 1;".to_string()], cx);
        });
        cx.run_until_parked();
        assert_eq!(kinds(cx, 1), [TokenKind::Comment]);
    }

    #[test]
    fn the_editor_keeps_tab_and_comment_keys() {
        let key = |text: &'static str| gpui::Keystroke::parse(text).unwrap();
        assert!(kept(&key("tab")) && kept(&key("shift-tab")) && kept(&key("ctrl-/")));
        assert!(!kept(&key("ctrl-tab")) && !kept(&key("ctrl-k")));
    }
}
