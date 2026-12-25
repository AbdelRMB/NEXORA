//! One terminal drawn by GPUI: the grid of its session as coloured lines,
//! the cursor, the selection, search, links and paths, copy and paste.
//! An entity of its own, redrawn only when its output changes.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Bounds, ClipboardItem, Context, Entity, EventEmitter, FocusHandle,
    Focusable, Font, InteractiveElement, IntoElement, KeyDownEvent, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point as PxPoint, Render, Role,
    ScrollDelta, ScrollEvent, StatefulInteractiveElement, Styled, StyledText, Subscription, Task, Window,
    canvas, div, px,
};
use nexora_ai::Topic;
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::definitions as keys;
use nexora_terminal::alacritty_terminal::grid::{Dimensions, Scroll};
use nexora_terminal::alacritty_terminal::index::Side;
use nexora_terminal::alacritty_terminal::selection::{Selection, SelectionType};
use nexora_terminal::alacritty_terminal::term::TermMode;
use nexora_terminal::alacritty_terminal::vte::ansi::CursorShape;
use nexora_terminal::links::{find_paths, find_urls};
use nexora_terminal::{RunCommand, Session, TermSize};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::Theme;
use nexora_widgets::button::{ButtonSize, ButtonVariant, IconButton};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::{Lines, ScrollSource, Scrollbar};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Icon, IconName, IconSize};

use super::grid::{self, Colours, Frame, Marks};
use super::keys as input;
use super::search::Search;
use crate::startup::Services;
use crate::views::explain::{Closed, ExplainDialog};

/// Lines scrolled by a notch of the wheel.
const NOTCH: f32 = 3.0;

/// Space around the grid.
const PADDING: f32 = 6.0;
/// Width of the marks of the commands, on the left.
const MARKS: f32 = 10.0;
/// Time in which a notch of the wheel covers two thirds of its way.
const GLIDE: f32 = 0.045;
/// Outputs shown as soon as they come, one after the other: a key and its
/// echo never wait.
const BURST: u32 = 4;
/// Time between two frames of an output that goes on: without it, the
/// window would be drawn hundreds of times a second and do nothing else.
const PACE: Duration = Duration::from_millis(8);
/// Half period of the blinking cursor.
const BLINK: Duration = Duration::from_millis(530);

/// What the view tells its container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The title, the program or the end of the session changed.
    Changed,
}

/// Size of a cell, from the font settings.
#[derive(Clone, Debug)]
struct Metrics {
    font: Font,
    size: Pixels,
    cell_w: f32,
    line_h: f32,
}

impl Metrics {
    fn read(services: &Services, window: &Window) -> Self {
        let settings = &services.settings;
        let family = settings.string(keys::TERMINAL_FONT_FAMILY);
        let mut font = nexora_ui::fonts::mono();
        if !family.trim().is_empty() {
            font.family = family.trim().to_string().into();
        }
        // The terminal keeps its own font size, zoomed with the interface.
        let size = f32::from(u16::try_from(settings.int(keys::TERMINAL_FONT_SIZE)).unwrap_or(13))
            * nexora_ui::scale::current().interface;
        let height = f32::from(u16::try_from(settings.int(keys::TERMINAL_LINE_HEIGHT)).unwrap_or(120));
        let text = window.text_system();
        let id = text.resolve_font(&font);
        let cell_w = text
            .advance(id, px(size), 'm')
            .map_or(size * 0.6, |s| f32::from(s.width));
        Self {
            font,
            size: px(size),
            cell_w: cell_w.max(1.0),
            line_h: (size * height / 100.0).round().max(1.0),
        }
    }
}

/// A number of cells as pixels (grids stay under 1000 cells).
fn cells(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

/// A link under the pointer while Ctrl is held.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Link {
    Url(String),
    Path { path: String, line: u32, column: u32 },
}

/// The search bar.
struct SearchBar {
    field: Entity<SearchInput>,
    case: bool,
    regex: bool,
    search: Search,
    _subscriptions: Vec<Subscription>,
}

/// The history scrolled by pixels: the grid only knows whole lines.
#[derive(Clone, Copy, Debug, Default)]
struct Glide {
    /// Pixels shown of the line above the first one.
    part: f32,
    /// Pixels still to go through, up when positive.
    rest: f32,
    /// The last step.
    at: Option<std::time::Instant>,
}

impl Glide {
    /// The way to go now, a part of what is left.
    fn step(&mut self, now: std::time::Instant) -> f32 {
        let since = self
            .at
            .replace(now)
            .map_or(1.0 / 60.0, |at| now.saturating_duration_since(at).as_secs_f32());
        let way = self.rest * (1.0 - (-since / GLIDE).exp());
        // The end is reached at once, not after ever smaller steps.
        let way = if (self.rest - way).abs() < 1.0 {
            self.rest
        } else {
            way
        };
        self.rest -= way;
        way
    }

    /// Goes `way` pixels up: the whole lines to scroll by.
    fn advance(&mut self, way: f32, line_h: f32) -> i32 {
        let total = self.part + way;
        // Rounding errors do not leave a line shifted by a hair.
        let lines = ((total + 0.01) / line_h).floor();
        self.part = (total - lines * line_h).max(0.0);
        if self.part < 0.05 {
            self.part = 0.0;
        }
        #[allow(clippy::cast_possible_truncation, reason = "a few lines per frame")]
        let lines = lines as i32;
        lines
    }

    fn stop(&mut self) {
        *self = Self::default();
    }
}

/// One terminal.
pub struct TerminalView {
    session: Arc<Session>,
    services: Arc<Services>,
    focus: FocusHandle,
    metrics: Option<Metrics>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    size: TermSize,
    selecting: bool,
    link: Option<(usize, std::ops::Range<usize>, Link)>,
    scroll_rest: f32,
    glide: Glide,
    /// It had the focus at the last draw: only then does the cursor blink.
    focused: bool,
    search: Option<SearchBar>,
    blink_on: bool,
    confirm: Option<Entity<ConfirmDialog>>,
    explaining: Option<(Entity<ExplainDialog>, Subscription)>,
    /// Key latency, measured only when asked (`latency::enabled`).
    latency: Option<super::latency::Latency>,
    _tasks: Vec<Task<()>>,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for TerminalView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalView")
            .field("session", &self.session.id)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalView {
    /// The view of `session`.
    pub fn new(session: Arc<Session>, services: Arc<Services>, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        super::register_focus(&focus, cx);
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        // The test scheduler of GPUI refuses wakes from other threads: tests
        // read the grid themselves.
        if !cfg!(test) {
            session.set_waker(Some(Arc::new(move || {
                let _ = tx.unbounded_send(());
            })));
        }
        let wake = cx.spawn(async move |this, cx| {
            let (mut last, mut close) = (std::time::Instant::now(), 0);
            while rx.next().await.is_some() {
                close = if last.elapsed() < PACE * 4 { close + 1 } else { 0 };
                if close > BURST {
                    cx.background_executor().timer(PACE).await;
                }
                last = std::time::Instant::now();
                while rx.try_recv().is_ok() {}
                if this
                    .update(cx, |this, cx| {
                        if let Some(l) = &mut this.latency {
                            l.output();
                        }
                        cx.emit(TerminalEvent::Changed);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
        });
        let blink = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                if this
                    .update(cx, |this, cx| {
                        this.blink_on = !this.blink_on;
                        if this.focused && this.blinks(cx) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
        });
        observe_events(
            cx,
            &[nexora_core::events::SETTINGS_CHANGED],
            |this: &mut Self, _, cx| {
                // Measured again at the next draw.
                this.metrics = None;
                cx.notify();
            },
        );
        Self {
            size: TermSize { cols: 0, rows: 0 },
            session,
            services,
            focus,
            metrics: None,
            bounds: Rc::new(Cell::new(None)),
            selecting: false,
            link: None,
            scroll_rest: 0.0,
            glide: Glide::default(),
            focused: false,
            search: None,
            blink_on: true,
            confirm: None,
            explaining: None,
            latency: super::latency::enabled().then(super::latency::Latency::default),
            _tasks: vec![wake, blink],
            subscriptions: Vec::new(),
        }
    }

    /// The session shown.
    #[must_use]
    pub fn session(&self) -> &Arc<Session> {
        &self.session
    }

    fn blinks(&self, cx: &App) -> bool {
        self.services.settings.bool(keys::TERMINAL_CURSOR_BLINK)
            && !cx.try_global::<Theme>().is_some_and(|t| t.reduce_motion)
    }

    fn metrics(&mut self, window: &Window) -> Metrics {
        if self.metrics.is_none() {
            self.metrics = Some(Metrics::read(&self.services, window));
        }
        self.metrics
            .clone()
            .unwrap_or_else(|| Metrics::read(&self.services, window))
    }

    /// Follows the size of the element: called after layout.
    fn fit(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(m) = &self.metrics else {
            return;
        };
        let cols = (f32::from(bounds.size.width) / m.cell_w).floor();
        let rows = (f32::from(bounds.size.height) / m.line_h).floor();
        let clamp = |v: f32| {
            // Truncation is intended: whole cells only.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped before"
            )]
            let v = v.clamp(2.0, f32::from(nexora_platform::pty::MAX_SIZE)) as u16;
            v
        };
        let size = TermSize {
            cols: clamp(cols),
            rows: clamp(rows),
        };
        if size != self.size {
            self.size = size;
            if let Err(e) = self.session.resize(size) {
                tracing::debug!(error = %e, "terminal resize");
            }
            cx.notify();
        }
    }

    /// The cell under a window position, and the side of the cell.
    fn cell_at(&self, position: PxPoint<Pixels>) -> Option<(usize, usize, Side)> {
        let bounds = self.bounds.get()?;
        let m = self.metrics.as_ref()?;
        let x = (f32::from(position.x) - f32::from(bounds.origin.x)).max(0.0);
        let y = (f32::from(position.y) - f32::from(bounds.origin.y) - self.glide.part).max(0.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "non-negative, clamped"
        )]
        let (col, row) = ((x / m.cell_w) as usize, (y / m.line_h) as usize);
        let col = col.min(usize::from(self.size.cols).saturating_sub(1));
        let row = row.min(usize::from(self.size.rows).saturating_sub(1));
        let side = if x - cells(col) * m.cell_w < m.cell_w / 2.0 {
            Side::Left
        } else {
            Side::Right
        };
        Some((row, col, side))
    }

    /// Goes on with the scrolling begun, until it is over.
    fn glide(&mut self, line_h: f32, window: &Window) {
        if self.glide.rest == 0.0 {
            self.glide.at = None;
            return;
        }
        let way = self.glide.step(std::time::Instant::now());
        self.scroll_by(way, line_h);
        if self.glide.rest != 0.0 {
            window.request_animation_frame();
        }
    }

    /// Scrolls the history by pixels, up when positive; stops at its ends.
    fn scroll_by(&mut self, way: f32, line_h: f32) {
        let lines = self.glide.advance(way, line_h);
        let mut term = self.session.term().lock();
        let before = term.grid().display_offset();
        term.scroll_display(Scroll::Delta(lines));
        let offset = term.grid().display_offset();
        let moved = i32::try_from(offset).unwrap_or(0) - i32::try_from(before).unwrap_or(0);
        let at_top = offset >= term.grid().history_size() && self.glide.part > 0.0;
        if moved != lines || at_top {
            self.glide.stop();
        }
    }

    fn write(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.glide.stop();
        {
            let mut term = self.session.term().lock();
            term.scroll_display(Scroll::Bottom);
            term.selection = None;
        }
        self.blink_on = true;
        if let Some(l) = &mut self.latency {
            l.key(std::time::Instant::now());
        }
        if let Err(e) = self.session.write(bytes) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = k.modifiers;
        let selection = self.session.term().lock().selection.is_some();
        let handled = match k.key.as_str() {
            "c" if m.control && (m.shift || selection) && !m.alt => {
                self.copy(cx);
                true
            }
            "v" if m.control && !m.alt => {
                self.paste(window, cx);
                true
            }
            "insert" if m.shift && !m.control => {
                self.paste(window, cx);
                true
            }
            "f" if m.control && !m.alt => {
                self.open_search(window, cx);
                true
            }
            "enter" if m.shift && !m.control && !m.alt => {
                let mode = *self.session.term().lock().mode();
                self.write(&input::new_line(mode), cx);
                true
            }
            // A full-screen program keeps its own history: the page keys are
            // then for it.
            "pageup" | "pagedown"
                if m.shift
                    && !m.control
                    && self.session.term().lock().mode().contains(TermMode::ALT_SCREEN) =>
            {
                let page: &[u8] = if k.key == "pageup" { b"\x1b[5~" } else { b"\x1b[6~" };
                self.write(page, cx);
                true
            }
            "pageup" | "pagedown" if m.shift && !m.control => {
                let page = i32::from(self.size.rows.max(2)) - 1;
                let delta = if k.key == "pageup" { page } else { -page };
                self.glide.stop();
                self.session.term().lock().scroll_display(Scroll::Delta(delta));
                cx.notify();
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
            return;
        }
        let app_cursor = self.session.term().lock().mode().contains(TermMode::APP_CURSOR);
        if let Some(bytes) = input::bytes(k, app_cursor) {
            self.write(&bytes, cx);
            cx.stop_propagation();
        }
    }

    /// Its selection is the one a command reads.
    fn offer_selection(&self, cx: &mut Context<Self>) {
        let session = Arc::downgrade(&self.session);
        nexora_ui::selection::used(
            move |_| {
                let text = session.upgrade()?.term().lock().selection_to_string()?;
                Some(nexora_ui::selection::Selected {
                    text,
                    language: String::new(),
                })
            },
            cx,
        );
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let text = {
            let mut term = self.session.term().lock();
            let text = term.selection_to_string();
            term.selection = None;
            text
        };
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        cx.notify();
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let lines = text.trim_end_matches(['\r', '\n']).lines().count();
        if lines > 1 && self.services.settings.bool(keys::TERMINAL_WARN_PASTE) {
            let mut spec = Confirmation::new(
                msg!("terminal-paste-title", count = lines),
                msg!("terminal-paste-confirm"),
            );
            spec.description = Some(msg!("terminal-paste-description").into());
            spec.danger = false;
            spec.consequences = text
                .lines()
                .take(5)
                .map(|l| Text::data(l.chars().take(120).collect::<String>()))
                .collect();
            let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
            self.subscriptions.push(cx.subscribe_in(
                &dialog,
                window,
                move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                    this.confirm = None;
                    if *outcome == ConfirmOutcome::Confirmed {
                        this.send_paste(&text, cx);
                    }
                    window.focus(&this.focus, cx);
                    cx.notify();
                },
            ));
            self.confirm = Some(dialog);
            cx.notify();
            return;
        }
        self.send_paste(&text, cx);
    }

    /// Asks the assistant about the selection or the last command; what is
    /// sent is shown first.
    pub(super) fn explain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let assistant = self.services.assistant.clone();
        let read = move || Ok(session.in_question());
        let dialog = cx.new(|cx| ExplainDialog::new(assistant, Topic::Output, read, window, cx));
        let closed = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.explaining = None;
            window.focus(&this.focus, cx);
            cx.notify();
        });
        self.explaining = Some((dialog, closed));
        cx.notify();
    }

    fn send_paste(&mut self, text: &str, cx: &mut Context<Self>) {
        let bracketed = self
            .session
            .term()
            .lock()
            .mode()
            .contains(TermMode::BRACKETED_PASTE);
        self.write(&input::paste(text, bracketed), cx);
    }

    /// Opens the search bar (Ctrl+F), or puts the focus back in it.
    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &self.search {
            let focus = bar.field.read(cx).input().focus_handle(cx);
            window.focus(&focus, cx);
            return;
        }
        let field = cx.new(|cx| {
            SearchInput::new(
                msg!("terminal-search-label"),
                msg!("terminal-search-placeholder"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&field, |this: &mut Self, _, _: &Changed, cx| {
                this.refresh_search(cx);
            }),
            cx.subscribe(&field, |this: &mut Self, _, _: &Submitted, cx| {
                this.step_search(false, cx);
            }),
        ];
        let focus = field.read(cx).input().focus_handle(cx);
        self.search = Some(SearchBar {
            field,
            case: false,
            regex: false,
            search: Search::default(),
            _subscriptions: subscriptions,
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = &mut self.search else {
            return;
        };
        let query = bar.field.read(cx).text(cx).to_string();
        bar.search.set(&query, bar.case, bar.regex);
        self.step_search(false, cx);
    }

    fn step_search(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(bar) = &mut self.search {
            let mut term = self.session.term().lock();
            bar.search.step(&mut term, forward);
        }
        cx.notify();
    }

    fn toggle_search_option(&mut self, regex: bool, cx: &mut Context<Self>) {
        if let Some(bar) = &mut self.search {
            if regex {
                bar.regex = !bar.regex;
            } else {
                bar.case = !bar.case;
            }
        }
        self.refresh_search(cx);
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.offer_selection(cx);
        let Some((row, col, side)) = self.cell_at(event.position) else {
            return;
        };
        if event.modifiers.control
            && let Some((_, _, link)) = self.link.clone()
        {
            self.open_link(link, window, cx);
            return;
        }
        let mut term = self.session.term().lock();
        let point = grid::point(row, col, term.grid().display_offset());
        let kind = match event.click_count {
            2 => SelectionType::Semantic,
            3.. => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        if event.modifiers.shift
            && let Some(selection) = term.selection.as_mut()
        {
            selection.update(point, side);
        } else {
            term.selection = Some(Selection::new(kind, point, side));
        }
        drop(term);
        self.selecting = true;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((row, col, side)) = self.cell_at(event.position) else {
            return;
        };
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let mut term = self.session.term().lock();
            let point = grid::point(row, col, term.grid().display_offset());
            if let Some(selection) = term.selection.as_mut() {
                selection.update(point, side);
            }
            drop(term);
            cx.notify();
            return;
        }
        self.hover(row, col, event.modifiers.control, cx);
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        self.selecting = false;
        if self.services.settings.bool(keys::TERMINAL_COPY_ON_SELECT)
            && let Some(text) = self
                .session
                .term()
                .lock()
                .selection_to_string()
                .filter(|t| !t.is_empty())
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn on_right_click(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let mode = self.services.settings.string(keys::TERMINAL_RIGHT_CLICK);
        let selection = self.session.term().lock().selection.is_some();
        match mode.as_str() {
            "copyPaste" if selection => self.copy(cx),
            "copyPaste" | "paste" => self.paste(window, cx),
            _ => {}
        }
        cx.stop_propagation();
    }

    fn on_modifiers(&mut self, event: &ModifiersChangedEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !event.modifiers.control {
            if self.link.take().is_some() {
                cx.notify();
            }
            return;
        }
        if let Some((row, col, _)) = self.cell_at(window.mouse_position()) {
            self.hover(row, col, true, cx);
        }
    }

    /// Finds the link under the pointer while Ctrl is held.
    fn hover(&mut self, row: usize, col: usize, ctrl: bool, cx: &mut Context<Self>) {
        let found = ctrl.then(|| self.link_at(row, col)).flatten();
        if found != self.link {
            self.link = found;
            cx.notify();
        }
    }

    fn link_at(&self, row: usize, col: usize) -> Option<(usize, std::ops::Range<usize>, Link)> {
        let colours = Colours::new(&nexora_ui::theme::DARK, nexora_ui::theme::Rgb(0));
        let line = {
            let term = self.session.term().lock();
            let frame = grid::frame(&term, &colours, &nexora_ui::fonts::mono(), &Marks::default());
            frame.rows.into_iter().nth(row)?
        };
        let cols = |start: usize, end: usize| line.column_at(start)..line.column_at(end);
        for (start, end, url) in find_urls(&line.text) {
            let range = cols(start, end);
            if range.contains(&col) {
                return Some((row, range, Link::Url(url)));
            }
        }
        find_paths(&line.text).into_iter().find_map(|p| {
            let range = cols(p.start, p.end);
            range.contains(&col).then_some((
                row,
                range,
                Link::Path {
                    path: p.path,
                    line: p.line,
                    column: p.column,
                },
            ))
        })
    }

    fn open_link(&mut self, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        match link {
            Link::Url(url) => cx.open_url(&url),
            Link::Path { path, line, column } => {
                let services = self.services.clone();
                let id = self.session.id.clone();
                let task = cx.background_spawn(async move { open_path(&services, &id, &path, line, column) });
                cx.spawn_in(window, async move |_, cx| {
                    let result = task.await;
                    let _ = cx.update(|window, cx| match result {
                        Ok(Some((project, file))) => {
                            let at = (line > 0).then(|| (line as usize, column.max(1) as usize));
                            crate::shell::open_in_files(&project, file, at, window, cx);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                        }
                    });
                })
                .detach();
            }
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let Some(m) = &self.metrics else {
            return;
        };
        // A program that asked for the mouse (vim, less…) keeps its own
        // history: it receives the notches of the wheel.
        let mode = *self.session.term().lock().mode();
        if mode.intersects(TermMode::MOUSE_MODE) {
            let lines = match event.delta {
                ScrollDelta::Lines(p) => p.y * NOTCH,
                ScrollDelta::Pixels(p) => f32::from(p.y) / m.line_h,
            } + self.scroll_rest;
            let whole = (lines / NOTCH).trunc();
            self.scroll_rest = lines - whole * NOTCH;
            #[allow(clippy::cast_possible_truncation, reason = "a few lines per event")]
            let delta = whole as i32;
            if delta != 0
                && let Some((row, col, _)) = self.cell_at(event.position)
                && let Some(bytes) = input::wheel(mode, delta, row, col)
                && let Err(e) = self.session.write(&bytes)
            {
                tracing::debug!(error = %e, "wheel not sent to the program");
            }
            return;
        }
        // The wheel only ever scrolls the history kept by the terminal: it never
        // sends arrow keys to the shell, which would recall earlier commands.
        let line_h = m.line_h;
        match event.delta {
            // A notch jumps by lines: the view glides there.
            ScrollDelta::Lines(p) => {
                let way = p.y * NOTCH * line_h;
                if cx.global::<Theme>().reduce_motion {
                    self.scroll_by(way, line_h);
                } else {
                    // The other way: what was left is forgotten.
                    if self.glide.rest * way < 0.0 {
                        self.glide.rest = 0.0;
                    }
                    self.glide.rest += way;
                }
            }
            // A touchpad already gives small steps.
            ScrollDelta::Pixels(p) => self.scroll_by(f32::from(p.y), line_h),
        }
        cx.notify();
    }

    /// The scrollbar over the lines kept by the terminal, in its right margin.
    fn scrollbar(&self, history: usize, offset: usize, line_h: f32) -> Option<impl IntoElement + use<>> {
        let viewport = self.bounds.get()?;
        #[allow(clippy::cast_precision_loss, reason = "a number of lines")]
        let pixels = |lines: usize| px(lines as f32 * line_h);
        let session = self.session.clone();
        let lines = Lines {
            viewport,
            offset: pixels(history.saturating_sub(offset)),
            max: pixels(history),
            scroll_to: Rc::new(move |from_start| {
                let mut term = session.term().lock();
                #[allow(clippy::cast_possible_truncation, reason = "a number of lines")]
                let start = (f32::from(from_start) / line_h).round() as i32;
                let count = |lines: usize| i32::try_from(lines).unwrap_or(i32::MAX);
                let now = count(term.grid().history_size()) - count(term.grid().display_offset());
                term.scroll_display(Scroll::Delta(now - start));
            }),
        };
        Some(
            div()
                .absolute()
                .top(px(PADDING))
                .right_0()
                .w(px(10.0))
                .h(viewport.size.height)
                .child(Scrollbar::vertical(
                    "terminal-scrollbar",
                    ScrollSource::Lines(lines),
                )),
        )
    }

    fn search_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let bar = self.search.as_ref()?;
        let status = if bar.search.invalid || bar.search.none {
            Some(t(&msg!("terminal-search-none"), cx))
        } else {
            None
        };
        let this = cx.entity().downgrade();
        let button = |id: &'static str,
                      icon: IconName,
                      label: Msg,
                      pressed: Option<bool>,
                      action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .when_some(pressed, IconButton::pressed)
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| action(this, window, cx));
                })
        };
        Some(
            div()
                .absolute()
                .top(px(4.0))
                .right(px(12.0))
                .flex()
                .items_center()
                .gap(px(2.0))
                .p(px(4.0))
                .rounded(px(6.0))
                .bg(theme.palette.bg_elevated)
                .border_1()
                .border_color(theme.palette.border)
                .shadow_md()
                .child(div().w(px(200.0)).child(bar.field.clone()))
                .when_some(status, |d, s| {
                    d.child(div().px(px(4.0)).text_color(theme.palette.text_muted).child(s))
                })
                .child(button(
                    "search-case",
                    IconName::CaseSensitive,
                    msg!("terminal-search-case"),
                    Some(bar.case),
                    |this, _, cx| this.toggle_search_option(false, cx),
                ))
                .child(button(
                    "search-regex",
                    IconName::Regex,
                    msg!("terminal-search-regex"),
                    Some(bar.regex),
                    |this, _, cx| this.toggle_search_option(true, cx),
                ))
                .child(button(
                    "search-previous",
                    IconName::ChevronUp,
                    msg!("terminal-search-previous"),
                    None,
                    |this, _, cx| this.step_search(false, cx),
                ))
                .child(button(
                    "search-next",
                    IconName::ChevronDown,
                    msg!("terminal-search-next"),
                    None,
                    |this, _, cx| this.step_search(true, cx),
                ))
                .child(button(
                    "search-close",
                    IconName::X,
                    msg!("terminal-search-close"),
                    None,
                    Self::close_search,
                )),
        )
    }

    /// The lines of text, shifted by the part of a line scrolled.
    fn rows(&self, frame: &Frame, line_h: f32) -> impl IntoElement + use<> {
        let first = self.glide.part - frame.above.as_ref().map_or(0.0, |_| line_h);
        let rows = frame.above.iter().chain(&frame.rows).map(|row| {
            let (text, runs) = grid::styled(row);
            div()
                .h(px(line_h))
                .whitespace_nowrap()
                .child(StyledText::new(text).with_runs(runs))
        });
        div().absolute().top(px(first)).left_0().w_full().children(rows)
    }

    fn cursor(
        &self,
        frame: &Frame,
        m: &Metrics,
        focused: bool,
        theme: &Theme,
        cx: &App,
    ) -> Option<gpui::Div> {
        let cursor = frame.cursor?;
        if focused && self.blinks(cx) && !self.blink_on {
            return None;
        }
        let shape = frame.shape.unwrap_or_else(|| {
            match self
                .services
                .settings
                .string(keys::TERMINAL_CURSOR_STYLE)
                .as_str()
            {
                "bar" => CursorShape::Beam,
                "underline" => CursorShape::Underline,
                _ => CursorShape::Block,
            }
        });
        let colour: gpui::Hsla = theme.accent.color.into();
        let width = m.cell_w * if cursor.wide { 2.0 } else { 1.0 };
        let x = cells(cursor.col) * m.cell_w;
        let y = cells(cursor.row) * m.line_h + self.glide.part;
        let base = div().absolute().left(px(x)).top(px(y));
        Some(match shape {
            _ if !focused => base.w(px(width)).h(px(m.line_h)).border_1().border_color(colour),
            CursorShape::Beam => base.w(px(2.0)).h(px(m.line_h)).bg(colour),
            CursorShape::Underline => base
                .top(px(y + m.line_h - 2.0))
                .w(px(width))
                .h(px(2.0))
                .bg(colour),
            _ => base
                .w(px(width))
                .h(px(m.line_h))
                .bg(gpui::Hsla { a: 0.6, ..colour }),
        })
    }

    /// The visible part of the grid, with the search matches and the link.
    fn read_frame(&mut self, colours: &Colours, font: &Font) -> Frame {
        let link = self.link.as_ref().map(|(row, cols, _)| (*row, cols.clone()));
        let term = self.session.term().lock();
        let (matches, current) = match &mut self.search {
            Some(bar) => (bar.search.visible(&term), bar.search.current.clone()),
            None => (Vec::new(), None),
        };
        let marks = Marks {
            matches: &matches,
            current: current.as_ref(),
            link,
            above: self.glide.part > 0.0,
        };
        grid::frame(&term, colours, font, &marks)
    }

    /// The text announced for the terminal: its title and, once ended, its
    /// exit code.
    fn label(&self, cx: &App) -> String {
        // The name of its tab, not a shell's path set as console title.
        let title = super::area::tab_title(&self.session, cx);
        t(&msg!("terminal-paneLabel", title = title), cx).to_string()
    }
}

/// A command and how it went, in a line.
pub(super) fn command_text(command: &RunCommand, cx: &App) -> Text {
    let name = command.text.clone();
    let Some(ms) = command.duration() else {
        return msg!("terminal-history-running", command = name).into();
    };
    #[allow(clippy::cast_precision_loss, reason = "milliseconds, rounded when shown")]
    let time = nexora_i18n::format::duration(ms as f64, nexora_ui::i18n::language(cx));
    match command.exit {
        Some(code) if code != 0 => msg!(
            "terminal-history-failed",
            command = name,
            code = code,
            time = time
        )
        .into(),
        _ => msg!("terminal-history-done", command = name, time = time).into(),
    }
}

impl TerminalView {
    /// Shows the command before, or after, the first line.
    pub fn step_command(&mut self, back: bool, cx: &mut Context<Self>) {
        self.glide.stop();
        if self.session.step_command(back) {
            cx.notify();
        }
    }

    /// Shows a command by its number.
    pub fn show_command(&mut self, id: u32, cx: &mut Context<Self>) {
        self.glide.stop();
        if self.session.show_command(id) {
            cx.notify();
        }
    }

    /// Beside each command run: a dot, or a cross when it failed.
    fn command_marks(&self, frame: &Frame, line_h: f32, theme: &Theme, cx: &App) -> Vec<AnyElement> {
        let palette = theme.palette;
        let mark = |(row, id): &(usize, u32)| {
            let command = self.session.command(*id)?;
            let failed = command.exit.is_some_and(|c| c != 0);
            let sign = if failed {
                Icon::new(IconName::X)
                    .size(IconSize::Xs)
                    .color(palette.danger)
                    .into_any_element()
            } else {
                let colour = if command.ended.is_some() {
                    palette.success
                } else {
                    palette.text_faint
                };
                div().size(px(6.0)).rounded_full().bg(colour).into_any_element()
            };
            Some(
                div()
                    .id(("terminal-command", *id))
                    .absolute()
                    .left(px(2.0))
                    .top(px(PADDING + cells(*row) * line_h + self.glide.part))
                    .w(px(MARKS + 2.0))
                    .h(px(line_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_default()
                    .tooltip(nexora_widgets::tooltip::tooltip(command_text(&command, cx), None))
                    .child(sign)
                    .into_any_element(),
            )
        };
        frame.commands.iter().filter_map(mark).collect()
    }
}

/// Opens a path printed in a terminal: a folder in the file explorer, a
/// file in the editor (at its line). The file of a project opens in NEXORA
/// when it is the editor chosen, or when no other is installed (`Some`:
/// the project and the path in it); the explorer shows the others then.
fn open_path(
    services: &Services,
    session: &str,
    path: &str,
    line: u32,
    column: u32,
) -> Result<Option<(String, String)>, AppError> {
    let target = services.terminals.resolve_path(session, path)?;
    if target.is_dir {
        return nexora_platform::shell::reveal(&target.path).map(|()| None);
    }
    let integrated = services
        .settings
        .string(nexora_settings::definitions::EDITOR_DEFAULT)
        == crate::projects::INTEGRATED_EDITOR;
    if integrated && let Some(found) = services.files.locate(&target.path) {
        return Ok(Some(found));
    }
    match services
        .projects
        .open_file(&target.folder, &target.path, line, column)
    {
        Err(e) if e.code() == ErrorCode::EditorNotFound => match services.files.locate(&target.path) {
            Some(found) => Ok(Some(found)),
            None => nexora_platform::shell::reveal(&target.path).map(|()| None),
        },
        other => other.map(|()| None),
    }
}

impl TerminalView {
    /// Records, once the frame is shown, the latency of a key whose output
    /// it draws (measurement mode only).
    fn measure_frame(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self
            .latency
            .as_ref()
            .is_some_and(super::latency::Latency::pending)
        {
            return;
        }
        let this = cx.entity().downgrade();
        window.on_next_frame(move |_, cx| {
            let now = std::time::Instant::now();
            let _ = this.update(cx, |v, _| {
                if let Some(s) = v.latency.as_mut().and_then(|l| l.shown(now)) {
                    super::latency::report(&v.session.id, s);
                }
            });
        });
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let m = self.metrics(window);
        self.session.drawn(window.is_window_active());
        self.measure_frame(window, cx);
        self.glide(m.line_h, window);
        self.focused = self.focus.is_focused(window) && window.is_window_active();
        let colours = Colours::new(theme.palette, theme.accent.color);
        let frame = self.read_frame(&colours, &m.font);
        let focused =
            self.focus.contains_focused(window, cx) && self.confirm.is_none() && self.explaining.is_none();
        let cursor = self.cursor(&frame, &m, self.focus.is_focused(window), &theme, cx);
        let exited = self.session.exit_code();
        let label = self.label(cx);
        let bounds = self.bounds.clone();
        let this = cx.entity().downgrade();
        let line_h = m.line_h;
        let rows = self.rows(&frame, line_h);
        let search = self.search_bar(&theme, cx);
        let commands = self.command_marks(&frame, line_h, &theme, cx);
        let scrollbar = self.scrollbar(frame.history, frame.display_offset, line_h);
        div()
            .id(gpui::ElementId::Name(
                format!("terminal-{}", self.session.id).into(),
            ))
            .accessible(Role::Terminal, label)
            .key_context("Terminal")
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_key_down(cx.listener(Self::on_key))
            .on_modifiers_changed(cx.listener(Self::on_modifiers))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_right_click))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .when(self.link.is_some(), Styled::cursor_pointer)
            .when(self.link.is_none(), Styled::cursor_text)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(colours.background())
            .border_1()
            .border_color(if focused {
                theme.focus_ring()
            } else {
                theme.palette.bg.alpha(1.0)
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .m(px(PADDING))
                    .when(self.session.tells(), |d| d.ml(px(PADDING + MARKS)))
                    .overflow_hidden()
                    .font(m.font.clone())
                    .text_size(m.size)
                    .line_height(px(line_h))
                    .text_color(theme.palette.text)
                    .child(
                        canvas(
                            move |b, _, cx| {
                                if bounds.get() != Some(b) {
                                    bounds.set(Some(b));
                                    cx.defer(move |cx| {
                                        let _ = this.update(cx, |this, cx| this.fit(b, cx));
                                    });
                                }
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(rows)
                    .when_some(cursor, ParentElement::child),
            )
            .children(commands)
            .when_some(scrollbar, ParentElement::child)
            .when_some(exited, |d, code| {
                d.child(
                    div()
                        .px(px(PADDING + 2.0))
                        .py(px(4.0))
                        .border_t_1()
                        .border_color(theme.palette.border)
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("terminal-status-exited", code = code), cx)),
                )
            })
            .when_some(search, ParentElement::child)
            .when_some(self.confirm.clone(), ParentElement::child)
            .children(self.explaining.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_glides_by_whole_lines() {
        let mut glide = Glide {
            rest: 48.0,
            ..Glide::default()
        };
        let start = std::time::Instant::now();
        let (mut lines, mut frames) = (0, 0);
        while glide.rest != 0.0 {
            let way = glide.step(start + Duration::from_millis(16 * frames));
            lines += glide.advance(way, 16.0);
            assert!((0.0..16.0).contains(&glide.part));
            frames += 1;
        }
        assert_eq!((lines, glide.part), (3, 0.0));
        assert!((4..20).contains(&frames), "{frames} frames");
        // Down again, from the middle of a line.
        glide.advance(8.0, 16.0);
        assert_eq!(glide.advance(-8.0, 16.0), 0);
        assert_eq!(glide.advance(-16.0, 16.0), -1);
    }
}
