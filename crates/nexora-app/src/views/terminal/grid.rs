//! What the terminal view draws: the visible lines of the grid as coloured
//! text runs (theme colours, selection, search matches, hovered link) and
//! the cursor.

use std::ops::Range;

use gpui::{
    Font, FontStyle, FontWeight, Hsla, Rgba, SharedString, StrikethroughStyle, TextRun, UnderlineStyle, px,
};
use nexora_terminal::alacritty_terminal::grid::Dimensions;
use nexora_terminal::alacritty_terminal::index::{Column, Line, Point};
use nexora_terminal::alacritty_terminal::term::cell::Flags;
use nexora_terminal::alacritty_terminal::term::color::Colors;
use nexora_terminal::alacritty_terminal::term::{RenderableContent, Term, TermMode};
use nexora_terminal::alacritty_terminal::vte::ansi::{
    Color as AnsiColor, CursorShape, NamedColor, Rgb as AnsiRgb,
};
use nexora_terminal::session::{Listener, command_on};
use nexora_ui::theme::{Palette, Rgb};

/// One visible line.
#[derive(Clone, Debug, Default)]
pub struct Row {
    /// Its text (wide character spacers left out).
    pub text: String,
    /// Grid column of each character of `text`, in order.
    pub columns: Vec<usize>,
    /// Styled runs covering `text`.
    pub runs: Vec<TextRun>,
}

impl Row {
    /// Byte range of `text` covering the columns `cols` (end excluded).
    #[must_use]
    pub fn byte_range(&self, cols: Range<usize>) -> Range<usize> {
        let mut start = self.text.len();
        let mut end = self.text.len();
        for ((byte, _), &col) in self.text.char_indices().zip(&self.columns) {
            if col >= cols.start && start == self.text.len() {
                start = byte;
            }
            if col >= cols.end {
                end = byte;
                break;
            }
        }
        start.min(end)..end
    }

    /// Column of the character at byte `byte` of `text`.
    #[must_use]
    pub fn column_at(&self, byte: usize) -> usize {
        self.text
            .char_indices()
            .zip(&self.columns)
            .find(|((b, _), _)| *b >= byte)
            .map_or_else(|| self.columns.last().map_or(0, |c| c + 1), |(_, &c)| c)
    }
}

/// The cursor as drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// Visible row.
    pub row: usize,
    /// Column.
    pub col: usize,
    /// Covers two columns (wide character).
    pub wide: bool,
}

/// The visible part of the grid.
#[derive(Debug, Default)]
pub struct Frame {
    /// The rows, top first.
    pub rows: Vec<Row>,
    /// The row above them, partly shown while the view glides.
    pub above: Option<Row>,
    /// The cursor, unless hidden or scrolled out.
    pub cursor: Option<Cursor>,
    /// The shape the program asked for (`None`: the setting).
    pub shape: Option<CursorShape>,
    /// Lines scrolled back from the bottom.
    pub display_offset: usize,
    /// Lines of history above the screen.
    pub history: usize,
    /// The commands typed on the visible rows: row, number.
    pub commands: Vec<(usize, u32)>,
    /// The terminal modes (bracketed paste, application cursor…).
    pub mode: TermMode,
}

/// What is highlighted on top of the cells.
#[derive(Debug, Default)]
pub struct Marks<'a> {
    /// Search matches, in grid points.
    pub matches: &'a [std::ops::RangeInclusive<Point>],
    /// The current match.
    pub current: Option<&'a std::ops::RangeInclusive<Point>>,
    /// The hovered link: visible row and columns.
    pub link: Option<(usize, Range<usize>)>,
    /// The row above the visible ones is read too.
    pub above: bool,
}

/// Colours of the terminal, from the theme.
#[derive(Clone, Copy, Debug)]
pub struct Colours {
    fg: Hsla,
    bg: Hsla,
    ansi: [Hsla; 16],
    selection: Hsla,
    selection_fg: Hsla,
    found: Hsla,
    current: Hsla,
    link: Hsla,
    cursor: Hsla,
}

fn with_alpha(rgb: Rgb, alpha: f32) -> Hsla {
    let mut c: Hsla = rgb.into();
    c.a = alpha;
    c
}

impl Colours {
    /// The colours of `palette`, `accent` for the cursor and selection.
    #[must_use]
    pub fn new(palette: &Palette, accent: Rgb) -> Self {
        Self {
            fg: palette.text.into(),
            bg: palette.bg.into(),
            ansi: palette.ansi.map(Into::into),
            selection: with_alpha(accent, 0.45),
            selection_fg: palette.text.into(),
            found: with_alpha(palette.warning, 0.35),
            current: with_alpha(palette.warning, 0.8),
            link: palette.info.into(),
            cursor: accent.into(),
        }
    }

    /// The background of the terminal.
    #[must_use]
    pub fn background(&self) -> Hsla {
        self.bg
    }

    /// The colour of the text.
    #[must_use]
    pub fn text(&self) -> Hsla {
        self.fg
    }

    /// The colours of a cell, as the program asked for them.
    pub(super) fn of(
        &self,
        cell: &nexora_terminal::alacritty_terminal::term::cell::Cell,
        overrides: &Colors,
    ) -> (Hsla, Hsla) {
        (self.resolve(cell.fg, overrides), self.resolve(cell.bg, overrides))
    }

    /// The colour of the cursor.
    #[must_use]
    pub fn cursor(&self) -> Hsla {
        self.cursor
    }

    fn resolve(&self, c: AnsiColor, overrides: &Colors) -> Hsla {
        match c {
            AnsiColor::Spec(AnsiRgb { r, g, b }) => from_rgb(r, g, b),
            AnsiColor::Indexed(i) => self.indexed(i, overrides),
            AnsiColor::Named(n) => {
                if let Some(AnsiRgb { r, g, b }) = overrides[n] {
                    return from_rgb(r, g, b);
                }
                match n {
                    NamedColor::Foreground | NamedColor::BrightForeground => self.fg,
                    NamedColor::DimForeground => Hsla { a: 0.7, ..self.fg },
                    NamedColor::Background => self.bg,
                    NamedColor::Cursor => self.cursor,
                    other => {
                        let i = other as usize;
                        self.ansi
                            .get(i)
                            .or_else(|| self.ansi.get(i.wrapping_sub(NamedColor::DimBlack as usize)))
                            .copied()
                            .unwrap_or(self.fg)
                    }
                }
            }
        }
    }

    fn indexed(&self, i: u8, overrides: &Colors) -> Hsla {
        if let Some(AnsiRgb { r, g, b }) = overrides[usize::from(i)] {
            return from_rgb(r, g, b);
        }
        match i {
            0..=15 => self.ansi[usize::from(i)],
            16..=231 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                from_rgb(level(i / 36), level((i / 6) % 6), level(i % 6))
            }
            _ => {
                let v = 8 + (i - 232) * 10;
                from_rgb(v, v, v)
            }
        }
    }
}

fn from_rgb(r: u8, g: u8, b: u8) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
    .into()
}

#[derive(Clone, Copy, PartialEq)]
struct Style {
    fg: Hsla,
    bg: Option<Hsla>,
    bold: bool,
    italic: bool,
    underline: Option<Hsla>,
    strike: bool,
}

fn run(style: Style, len: usize, font: &Font) -> TextRun {
    let mut font = font.clone();
    if style.bold {
        font.weight = FontWeight::BOLD;
    }
    if style.italic {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len,
        font,
        color: style.fg,
        background_color: style.bg,
        underline: style.underline.map(|color| UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: style.strike.then(|| StrikethroughStyle {
            thickness: px(1.0),
            color: Some(style.fg),
        }),
    }
}

fn in_range(range: &std::ops::RangeInclusive<Point>, p: Point) -> bool {
    *range.start() <= p && p <= *range.end()
}

/// The cursor, unless it is hidden or out of the `screen` rows shown.
fn drawn_cursor(term: &Term<Listener>, content: &RenderableContent<'_>, screen: usize) -> Option<Cursor> {
    let cursor = content.cursor;
    if !content.mode.contains(TermMode::SHOW_CURSOR) || cursor.shape == CursorShape::Hidden {
        return None;
    }
    let row = cursor.point.line.0 + i32::try_from(content.display_offset).unwrap_or(0);
    let row = usize::try_from(row).ok().filter(|r| *r < screen)?;
    Some(Cursor {
        row,
        col: cursor.point.column.0,
        wide: term.grid()[cursor.point].flags.contains(Flags::WIDE_CHAR),
    })
}

/// Reads the visible part of `term`.
#[must_use]
pub fn frame(term: &Term<Listener>, colours: &Colours, font: &Font, marks: &Marks<'_>) -> Frame {
    let content = term.renderable_content();
    let offset = content.display_offset;
    let screen = term.screen_lines();
    let extra = usize::from(marks.above && offset < term.history_size());
    let mut rows: Vec<Row> = vec![Row::default(); screen + extra];
    let mut styles: Vec<Vec<(Style, usize)>> = vec![Vec::new(); screen + extra];
    let shift = i32::try_from(offset + extra).unwrap_or(0);
    // The iteration starts after the point given.
    let start = Point::new(Line(-shift - 1), term.last_column());
    for cell in term.grid().iter_from(start) {
        let Ok(r) = usize::try_from(cell.point.line.0 + shift) else {
            continue;
        };
        if r >= screen + extra {
            break;
        }
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let mut fg = colours.resolve(cell.fg, content.colors);
        let mut bg = colours.resolve(cell.bg, content.colors);
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.flags.contains(Flags::DIM) {
            fg.a *= 0.7;
        }
        let mut background = (bg != colours.bg).then_some(bg);
        let selected = content.selection.is_some_and(|s| s.contains(cell.point));
        if selected {
            background = Some(colours.selection);
            fg = colours.selection_fg;
        } else if marks.current.is_some_and(|m| in_range(m, cell.point)) {
            background = Some(colours.current);
        } else if marks.matches.iter().any(|m| in_range(m, cell.point)) {
            background = Some(colours.found);
        }
        let col = cell.point.column.0;
        let linked = marks
            .link
            .as_ref()
            .is_some_and(|(row, cols)| *row + extra == r && cols.contains(&col));
        let underline = if linked {
            fg = colours.link;
            Some(colours.link)
        } else if cell.flags.intersects(Flags::ALL_UNDERLINES) {
            Some(fg)
        } else {
            None
        };
        let style = Style {
            fg,
            bg: background,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline,
            strike: cell.flags.contains(Flags::STRIKEOUT),
        };
        let c = if cell.c == '\0' || cell.flags.contains(Flags::HIDDEN) {
            ' '
        } else {
            cell.c
        };
        let row = &mut rows[r];
        let before = row.text.len();
        row.text.push(c);
        row.columns.push(col);
        if let Some(extra) = cell.zerowidth() {
            for z in extra {
                row.text.push(*z);
                row.columns.push(col);
            }
        }
        let len = row.text.len() - before;
        match styles[r].last_mut() {
            Some((s, n)) if *s == style => *n += len,
            _ => styles[r].push((style, len)),
        }
    }
    for (row, runs) in rows.iter_mut().zip(styles) {
        row.runs = runs.into_iter().map(|(s, len)| run(s, len, font)).collect();
    }
    let above = (extra > 0).then(|| rows.remove(0));
    let cursor = drawn_cursor(term, &content, screen);
    Frame {
        rows,
        above,
        cursor,
        shape: (content.cursor.shape != CursorShape::Block).then_some(content.cursor.shape),
        display_offset: offset,
        history: term.history_size(),
        commands: (0..screen)
            .filter_map(|r| Some((r, command_on(term, point(r, 0, offset).line)?)))
            .collect(),
        mode: content.mode,
    }
}

/// The grid point of a visible row and column.
#[must_use]
pub fn point(row: usize, col: usize, display_offset: usize) -> Point {
    let line = i32::try_from(row).unwrap_or(i32::MAX) - i32::try_from(display_offset).unwrap_or(0);
    Point::new(Line(line), Column(col))
}

/// The text of a row and its runs, ready to draw.
#[must_use]
pub fn styled(row: &Row) -> (SharedString, Vec<TextRun>) {
    (SharedString::from(row.text.clone()), row.runs.clone())
}

#[cfg(test)]
mod tests {
    use super::Row;

    #[test]
    fn rows_map_bytes_and_columns() {
        let row = Row {
            text: "aé中b".into(),
            columns: vec![0, 1, 2, 4],
            runs: Vec::new(),
        };
        assert_eq!(row.byte_range(1..3), 1..6);
        assert_eq!(row.column_at(7), 5);
        assert_eq!(row.byte_range(2..5), 3..7);
        assert_eq!(row.column_at(3), 2);
        assert_eq!(row.column_at(6), 4);
    }
}
