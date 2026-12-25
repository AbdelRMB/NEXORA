//! The drawing of the editor: only the lines in sight are laid out.

use std::ops::Range;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent, ShapedLine, SharedString, Style,
    Window, fill, outline, point, relative, size,
};
use nexora_ui::scale::px;

use super::{BAR, Editor, FOLD, GAP, LineMark, MARK, PAD, ScrollBar, minimap, shape_plain};
use crate::code::style_of;
use crate::style::theme;

pub(super) struct EditorElement {
    editor: Entity<Editor>,
}

impl EditorElement {
    pub(super) fn new(editor: Entity<Editor>) -> Self {
        Self { editor }
    }
}

/// What a frame paints.
pub(super) struct Frame {
    hitbox: Hitbox,
    text_hitbox: Hitbox,
    note_hitbox: Option<Hitbox>,
    map: Vec<PaintQuad>,
    area: Bounds<Pixels>,
    below: Vec<PaintQuad>,
    lines: Vec<(Point<Pixels>, ShapedLine)>,
    above: Vec<PaintQuad>,
    gutter: Vec<PaintQuad>,
    numbers: Vec<(Point<Pixels>, ShapedLine)>,
    bar: Vec<PaintQuad>,
    waves: Vec<Wave>,
}

/// A wavy line: where it starts, its width and its colour.
type Wave = (Point<Pixels>, Pixels, Hsla);

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Frame;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let frame = self
            .editor
            .update(cx, |editor, cx| editor.frame(bounds, window, cx));
        let text_hitbox = window.insert_hitbox(frame.area, HitboxBehavior::Normal);
        let note_hitbox = frame
            .note
            .map(|note| window.insert_hitbox(note, HitboxBehavior::Normal));
        Frame {
            hitbox,
            text_hitbox,
            note_hitbox,
            map: frame.map,
            area: frame.area,
            below: frame.below,
            lines: frame.lines,
            above: frame.above,
            gutter: frame.gutter,
            numbers: frame.numbers,
            bar: frame.bar,
            waves: frame.waves,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut Self::RequestLayoutState,
        frame: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.editor.clone()), cx);
        window.set_cursor_style(CursorStyle::IBeam, &frame.text_hitbox);
        if let Some(note) = frame.note_hitbox.as_ref().filter(|_| window.modifiers().control) {
            window.set_cursor_style(CursorStyle::PointingHand, note);
        }
        self.listen(&frame.hitbox, window);
        window.with_content_mask(Some(gpui::ContentMask { bounds: frame.area }), |window| {
            for quad in frame.below.drain(..) {
                window.paint_quad(quad);
            }
            let row = self.editor.read(cx).row;
            for (at, line) in frame.lines.drain(..) {
                if let Err(e) = line.paint(at, row, gpui::TextAlign::Left, None, window, cx) {
                    tracing::warn!(error = %e, "editor line not painted");
                }
            }
            for (at, width, color) in frame.waves.drain(..) {
                let style = gpui::UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: true,
                };
                window.paint_underline(at, width, &style);
            }
            for quad in frame.above.drain(..) {
                window.paint_quad(quad);
            }
        });
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for quad in frame.gutter.drain(..) {
                window.paint_quad(quad);
            }
            let row = self.editor.read(cx).row;
            for (at, line) in frame.numbers.drain(..) {
                if let Err(e) = line.paint(at, row, gpui::TextAlign::Left, None, window, cx) {
                    tracing::warn!(error = %e, "editor line number not painted");
                }
            }
            for quad in frame.map.drain(..).chain(frame.bar.drain(..)) {
                window.paint_quad(quad);
            }
        });
    }
}

impl EditorElement {
    fn listen(&self, hitbox: &Hitbox, window: &mut Window) {
        let editor = self.editor.clone();
        let over = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && over.is_hovered(window)
            {
                editor.update(cx, |editor, cx| editor.mouse_down(event, window, cx));
                cx.stop_propagation();
            } else if phase == DispatchPhase::Bubble
                && event.button == MouseButton::Right
                && over.is_hovered(window)
            {
                editor.update(cx, |editor, cx| editor.menu_down(event, window, cx));
                cx.stop_propagation();
            }
        });
        let editor = self.editor.clone();
        let resting = hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            if editor.read(cx).drag.is_some() {
                editor.update(cx, |editor, cx| editor.mouse_move(event, window, cx));
            } else if resting.is_hovered(window) && event.pressed_button.is_none() {
                editor.update(cx, |editor, cx| editor.rest(event.position, window, cx));
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && editor.read(cx).drag.is_some() {
                editor.update(cx, |editor, cx| editor.mouse_up(event, window, cx));
            }
        });
        let editor = self.editor.clone();
        let over = hitbox.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && over.is_hovered(window) {
                editor.update(cx, |editor, cx| editor.on_scroll(event, cx));
            }
        });
    }
}

/// The parts of a frame, before the hitboxes.
pub(super) struct Parts {
    area: Bounds<Pixels>,
    /// Where the note after the line of the cursor is.
    note: Option<Bounds<Pixels>>,
    map: Vec<PaintQuad>,
    below: Vec<PaintQuad>,
    lines: Vec<(Point<Pixels>, ShapedLine)>,
    above: Vec<PaintQuad>,
    gutter: Vec<PaintQuad>,
    numbers: Vec<(Point<Pixels>, ShapedLine)>,
    bar: Vec<PaintQuad>,
    waves: Vec<Wave>,
}

impl Editor {
    fn shape(text: SharedString, runs: &[gpui::TextRun], window: &Window) -> ShapedLine {
        let style = window.text_style();
        window
            .text_system()
            .shape_line(text, style.font_size.to_pixels(window.rem_size()), runs, None)
    }

    /// Scrolls to the main cursor.
    fn scroll_to_main(&mut self, window: &Window) {
        let head = self.doc.main().head;
        #[allow(clippy::cast_precision_loss, reason = "row numbers")]
        let y = self.row * self.rows.row_of(head) as f32;
        let height = self.area.size.height;
        if y < self.scroll.y {
            self.scroll.y = y;
        } else if y + self.row > self.scroll.y + height {
            self.scroll.y = y + self.row - height;
        }
        if self.look.wrap {
            self.scroll.x = Pixels::ZERO;
            return;
        }
        let shown = self.shown_of(head.line, 0, self.doc.buffer().line(head.line).len());
        let x = shape_plain(&shown, window).x_for_index(shown.to_drawn(head.col));
        let margin = self.char_width * 4.0;
        let width = self.area.size.width - px(PAD) - px(BAR);
        if x < self.scroll.x + margin {
            self.scroll.x = (x - margin).max(Pixels::ZERO);
        } else if x > self.scroll.x + width - margin {
            self.scroll.x = x - width + margin;
        }
    }

    /// The tokens of line `i` in `from..to`, moved to the start of the
    /// piece, with the brackets coloured by depth.
    fn piece_tokens(
        &self,
        i: usize,
        from: usize,
        to: usize,
        theme: &nexora_ui::theme::Theme,
        pairs: &[Hsla; 3],
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let line_tokens = self.colours.as_ref().and_then(|c| c.line(i));
        let clip = |r: &Range<usize>| {
            let (a, b) = (r.start.max(from), r.end.min(to));
            (a < b).then(|| a - from..b - from)
        };
        let mut tokens: Vec<(Range<usize>, HighlightStyle)> = line_tokens.map_or_else(Vec::new, |t| {
            t.iter()
                .filter_map(|(r, k)| clip(r).map(|r| (r, style_of(*k, theme))))
                .collect()
        });
        // Pairs of brackets coloured by depth, once the depth is known.
        if let Some(&start) = self.depths.get(i) {
            let mut depth = start;
            let text = self.doc.buffer().line(i);
            for (at, opens) in super::brackets(text, line_tokens) {
                let level = if opens {
                    depth += 1;
                    depth - 1
                } else {
                    depth = depth.saturating_sub(1);
                    depth
                };
                if at < from || at >= to {
                    continue;
                }
                let at = at - from;
                if !tokens.iter().any(|(r, _)| r.contains(&at)) {
                    tokens.push((
                        at..at + 1,
                        HighlightStyle {
                            color: Some(pairs[level % pairs.len()]),
                            ..HighlightStyle::default()
                        },
                    ));
                }
            }
            tokens.sort_by_key(|(r, _)| r.start);
        }
        tokens
    }

    #[allow(clippy::too_many_lines, reason = "one pass over the rows in sight")]
    #[allow(clippy::cast_precision_loss, reason = "row numbers and digits")]
    fn frame(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::Context<Self>) -> Parts {
        let theme = theme(cx);
        let p = theme.palette;
        let style = window.text_style();
        let font = style.font();
        let text_color: Hsla = p.text.into();
        let row = px(self.look.row());
        self.row = row;
        self.view = bounds;
        let plain = |len: usize, color: Hsla| {
            vec![gpui::TextRun {
                len,
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }]
        };
        self.char_width = Self::shape("0".into(), &plain(1, text_color), window).width;
        let count = self.doc.buffer().len();
        let digits = count.to_string().len().max(3);
        let margin = self.placeholder.is_none();
        let gutter_width = if margin {
            self.char_width * digits as f32 + px(GAP) * 2.0 + px(MARK) + px(FOLD)
        } else {
            Pixels::ZERO
        };
        let mapped = self.look.minimap && margin && bounds.size.width >= px(minimap::ROOM);
        let map_width = if mapped { px(minimap::WIDTH) } else { Pixels::ZERO };
        let area = Bounds::new(
            point(bounds.left() + gutter_width, bounds.top()),
            size(
                (bounds.size.width - gutter_width - map_width).max(Pixels::ZERO),
                bounds.size.height,
            ),
        );
        self.area = area;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "columns in sight, not negative"
        )]
        let cols = self.look.wrap.then(|| {
            let room = area.size.width - px(PAD) - px(BAR) - self.char_width;
            ((room / self.char_width).floor().max(10.0)) as usize
        });
        if cols.is_some() {
            self.scroll.x = Pixels::ZERO;
        }
        self.layout_rows(cols);
        if self.reveal {
            self.reveal = false;
            self.scroll_to_main(window);
        }
        let total = self.rows.len();
        let content = row * total as f32;
        let height = area.size.height;
        let max_y = if content > height {
            content - height + height / 2.0
        } else {
            Pixels::ZERO
        };
        self.scroll.y = self.scroll.y.clamp(Pixels::ZERO, max_y);
        let max_x = (self.widest + px(PAD) + self.char_width * 4.0 - area.size.width).max(Pixels::ZERO);
        self.scroll.x = self.scroll.x.min(max_x.max(self.scroll.x.min(self.widest)));
        let first = super::line_at(self.scroll.y, row).min(total);
        let last = (super::line_at(self.scroll.y + height, row) + 2).min(total);
        let last_line = if last > first {
            (self.rows.get(last - 1).line + 1).min(count)
        } else {
            0
        };
        if let Some(colours) = &mut self.colours
            && !colours.colour(self.doc.buffer().lines(), last_line)
        {
            // The rest at the next frame.
            let editor = cx.entity();
            window.on_next_frame(move |_, cx| editor.update(cx, |_, cx| cx.notify()));
        }
        let focused = self.focus.is_focused(window);
        let cursors = self.doc.cursors().to_vec();
        let selecting = cursors.iter().any(nexora_editor::Cursor::has_selection);
        let left = area.left() + px(PAD) - self.scroll.x;
        let tab = self.doc.indent.size;
        let mut parts = Parts {
            area,
            note: None,
            map: Vec::new(),
            below: Vec::new(),
            lines: Vec::new(),
            above: Vec::new(),
            gutter: Vec::new(),
            numbers: Vec::new(),
            bar: Vec::new(),
            waves: Vec::new(),
        };
        let found = self.found.clone();
        self.read_depths(last_line);
        let pairs: [Hsla; 3] = [p.ansi[3].into(), p.ansi[5].into(), p.ansi[4].into()];
        let mut widest = Pixels::ZERO;
        self.drawn.clear();
        let numbers_right = bounds.left() + px(GAP) + self.char_width * digits as f32;
        for r in first..last {
            let piece = self.rows.get(r);
            let i = piece.line;
            let full = self.doc.buffer().line(i);
            let from = piece.from.min(full.len());
            let to = piece.to.min(full.len());
            let ends_line = to == full.len();
            let top = area.top() + row * r as f32 - self.scroll.y;
            let shown = self.shown_of(i, from, to);
            let tokens = self.piece_tokens(i, from, to, &theme, &pairs);
            let underline = self
                .marked
                .as_ref()
                .filter(|m| m.start.line == i && m.end.col > from && m.start.col < to.max(from + 1))
                .map(|m| m.start.col.max(from) - from..m.end.col.min(to) - from);
            let runs = shown.runs(&font, (text_color, p.text_faint.into()), &tokens, underline);
            let line = Self::shape(shown.text.clone(), &runs, window);
            let x_of = |col: usize| left + line.x_for_index(shown.to_drawn(col.clamp(from, to) - from));
            let holds = |col: usize| from <= col && (col < to || (col == to && ends_line));
            widest = widest.max(line.width);
            let here = cursors.iter().any(|c| c.head.line == i);
            if here && !selecting && margin {
                parts.below.push(fill(
                    Bounds::new(point(area.left(), top), size(area.size.width, row)),
                    p.text.alpha(0.05),
                ));
            }
            let (row_start, row_end) = (nexora_editor::Pos::new(i, from), nexora_editor::Pos::new(i, to));
            for c in &cursors {
                let range = c.range();
                if range.start == range.end || range.end < row_start || range.start > row_end {
                    continue;
                }
                if range.end == row_start && from > 0 {
                    continue;
                }
                let start = if range.start > row_start {
                    x_of(range.start.col)
                } else {
                    left
                };
                let end = if range.end < row_end || (range.end == row_end && !ends_line) {
                    x_of(range.end.col)
                } else {
                    left + line.width + self.char_width * 0.6
                };
                parts.below.push(fill(
                    Bounds::from_corners(point(start, top), point(end, top + row)),
                    theme.accent.color.alpha(0.30),
                ));
            }
            for (k, f) in found.iter().enumerate() {
                if f.start.line > i {
                    break;
                }
                if f.start.line != i || !holds(f.start.col) {
                    continue;
                }
                let current = self.current == Some(k);
                let end = if f.end.line == i {
                    x_of(f.end.col)
                } else {
                    left + line.width
                };
                let place = Bounds::from_corners(point(x_of(f.start.col), top), point(end, top + row));
                parts
                    .below
                    .push(fill(place, p.ansi[3].alpha(if current { 0.45 } else { 0.18 })));
                if current {
                    parts
                        .below
                        .push(outline(place, p.ansi[3], gpui::BorderStyle::Solid));
                }
            }
            if self.look.guides && tab > 0 {
                let indent = super::indent_of(&self.doc, i, tab);
                let mut level = tab;
                // A guide at the start of each full level.
                while level <= indent {
                    let x = left + self.char_width * (level - tab) as f32;
                    parts.below.push(fill(
                        Bounds::new(point(x, top), size(px(1.0), row)),
                        p.text.alpha(0.10),
                    ));
                    level += tab;
                }
            }
            if self.look.whitespace {
                let faint: Hsla = p.text.alpha(0.30).into();
                for (at, c) in full[from..to].char_indices() {
                    let col = from + at;
                    let (start, end) = (x_of(col), x_of(col + c.len_utf8()));
                    match c {
                        ' ' => parts.above.push(fill(
                            Bounds::new(
                                point((start + end) / 2.0 - px(1.0), top + row / 2.0 - px(1.0)),
                                size(px(2.0), px(2.0)),
                            ),
                            faint,
                        )),
                        '\t' => parts.above.push(fill(
                            Bounds::new(
                                point(start + px(2.0), top + row / 2.0),
                                size((end - start - px(4.0)).max(px(2.0)), px(1.0)),
                            ),
                            faint,
                        )),
                        _ => {}
                    }
                }
            }
            if let Some(to) = self.dropping().filter(|to| to.line == i && holds(to.col)) {
                parts.above.push(fill(
                    Bounds::new(point(x_of(to.col), top), size(px(2.0), row)),
                    Hsla::from(theme.accent.color),
                ));
            }
            if focused {
                for c in cursors.iter().filter(|c| c.head.line == i && holds(c.head.col)) {
                    parts.above.push(fill(
                        Bounds::new(point(x_of(c.head.col), top), size(px(2.0), row)),
                        text_color,
                    ));
                }
            }
            let waves = self.squiggles_of(i);
            for (range, level, pale) in &waves {
                let (start, end) = (range.start.max(from), range.end.min(to));
                if start >= end {
                    continue;
                }
                let (a, b) = (x_of(start), x_of(end));
                if *pale {
                    // Under a veil of the background.
                    parts.above.push(fill(
                        Bounds::from_corners(point(a, top), point(b, top + row)),
                        p.bg.alpha(0.45),
                    ));
                } else {
                    let under = top + row / 2.0 + px(self.look.size * 0.55);
                    parts.waves.push((point(a, under), b - a, level.color(&theme)));
                }
            }
            let folded = self.folded.contains(&i);
            if folded && ends_line {
                // What the fold hides, as a mark after the line.
                let dots = Self::shape("⋯".into(), &plain("⋯".len(), p.text_muted.into()), window);
                let x = left + line.width + self.char_width;
                parts.below.push(
                    fill(
                        Bounds::new(
                            point(x - px(3.0), top + px(2.0)),
                            size(dots.width + px(6.0), row - px(4.0)),
                        ),
                        p.text.alpha(0.10),
                    )
                    .corner_radii(px(3.0)),
                );
                parts.lines.push((point(x, top), dots));
            }
            if here
                && ends_line
                && !folded
                && !selecting
                && cursors.len() == 1
                && let Some(note) = &self.note
            {
                let color = note
                    .level
                    .map_or_else(|| p.text_faint.into(), |l| l.color(&theme));
                let shaped = Self::shape(note.text.clone(), &plain(note.text.len(), color), window);
                let at = point(left + line.width + self.char_width * 4.0, top);
                parts.note = Some(Bounds::new(at, size(shaped.width, row)));
                parts.lines.push((at, shaped));
            }
            if from == 0 && margin {
                let number: SharedString = (i + 1).to_string().into();
                let worst = waves
                    .iter()
                    .map(|(_, l, _)| *l)
                    .filter(|l| *l < super::Level::Info)
                    .min();
                let color: Hsla = match worst {
                    Some(level) => level.color(&theme),
                    None if here => p.text.into(),
                    None => p.text_faint.into(),
                };
                let shaped = Self::shape(number.clone(), &plain(number.len(), color), window);
                parts
                    .numbers
                    .push((point(numbers_right - shaped.width, top), shaped));
                if folded || super::opens_fold(&self.doc, i, tab) {
                    let arrow = if folded { "▸" } else { "▾" };
                    let color: Hsla = if folded {
                        p.text_muted.into()
                    } else {
                        p.text_faint.alpha(0.6).into()
                    };
                    let shaped = Self::shape(arrow.into(), &plain(arrow.len(), color), window);
                    let x = numbers_right + px(GAP) / 2.0 + (px(FOLD) - shaped.width) / 2.0;
                    parts.numbers.push((point(x, top), shaped));
                }
            }
            parts.lines.push((point(left, top), line.clone()));
            self.drawn.push((r, piece, shown, line));
        }
        if let Some(hint) = self.placeholder.as_ref().filter(|_| count == 1)
            && self.doc.buffer().line(0).is_empty()
        {
            let hint = crate::style::tr(hint, cx);
            let shaped = Self::shape(hint.clone(), &plain(hint.len(), p.text_faint.into()), window);
            parts.lines.push((point(left, area.top()), shaped));
        }
        self.widest = widest;
        if focused && let Some((a, b)) = self.doc.matching_bracket() {
            for at in [a, b] {
                if let (Some(x), Some(end)) = (self.x_at(at), self.x_at(self.doc.buffer().after(at))) {
                    let top = self.top_at(at);
                    parts.below.push(outline(
                        Bounds::from_corners(point(x, top), point(end.max(x + self.char_width), top + row)),
                        p.text_faint,
                        gpui::BorderStyle::Solid,
                    ));
                }
            }
        }
        let mark_x = bounds.left() + gutter_width - px(MARK) - px(5.0);
        let top_of_row = |r: usize| area.top() + row * r as f32 - self.scroll.y;
        for (range, mark) in self.marks.iter() {
            let start = self.rows.row_of_line(range.start);
            match mark {
                LineMark::Removed if (first..=last).contains(&start) => {
                    let top = top_of_row(start) - px(3.0);
                    parts.gutter.push(fill(
                        Bounds::new(point(mark_x - px(2.0), top), size(px(MARK + 4.0), px(6.0))),
                        Hsla::from(p.git_deleted),
                    ));
                }
                LineMark::Added | LineMark::Modified => {
                    let end = if range.end >= count {
                        total
                    } else {
                        self.rows.row_of_line(range.end)
                    }
                    .max(start + 1);
                    if start >= last || end <= first {
                        continue;
                    }
                    let color: Hsla = if *mark == LineMark::Added {
                        p.git_added
                    } else {
                        p.git_modified
                    }
                    .into();
                    let top = top_of_row(start.max(first));
                    let bottom = top_of_row(end.min(last));
                    parts.gutter.push(fill(
                        Bounds::from_corners(point(mark_x, top), point(mark_x + px(MARK), bottom)),
                        color,
                    ));
                }
                LineMark::Removed => {}
            }
        }
        self.note_at = parts.note;
        self.map = ScrollBar::default();
        if mapped {
            let left = bounds.right() - px(BAR) - map_width;
            let place = Bounds::from_corners(point(left, bounds.top()), bounds.bottom_right());
            parts.map = self.minimap(place, max_y, &theme);
        }
        self.bar = ScrollBar::default();
        if max_y > Pixels::ZERO {
            let track = bounds.size.height;
            let thumb = (track * (height / (content + height / 2.0)))
                .max(px(24.0))
                .min(track);
            let top = bounds.top() + (track - thumb) * (self.scroll.y / max_y);
            self.bar = ScrollBar {
                top: bounds.top(),
                track,
                thumb,
                max: max_y,
            };
            let hovered = self
                .drag
                .as_ref()
                .is_some_and(|d| matches!(d, super::Drag::Bar(_)));
            parts.bar.push(
                fill(
                    Bounds::new(
                        point(bounds.right() - px(BAR) + px(2.0), top),
                        size(px(BAR - 4.0), thumb),
                    ),
                    p.text.alpha(if hovered { 0.35 } else { 0.18 }),
                )
                .corner_radii(px(3.0)),
            );
        }
        parts
    }
}
