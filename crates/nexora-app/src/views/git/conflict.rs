//! The conflict assistant: a file in conflict block by block (our version,
//! the version both started from, theirs) with an editable result, and the
//! whole-file choices.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, EventEmitter, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_git::{Conflict, ConflictBlock, ConflictContent, ConflictKind, ConflictPart, Side};
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::{Loaded, faint};
use crate::git::GitService;

/// Visible lines of the result.
const RESULT_ROWS: usize = 7;
/// Lines shown around a block.
const CONTEXT: usize = 3;
/// Height of a line of a version.
const ROW: f32 = 20.0;
/// Under this window width, the versions are one above the other.
const STACKED: f32 = 1280.0;
/// Least height of a version: the assistant scrolls in a small window.
const VERSION: f32 = 176.0;

/// What the user asks of the Git view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConflictAction {
    /// Keep one side of the whole file.
    Keep(Side),
    /// Write this text, made from the first one.
    Save {
        /// The text read.
        before: String,
        /// The text to write.
        after: String,
    },
    /// Open the file in the editor.
    OpenEditor,
}

/// How a block is resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Choice {
    /// Not yet.
    #[default]
    Open,
    Ours,
    Theirs,
    /// Our lines, then theirs.
    Both,
    /// Typed by the user.
    Edited(String),
}

/// `text` with its lines ended by `eol`, the last one included.
fn with_endings(text: &str, eol: &str) -> String {
    text.lines().flat_map(|l| [l, eol]).collect()
}

impl Choice {
    /// The lines of the file; `None` while the block is open.
    fn lines(&self, block: &ConflictBlock, eol: &str) -> Option<String> {
        match self {
            Self::Open => None,
            Self::Ours => Some(block.ours.clone()),
            Self::Theirs => Some(block.theirs.clone()),
            Self::Both => Some(format!("{}{}", block.ours, block.theirs)),
            Self::Edited(text) => Some(with_endings(text, eol)),
        }
    }

    fn label(&self) -> Msg {
        match self {
            Self::Open => msg!("git-conflicts-stateOpen"),
            Self::Ours => msg!("git-conflicts-stateOurs"),
            Self::Theirs => msg!("git-conflicts-stateTheirs"),
            Self::Both => msg!("git-conflicts-stateBoth"),
            Self::Edited(_) => msg!("git-conflicts-stateEdited"),
        }
    }
}

/// The text of a file in conflict, and the choices made.
#[derive(Debug)]
struct Draft {
    before: String,
    parts: Vec<ConflictPart>,
    /// One per block.
    choices: Vec<Choice>,
}

impl Draft {
    fn new(before: String, parts: Vec<ConflictPart>) -> Self {
        let blocks = parts
            .iter()
            .filter(|p| matches!(p, ConflictPart::Block(_)))
            .count();
        Self {
            before,
            parts,
            choices: vec![Choice::Open; blocks],
        }
    }

    fn eol(&self) -> &'static str {
        if self.before.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// The block `n` and its position among the parts.
    fn block(&self, n: usize) -> Option<(usize, &ConflictBlock)> {
        self.parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p {
                ConflictPart::Block(b) => Some((i, b)),
                ConflictPart::Common(_) => None,
            })
            .nth(n)
    }

    /// The lines without conflict just before and just after a part.
    fn around(&self, part: usize) -> (Vec<&str>, Vec<&str>) {
        fn lines(part: Option<&ConflictPart>) -> Vec<&str> {
            match part {
                Some(ConflictPart::Common(text)) => text.lines().collect(),
                _ => Vec::new(),
            }
        }
        let before = lines(part.checked_sub(1).and_then(|i| self.parts.get(i)));
        let mut after = lines(self.parts.get(part + 1));
        after.truncate(CONTEXT);
        (before[before.len().saturating_sub(CONTEXT)..].to_vec(), after)
    }

    fn resolved(&self) -> usize {
        self.choices.iter().filter(|c| **c != Choice::Open).count()
    }

    /// The first open block after `from`, or before it.
    fn next_open(&self, from: usize) -> Option<usize> {
        let n = self.choices.len();
        (1..=n)
            .map(|d| (from + d) % n)
            .find(|&i| self.choices[i] == Choice::Open)
    }

    /// The whole file; `None` while a block is open.
    fn result(&self) -> Option<String> {
        let mut choices = self.choices.iter();
        self.parts
            .iter()
            .map(|p| match p {
                ConflictPart::Common(text) => Some(text.clone()),
                ConflictPart::Block(b) => choices.next()?.lines(b, self.eol()),
            })
            .collect()
    }
}

/// A line of a version: its text, whether it is in conflict, and whether
/// it is part of the file (or says that there is none).
type Line = (SharedString, bool, bool);

/// What can be done with the file.
enum Content {
    Blocks(Draft),
    Broken,
    Whole,
}

/// The assistant of one file.
pub struct ConflictView {
    service: GitService,
    project: String,
    path: String,
    window: AnyWindowHandle,
    state: Loaded<(ConflictKind, Content)>,
    /// The block shown.
    current: usize,
    result: Entity<TextField>,
    /// During a rebase, git swaps the two sides.
    rebasing: bool,
    busy: bool,
    _subscription: Subscription,
}

impl std::fmt::Debug for ConflictView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConflictView")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ConflictAction> for ConflictView {}

impl ConflictView {
    /// The assistant of `path`; the file is read in the background.
    pub fn new(
        service: GitService,
        project: String,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let result = cx.new(|cx| {
            TextField::multiline(
                msg!("git-conflicts-result"),
                msg!("git-conflicts-resultHint"),
                RESULT_ROWS,
                window,
                cx,
            )
        });
        let subscription = cx.subscribe(&result, |this: &mut Self, _, e: &Changed, cx| {
            this.typed(&e.0, cx)
        });
        let mut view = Self {
            service,
            project,
            path,
            window: window.window_handle(),
            state: Loaded::Loading,
            current: 0,
            result,
            rebasing: false,
            busy: false,
            _subscription: subscription,
        };
        view.refresh(cx);
        view
    }

    /// Whether a rebase is in progress.
    pub fn set_rebasing(&mut self, rebasing: bool) {
        self.rebasing = rebasing;
    }

    /// A change of the file is running.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    /// Reads the file again; the choices stay when it did not change.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let (service, id, path, window) = (
            self.service.clone(),
            self.project.clone(),
            self.path.clone(),
            self.window,
        );
        let task = cx.background_spawn(async move { service.conflict(&id, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = window.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok(c) => this.loaded(c, window, cx),
                        Err(e) => this.state = Loaded::Failed(e),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn loaded(&mut self, conflict: Conflict, window: &mut Window, cx: &mut Context<Self>) {
        let content = match conflict.content {
            ConflictContent::Text { text, parts } => {
                if self.draft().is_some_and(|d| d.before == text) {
                    return;
                }
                Content::Blocks(Draft::new(text, parts))
            }
            ConflictContent::BrokenMarkers => Content::Broken,
            ConflictContent::Whole => Content::Whole,
        };
        self.state = Loaded::Ready((conflict.kind, content));
        self.show(0, window, cx);
    }

    fn draft(&self) -> Option<&Draft> {
        match &self.state {
            Loaded::Ready((_, Content::Blocks(d))) => Some(d),
            _ => None,
        }
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        match &mut self.state {
            Loaded::Ready((_, Content::Blocks(d))) => Some(d),
            _ => None,
        }
    }

    /// The text of the result field for the block shown.
    fn shown_result(&self) -> String {
        let shown = self.draft().and_then(|d| {
            let (_, block) = d.block(self.current)?;
            match d.choices.get(self.current)? {
                Choice::Edited(text) => Some(text.clone()),
                choice => {
                    let text = choice.lines(block, d.eol())?.replace("\r\n", "\n");
                    // The last line ending would show an empty line.
                    Some(text.strip_suffix('\n').unwrap_or(&text).to_string())
                }
            }
        });
        shown.unwrap_or_default()
    }

    fn show(&mut self, block: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.current = block;
        let text = self.shown_result();
        self.result.update(cx, |f, cx| f.load_text(&text, window, cx));
        cx.notify();
    }

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current;
        if let Some(c) = self.draft_mut().and_then(|d| d.choices.get_mut(current)) {
            *c = choice;
        }
        self.show(current, window, cx);
    }

    /// The result changed: by the user, unless it is the text just shown.
    fn typed(&mut self, text: &str, cx: &mut Context<Self>) {
        if text == self.shown_result() {
            return;
        }
        let current = self.current;
        if let Some(c) = self.draft_mut().and_then(|d| d.choices.get_mut(current)) {
            *c = Choice::Edited(text.to_string());
        }
        cx.notify();
    }

    fn save(&self, cx: &mut Context<Self>) {
        if let Some(d) = self.draft()
            && let Some(after) = d.result()
        {
            cx.emit(ConflictAction::Save {
                before: d.before.clone(),
                after,
            });
        }
    }

    /// The button that keeps a whole side.
    fn keep(&self, side: Side, kind: ConflictKind, cx: &mut Context<Self>) -> Button {
        let (id, kept, deleted) = match side {
            Side::Ours => (
                "git-conflict-ours",
                msg!("git-conflicts-ours"),
                msg!("git-conflicts-oursDeleted"),
            ),
            Side::Theirs => (
                "git-conflict-theirs",
                msg!("git-conflicts-theirs"),
                msg!("git-conflicts-theirsDeleted"),
            ),
        };
        Button::new(id, if kind.has(side) { kept } else { deleted })
            .size(ButtonSize::Sm)
            .disabled(self.busy)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ConflictAction::Keep(side))))
    }

    fn header(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let kind = match &self.state {
            Loaded::Ready((kind, _)) => Some(*kind),
            _ => None,
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.path.clone()),
                    )
                    .when_some(kind, |d, kind| {
                        d.child(faint(t(&kind_text(kind), cx), theme).truncate())
                    }),
            )
            .child(
                IconButton::new(
                    "git-conflict-editor",
                    IconName::FileCode2,
                    msg!("git-changes-openInEditor"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ConflictAction::OpenEditor))),
            )
            .when_some(kind, |d, kind| {
                d.child(self.keep(Side::Ours, kind, cx))
                    .child(self.keep(Side::Theirs, kind, cx))
            })
            .into_any_element()
    }

    /// Which block is shown, and what to take for it.
    fn block_bar(&self, draft: &Draft, cx: &mut Context<Self>) -> AnyElement {
        let total = draft.choices.len();
        let current = self.current;
        let step =
            |id: &'static str, icon: IconName, label: Msg, to: Option<usize>, cx: &mut Context<Self>| {
                IconButton::new(id, icon, label)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(to.is_none())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(to) = to {
                            this.show(to, window, cx);
                        }
                    }))
            };
        let take = |id: &'static str, label: Msg, choice: Choice, cx: &mut Context<Self>| {
            Button::new(id, label)
                .size(ButtonSize::Sm)
                .pressed(draft.choices.get(current) == Some(&choice))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(choice.clone(), window, cx)))
        };
        let position = msg!(
            "git-conflicts-position",
            number = i64::try_from(current + 1).unwrap_or(i64::MAX),
            count = i64::try_from(total).unwrap_or(i64::MAX)
        );
        let previous = step(
            "git-conflict-previous",
            IconName::ChevronLeft,
            msg!("git-conflicts-previous"),
            current.checked_sub(1),
            cx,
        );
        let next = step(
            "git-conflict-next",
            IconName::ChevronRight,
            msg!("git-conflicts-next"),
            Some(current + 1).filter(|n| *n < total),
            cx,
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&position, cx)),
            )
            .child(div().flex().child(previous).child(next))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(take(
                        "git-conflict-take-ours",
                        msg!("git-conflicts-takeOurs"),
                        Choice::Ours,
                        cx,
                    ))
                    .child(take(
                        "git-conflict-take-theirs",
                        msg!("git-conflicts-takeTheirs"),
                        Choice::Theirs,
                        cx,
                    ))
                    .child(take(
                        "git-conflict-take-both",
                        msg!("git-conflicts-takeBoth"),
                        Choice::Both,
                        cx,
                    )),
            )
            .into_any_element()
    }

    /// The three versions of the block shown.
    fn versions(&self, draft: &Draft, stacked: bool, theme: &Theme, cx: &App) -> AnyElement {
        let Some((part, block)) = draft.block(self.current) else {
            return div().into_any_element();
        };
        let around = draft.around(part);
        let p = theme.palette;
        div()
            .flex()
            .when(stacked, Styled::flex_col)
            .flex_1()
            .flex_shrink_0()
            // The three versions and the gaps between them.
            .min_h(px(if stacked { 3.0 * VERSION + 16.0 } else { VERSION }))
            .gap(px(8.0))
            .px(px(12.0))
            .child(version(
                "git-conflict-lines-ours",
                titled(&msg!("git-conflicts-stateOurs"), &block.ours_label, cx),
                Some(&block.ours),
                &around,
                p.info.alpha(0.14).into(),
                theme,
                cx,
            ))
            .child(version(
                "git-conflict-lines-base",
                t(&msg!("git-conflicts-base"), cx),
                block.base.as_deref(),
                &around,
                p.surface_hover.into(),
                theme,
                cx,
            ))
            .child(version(
                "git-conflict-lines-theirs",
                titled(&msg!("git-conflicts-stateTheirs"), &block.theirs_label, cx),
                Some(&block.theirs),
                &around,
                p.git_added.alpha(0.14).into(),
                theme,
                cx,
            ))
            .into_any_element()
    }

    /// The result of the block shown, editable.
    fn result_box(&self, draft: &Draft, theme: &Theme, cx: &App) -> AnyElement {
        let choice = draft.choices.get(self.current).cloned().unwrap_or_default();
        let open = choice == Choice::Open;
        let state = if !open && self.result.read(cx).text(cx).is_empty() {
            msg!("git-conflicts-stateRemoved")
        } else {
            choice.label()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(12.0))
            .flex_none()
            .pt(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(&msg!("git-conflicts-result"), cx)),
                    )
                    .child(faint(t(&state, cx), theme).when(open, |d| d.text_color(theme.palette.warning))),
            )
            .child(div().font(nexora_ui::fonts::mono()).child(self.result.clone()))
            .into_any_element()
    }

    /// What is left, the next open block, and the button that ends it.
    fn footer(&self, draft: &Draft, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (done, total) = (draft.resolved(), draft.choices.len());
        let next = draft.next_open(self.current).filter(|n| *n != self.current);
        let progress = msg!(
            "git-conflicts-progress",
            done = i64::try_from(done).unwrap_or(i64::MAX),
            count = i64::try_from(total).unwrap_or(i64::MAX)
        );
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(total > 0, |d| d.child(faint(t(&progress, cx), theme))),
            )
            .when_some(next, |d, next| {
                d.child(
                    Button::new("git-conflict-next-open", msg!("git-conflicts-nextOpen"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(move |this, _, window, cx| this.show(next, window, cx))),
                )
            })
            .child(
                Button::new("git-conflict-save", msg!("git-conflicts-markResolved"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .disabled(done < total || self.busy)
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .into_any_element()
    }
}

/// `title · label`, or the title alone.
fn titled(title: &Msg, label: &str, cx: &App) -> SharedString {
    let title = t(title, cx);
    if label.is_empty() {
        title
    } else {
        format!("{title} · {label}").into()
    }
}

fn message(icon: IconName, title: Msg, description: Msg) -> AnyElement {
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(16.0))
        .child(EmptyState::new(icon, title).description(description))
        .into_any_element()
}

/// The box of a version; `text` is `None` when it is not known.
fn version(
    id: &'static str,
    title: SharedString,
    text: Option<&str>,
    around: &(Vec<&str>, Vec<&str>),
    color: Hsla,
    theme: &Theme,
    cx: &App,
) -> AnyElement {
    let p = theme.palette;
    let note = match text {
        None => Some(msg!("git-conflicts-noBase")),
        Some(_) => None,
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h(px(VERSION))
        .border_1()
        .border_color(p.border)
        .rounded(px(6.0))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .px(px(8.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(p.border)
                .bg(p.bg_subtle)
                .text_size(text_px(text::XS.size))
                .text_color(p.text_muted)
                .truncate()
                .child(title),
        )
        .child(
            div().flex_1().min_h_0().child(match note {
                Some(note) => div()
                    .p(px(8.0))
                    .child(faint(t(&note, cx), theme))
                    .into_any_element(),
                None => {
                    let removed = t(&msg!("git-conflicts-noLines"), cx);
                    version_lines(id, text.unwrap_or_default(), removed, around, color, theme)
                }
            }),
        )
        .into_any_element()
}

/// The lines of a version, between the lines around the block.
fn version_lines(
    id: &'static str,
    text: &str,
    removed: SharedString,
    around: &(Vec<&str>, Vec<&str>),
    color: Hsla,
    theme: &Theme,
) -> AnyElement {
    let shown = |l: &str| SharedString::from(l.replace('\t', "    "));
    let lines: Rc<Vec<Line>> = Rc::new(
        around
            .0
            .iter()
            .map(|l| (shown(l), false, true))
            .chain(text.is_empty().then_some((removed, true, false)))
            .chain(text.lines().map(|l| (shown(l), true, true)))
            .chain(around.1.iter().map(|l| (shown(l), false, true)))
            .collect(),
    );
    let (normal, muted) = (theme.palette.text, theme.palette.text_faint);
    uniform_list(id, lines.len(), move |range: Range<usize>, _, _| {
        range
            .map(|i| {
                let (line, conflict, real) = &lines[i];
                div()
                    .h(px(ROW))
                    .w_full()
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_color(if *conflict && *real { normal } else { muted })
                    .when(*conflict, |d| d.bg(color))
                    .child(line.clone())
            })
            .collect::<Vec<_>>()
    })
    .font(nexora_ui::fonts::mono())
    .size_full()
    .scrollbar()
    .into_any_element()
}

fn kind_text(kind: ConflictKind) -> Msg {
    match kind {
        ConflictKind::BothModified => msg!("git-conflicts-bothModified"),
        ConflictKind::BothAdded => msg!("git-conflicts-bothAdded"),
        ConflictKind::BothDeleted => msg!("git-conflicts-bothDeleted"),
        ConflictKind::DeletedByUs => msg!("git-conflicts-deletedByUs"),
        ConflictKind::DeletedByThem => msg!("git-conflicts-deletedByThem"),
        ConflictKind::AddedByUs => msg!("git-conflicts-addedByUs"),
        ConflictKind::AddedByThem => msg!("git-conflicts-addedByThem"),
    }
}

impl Render for ConflictView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let stacked = window.viewport_size().width < gpui::px(STACKED);
        let column = || div().flex().flex_col().flex_1().min_h_0();
        let body = match &self.state {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-conflict-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.refresh(cx)))
                .into_any_element(),
            Loaded::Ready((_, Content::Whole)) => message(
                IconName::Merge,
                msg!("git-conflicts-whole"),
                msg!("git-conflicts-wholeWhat"),
            ),
            Loaded::Ready((_, Content::Broken)) => message(
                IconName::AlertTriangle,
                msg!("git-conflicts-broken"),
                msg!("git-conflicts-brokenWhat"),
            ),
            Loaded::Ready((_, Content::Blocks(draft))) if draft.choices.is_empty() => column()
                .child(message(
                    IconName::CircleCheck,
                    msg!("git-conflicts-noneLeft"),
                    msg!("git-conflicts-noneLeftWhat"),
                ))
                .child(self.footer(draft, &theme, cx))
                .into_any_element(),
            Loaded::Ready((_, Content::Blocks(draft))) => column()
                .child(self.block_bar(draft, cx))
                .child(
                    column()
                        .id("git-conflict-block")
                        .overflow_y_scroll()
                        .child(self.versions(draft, stacked, &theme, cx))
                        .child(self.result_box(draft, &theme, cx)),
                )
                .child(self.footer(draft, &theme, cx))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .child(self.header(&theme, cx))
            .when(self.rebasing, |d| {
                d.child(
                    div()
                        .px(px(12.0))
                        .py(px(6.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .child(faint(t(&msg!("git-conflicts-rebaseSides"), cx), &theme)),
                )
            })
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(text: &str) -> Draft {
        Draft::new(text.into(), nexora_git::parse_conflicts(text).unwrap())
    }

    #[test]
    fn the_result_follows_the_choices_and_keeps_the_line_endings() {
        let mut d = draft(
            "a\r\n<<<<<<< HEAD\r\nb\r\n=======\r\nc\r\n>>>>>>> t\r\nd\r\n<<<<<<< HEAD\r\n=======\r\ne\r\n>>>>>>> t\r\n",
        );
        assert_eq!((d.resolved(), d.next_open(0), d.result()), (0, Some(1), None));
        d.choices[0] = Choice::Both;
        assert_eq!((d.next_open(0), d.result()), (Some(1), None));
        d.choices[1] = Choice::Ours;
        assert_eq!(d.next_open(1), None);
        assert_eq!(d.result().unwrap(), "a\r\nb\r\nc\r\nd\r\n");
        d.choices[1] = Choice::Edited("x\ny".into());
        assert_eq!(d.result().unwrap(), "a\r\nb\r\nc\r\nd\r\nx\r\ny\r\n");
        d.choices[1] = Choice::Edited(String::new());
        assert_eq!(d.result().unwrap(), "a\r\nb\r\nc\r\nd\r\n");
    }

    #[test]
    fn a_block_shows_the_lines_around_it() {
        let d = draft("1\n2\n3\n4\n<<<<<<< a\n=======\n>>>>>>> b\n5\n");
        let (part, _) = d.block(0).unwrap();
        assert_eq!(d.around(part), (vec!["2", "3", "4"], vec!["5"]));
    }
}
