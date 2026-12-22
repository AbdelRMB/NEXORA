//! The drawing of the editor: only the lines in sight are laid out.

use std::ops::Range;

use gpui::{
    App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, ElementInputHandler, Entity,
    GlobalElementId, HighlightStyle, Hitbox, HitboxBehavior, Hsla, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ScrollEvent, ShapedLine, SharedString, Style,
    Window, fill, outline, point, relative, size,
};
use nexora_ui::scale::px;

use super::{BAR, Editor, GAP, LineMark, MARK, PAD, ScrollBar, Shown, shape_plain};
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
    area: Bounds<Pixels>,
    below: Vec<PaintQuad>,
    lines: Vec<(Point<Pixels>, ShapedLine)>,
    above: Vec<PaintQuad>,
    gutter: Vec<PaintQuad>,
    numbers: Vec<(Point<Pixels>, ShapedLine)>,
    bar: Vec<PaintQuad>,
}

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
        Frame {
            hitbox,
            text_hitbox,
            area: frame.area,
            below: frame.below,
            lines: frame.lines,
            above: frame.above,
            gutter: frame.gutter,
            numbers: frame.numbers,
            bar: frame.bar,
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
            for quad in frame.bar.drain(..) {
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
            }
        });
        let editor = self.editor.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && editor.read(cx).drag.is_some() {
                editor.update(cx, |editor, cx| editor.mouse_move(event, window, cx));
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
    below: Vec<PaintQuad>,
    lines: Vec<(Point<Pixels>, ShapedLine)>,
    above: Vec<PaintQuad>,
    gutter: Vec<PaintQuad>,
    numbers: Vec<(Point<Pixels>, ShapedLine)>,
    bar: Vec<PaintQuad>,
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
        #[allow(clippy::cast_precision_loss, reason = "line numbers")]
        let y = self.row * head.line as f32;
        let height = self.area.size.height;
        if y < self.scroll.y {
            self.scroll.y = y;
        } else if y + self.row > self.scroll.y + height {
            self.scroll.y = y + self.row - height;
        }
        let shown = Shown::new(self.doc.buffer().line(head.line), self.doc.indent.size);
        let x = shape_plain(&shown, window).x_for_index(shown.to_drawn(head.col));
        let margin = self.char_width * 4.0;
        let width = self.area.size.width - px(PAD) - px(BAR);
        if x < self.scroll.x + margin {
            self.scroll.x = (x - margin).max(Pixels::ZERO);
        } else if x > self.scroll.x + width - margin {
            self.scroll.x = x - width + margin;
        }
    }

    #[allow(clippy::too_many_lines, reason = "one pass over the lines in sight")]
    #[allow(clippy::cast_precision_loss, reason = "line numbers and digits")]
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
        let gutter_width = self.char_width * digits as f32 + px(GAP) * 2.0 + px(MARK);
        let area = Bounds::new(
            point(bounds.left() + gutter_width, bounds.top()),
            size(
                (bounds.size.width - gutter_width).max(Pixels::ZERO),
                bounds.size.height,
            ),
        );
        self.area = area;
        if self.reveal {
            self.reveal = false;
            self.scroll_to_main(window);
        }
        let content = row * count as f32;
        let height = area.size.height;
        let max_y = if content > height {
            content - height + height / 2.0
        } else {
            Pixels::ZERO
        };
        self.scroll.y = self.scroll.y.clamp(Pixels::ZERO, max_y);
        let max_x = (self.widest + px(PAD) + self.char_width * 4.0 - area.size.width).max(Pixels::ZERO);
        self.scroll.x = self.scroll.x.min(max_x.max(self.scroll.x.min(self.widest)));
        let first = super::line_at(self.scroll.y, row);
        let last = (super::line_at(self.scroll.y + height, row) + 2).min(count);
        if let Some(colours) = &mut self.colours
            && !colours.colour(self.doc.buffer().lines(), last)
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
            below: Vec::new(),
            lines: Vec::new(),
            above: Vec::new(),
            gutter: Vec::new(),
            numbers: Vec::new(),
            bar: Vec::new(),
        };
        let found = self.found.clone();
        let from = found.partition_point(|f| f.start.line < first);
        self.read_depths(last);
        let pairs: [Hsla; 3] = [p.ansi[3].into(), p.ansi[5].into(), p.ansi[4].into()];
        let mut widest = Pixels::ZERO;
        self.drawn.clear();
        for i in first..last {
            let top = area.top() + row * i as f32 - self.scroll.y;
            let shown = Shown::new(self.doc.buffer().line(i), tab);
            let line_tokens = self.colours.as_ref().and_then(|c| c.line(i));
            let mut tokens: Vec<(Range<usize>, HighlightStyle)> = line_tokens.map_or_else(Vec::new, |t| {
                t.iter().map(|(r, k)| (r.clone(), style_of(*k, &theme))).collect()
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
            let underline = self
                .marked
                .as_ref()
                .filter(|m| m.start.line == i)
                .map(|m| m.start.col..m.end.col);
            let runs = shown.runs(&font, text_color, &tokens, underline);
            let line = Self::shape(shown.text.clone(), &runs, window);
            let x_of = |col: usize| left + line.x_for_index(shown.to_drawn(col));
            widest = widest.max(line.width);
            let here = cursors.iter().any(|c| c.head.line == i);
            if here && !selecting {
                parts.below.push(fill(
                    Bounds::new(point(area.left(), top), size(area.size.width, row)),
                    p.text.alpha(0.05),
                ));
            }
            for c in &cursors {
                let r = c.range();
                if r.start == r.end || i < r.start.line || i > r.end.line {
                    continue;
                }
                let from = if i == r.start.line {
                    x_of(r.start.col)
                } else {
                    left
                };
                let to = if i == r.end.line {
                    x_of(r.end.col)
                } else {
                    left + line.width + self.char_width * 0.6
                };
                parts.below.push(fill(
                    Bounds::from_corners(point(from, top), point(to, top + row)),
                    theme.accent.color.alpha(0.30),
                ));
            }
            for (k, f) in found
                .iter()
                .enumerate()
                .skip(from)
                .take_while(|(_, f)| f.start.line <= i)
            {
                if f.start.line != i {
                    continue;
                }
                let current = self.current == Some(k);
                let place =
                    Bounds::from_corners(point(x_of(f.start.col), top), point(x_of(f.end.col), top + row));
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
                let text = self.doc.buffer().line(i);
                for (col, c) in text.char_indices() {
                    let (from, to) = (x_of(col), x_of(col + c.len_utf8()));
                    match c {
                        ' ' => parts.above.push(fill(
                            Bounds::new(
                                point((from + to) / 2.0 - px(1.0), top + row / 2.0 - px(1.0)),
                                size(px(2.0), px(2.0)),
                            ),
                            faint,
                        )),
                        '\t' => parts.above.push(fill(
                            Bounds::new(
                                point(from + px(2.0), top + row / 2.0),
                                size((to - from - px(4.0)).max(px(2.0)), px(1.0)),
                            ),
                            faint,
                        )),
                        _ => {}
                    }
                }
            }
            if let Some(to) = self.dropping().filter(|to| to.line == i) {
                parts.above.push(fill(
                    Bounds::new(point(x_of(to.col), top), size(px(2.0), row)),
                    Hsla::from(theme.accent.color),
                ));
            }
            if focused {
                for c in cursors.iter().filter(|c| c.head.line == i) {
                    parts.above.push(fill(
                        Bounds::new(point(x_of(c.head.col), top), size(px(2.0), row)),
                        text_color,
                    ));
                }
            }
            let number: SharedString = (i + 1).to_string().into();
            let color = if here { p.text } else { p.text_faint };
            let shaped = Self::shape(number.clone(), &plain(number.len(), color.into()), window);
            let right = bounds.left() + px(GAP) + self.char_width * digits as f32;
            parts.numbers.push((point(right - shaped.width, top), shaped));
            parts.lines.push((point(left, top), line.clone()));
            self.drawn.push((i, shown, line));
        }
        self.widest = widest;
        if focused && let Some((a, b)) = self.doc.matching_bracket() {
            for at in [a, b] {
                if let (Some(x), Some(end)) = (self.x_at(at), self.x_at(self.doc.buffer().after(at))) {
                    let top = area.top() + row * at.line as f32 - self.scroll.y;
                    parts.below.push(outline(
                        Bounds::from_corners(point(x, top), point(end.max(x + self.char_width), top + row)),
                        p.text_faint,
                        gpui::BorderStyle::Solid,
                    ));
                }
            }
        }
        let mark_x = bounds.left() + gutter_width - px(MARK) - px(5.0);
        for (range, mark) in self.marks.iter() {
            let top_of = |line: usize| area.top() + row * line as f32 - self.scroll.y;
            match mark {
                LineMark::Removed if (first..=last).contains(&range.start) => {
                    let top = top_of(range.start) - px(3.0);
                    parts.gutter.push(fill(
                        Bounds::new(point(mark_x - px(2.0), top), size(px(MARK + 4.0), px(6.0))),
                        Hsla::from(p.git_deleted),
                    ));
                }
                LineMark::Added | LineMark::Modified if range.start < last && range.end > first => {
                    let color: Hsla = if *mark == LineMark::Added {
                        p.git_added
                    } else {
                        p.git_modified
                    }
                    .into();
                    let top = top_of(range.start.max(first));
                    let bottom = top_of(range.end.min(last));
                    parts.gutter.push(fill(
                        Bounds::from_corners(point(mark_x, top), point(mark_x + px(MARK), bottom)),
                        color,
                    ));
                }
                _ => {}
            }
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
