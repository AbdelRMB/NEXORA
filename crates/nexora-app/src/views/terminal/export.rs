//! The content of a terminal in a file: its text alone, or a page (HTML)
//! that keeps the colours.

use std::fmt::Write as _;

use gpui::{Hsla, Rgba};
use nexora_terminal::alacritty_terminal::event::EventListener;
use nexora_terminal::alacritty_terminal::grid::Dimensions;
use nexora_terminal::alacritty_terminal::index::{Column, Point};
use nexora_terminal::alacritty_terminal::term::Term;
use nexora_terminal::alacritty_terminal::term::cell::{Cell, Flags};

use super::grid::Colours;

/// What a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// The text.
    Text,
    /// A page with the colours.
    Html,
}

impl Format {
    /// The extension of its files.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Text => "txt",
            Self::Html => "html",
        }
    }
}

/// The history and the screen as text; a line cut by the width of the
/// terminal is joined again.
#[must_use]
pub fn text<T: EventListener>(term: &Term<T>) -> String {
    let start = Point::new(term.topmost_line(), Column(0));
    let end = Point::new(term.bottommost_line(), term.last_column());
    let text = term.bounds_to_string(start, end);
    let mut out = String::with_capacity(text.len());
    for line in text.trim_end().lines() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// How a run of characters is drawn.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    fg: Hsla,
    bg: Hsla,
    flags: Flags,
}

fn css(color: Hsla, behind: Hsla) -> String {
    let (c, b) = (Rgba::from(color), Rgba::from(behind));
    let mix = |c: f32, b: f32| {
        ((c * color.a + b * (1.0 - color.a)) * 255.0)
            .round()
            .clamp(0.0, 255.0)
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a byte"
    )]
    let byte = |c: f32, b: f32| mix(c, b) as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        byte(c.r, b.r),
        byte(c.g, b.g),
        byte(c.b, b.b)
    )
}

fn escape(c: char, out: &mut String) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\0' => out.push(' '),
        c if c.is_control() => {}
        c => out.push(c),
    }
}

fn is_blank(cell: &Cell, look: &Look, page: Hsla) -> bool {
    matches!(cell.c, ' ' | '\0' | '\t')
        && look.bg == page
        && !look.flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
}

/// The history and the screen as a page in the colours given, without any
/// script or file beside it.
#[must_use]
pub fn html<T: EventListener>(term: &Term<T>, colours: &Colours, title: &str) -> String {
    let page = colours.background();
    let mut name = String::new();
    title.chars().for_each(|c| escape(c, &mut name));
    let mut out = format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{name}</title>\n</head>\n\
         <body style=\"margin:0;background:{bg};color:{fg}\">\n\
         <pre style=\"margin:16px;font:13px/1.4 'JetBrains Mono','Cascadia Mono',Consolas,monospace\">",
        bg = css(page, page),
        fg = css(colours.text(), page),
    );
    let mut blank_lines = 0;
    let mut line = term.topmost_line();
    while line <= term.bottommost_line() {
        let row = &term.grid()[line];
        let shown = |cell: &Cell| {
            let (mut fg, mut bg) = colours.of(cell, term.colors());
            if cell.flags.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if cell.flags.contains(Flags::DIM) {
                fg.a *= 0.7;
            }
            Look {
                fg,
                bg,
                flags: cell.flags & (Flags::BOLD | Flags::ITALIC | Flags::ALL_UNDERLINES | Flags::STRIKEOUT),
            }
        };
        let cells: Vec<(&Cell, Look)> = (0..term.columns())
            .map(|c| &row[Column(c)])
            .filter(|c| {
                !c.flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            })
            .map(|c| (c, shown(c)))
            .collect();
        let wrapped = row[term.last_column()].flags.contains(Flags::WRAPLINE);
        let end = cells
            .iter()
            .rposition(|(c, l)| !is_blank(c, l, page))
            .map_or(0, |i| i + 1);
        if end == 0 && !wrapped {
            // Written only when something follows.
            blank_lines += 1;
            line += 1;
            continue;
        }
        for _ in 0..std::mem::take(&mut blank_lines) {
            out.push('\n');
        }
        let end = if wrapped { cells.len() } else { end };
        for run in cells[..end].chunk_by(|a, b| a.1 == b.1) {
            open(&run[0].1, colours.text(), page, &mut out);
            for (cell, _) in run {
                if cell.flags.contains(Flags::HIDDEN) {
                    out.push(' ');
                    continue;
                }
                escape(cell.c, &mut out);
                cell.zerowidth()
                    .into_iter()
                    .flatten()
                    .for_each(|c| escape(*c, &mut out));
            }
            out.push_str("</span>");
        }
        if !wrapped {
            out.push('\n');
        }
        line += 1;
    }
    out.push_str("</pre>\n</body>\n</html>\n");
    out
}

fn open(look: &Look, text: Hsla, page: Hsla, out: &mut String) {
    let mut style = String::new();
    if look.fg != text {
        let _ = write!(style, "color:{};", css(look.fg, look.bg));
    }
    if look.bg != page {
        let _ = write!(style, "background:{};", css(look.bg, page));
    }
    if look.flags.contains(Flags::BOLD) {
        style.push_str("font-weight:bold;");
    }
    if look.flags.contains(Flags::ITALIC) {
        style.push_str("font-style:italic;");
    }
    let under = look.flags.intersects(Flags::ALL_UNDERLINES);
    match (under, look.flags.contains(Flags::STRIKEOUT)) {
        (true, true) => style.push_str("text-decoration:underline line-through;"),
        (true, false) => style.push_str("text-decoration:underline;"),
        (false, true) => style.push_str("text-decoration:line-through;"),
        (false, false) => {}
    }
    if style.is_empty() {
        out.push_str("<span>");
    } else {
        let _ = write!(out, "<span style=\"{style}\">");
    }
}

#[cfg(test)]
mod tests {
    use nexora_terminal::alacritty_terminal::event::VoidListener;
    use nexora_terminal::alacritty_terminal::term::Config;
    use nexora_terminal::alacritty_terminal::vte::ansi::Processor;
    use nexora_ui::theme::Theme;

    use super::*;

    struct Size(usize, usize);

    impl Dimensions for Size {
        fn total_lines(&self) -> usize {
            self.1
        }
        fn screen_lines(&self) -> usize {
            self.1
        }
        fn columns(&self) -> usize {
            self.0
        }
    }

    fn term(output: &str) -> Term<VoidListener> {
        let mut term = Term::new(Config::default(), &Size(10, 3), VoidListener);
        let mut parser: Processor = Processor::new();
        parser.advance(&mut term, output.as_bytes());
        term
    }

    #[test]
    fn the_text_holds_the_history_and_joins_cut_lines() {
        let term = term("one\r\n0123456789abc\r\n\r\ntwo   \r\nlast");
        assert_eq!(text(&term), "one\n0123456789abc\n\ntwo\nlast\n");
    }

    #[test]
    fn the_page_keeps_the_colours_and_nothing_to_run() {
        let theme = Theme::default();
        let colours = Colours::new(theme.palette, theme.accent.color);
        let term = term("a \x1b[1;38;2;1;2;3m<b>\x1b[0m\r\n\r\n0123456789&");
        let page = html(&term, &colours, "x</title><script>");
        assert!(
            page.contains("<title>x&lt;/title&gt;&lt;script&gt;</title>"),
            "{page}"
        );
        assert!(
            page.contains(
                "<span>a </span><span style=\"color:#010203;font-weight:bold;\">&lt;b&gt;</span>\n\n"
            ),
            "{page}"
        );
        assert!(
            page.contains("0123456789</span><span>&amp;</span>\n</pre>"),
            "{page}"
        );
        assert!(!page.contains("<script"));
    }
}
