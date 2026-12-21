//! The lines of a GitHub Actions log: dates removed, commands of the
//! runner (`##[group]`, `##[error]`…) recognised, ANSI colours read, every
//! other control character dropped.

use std::ops::Range;

/// Lines kept at most: the last ones, where a failure is told.
const MAX_LINES: usize = 100_000;
/// Characters kept at most of a line.
const MAX_WIDTH: usize = 2_000;

/// What a line of a log is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogKind {
    /// An output.
    #[default]
    Plain,
    /// The title of a group of lines.
    Group,
    /// A command run.
    Command,
    /// An error.
    Error,
    /// A warning.
    Warning,
    /// A notice.
    Notice,
    /// A debug line of the runner.
    Debug,
}

/// How a part of a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LogStyle {
    /// One of the 16 ANSI colours.
    pub color: Option<u8>,
    /// Bold.
    pub bold: bool,
}

/// A line of a log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogLine {
    /// What it is.
    pub kind: LogKind,
    /// Its text, without any control character.
    pub text: String,
    /// The parts drawn otherwise (byte ranges of `text`).
    pub styles: Vec<(Range<usize>, LogStyle)>,
}

/// The end of the date each line starts with
/// (`2026-01-01T00:00:00.0000000Z `).
fn without_date(line: &str) -> &str {
    let Some((date, rest)) = line.split_once(' ') else {
        // An empty line is only a date.
        return if is_date(line) { "" } else { line };
    };
    if is_date(date) { rest } else { line }
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    (20..=30).contains(&b.len())
        && b[4] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b.last() == Some(&b'Z')
        && b[..4].iter().all(u8::is_ascii_digit)
}

/// The style after the parameters of an `ESC [ … m`.
fn select(params: &str, mut style: LogStyle) -> LogStyle {
    let mut codes = params.split(';').map(|p| p.parse::<u16>().unwrap_or(0));
    while let Some(code) = codes.next() {
        let color = |base: u16, first: u8| u8::try_from(code - base).ok().map(|c| c + first);
        match code {
            0 => style = LogStyle::default(),
            1 => style.bold = true,
            22 => style.bold = false,
            30..=37 => style.color = color(30, 0),
            39 => style.color = None,
            90..=97 => style.color = color(90, 8),
            // A colour of a larger palette: only the first 16 are kept.
            38 | 48 => {
                let wanted = match codes.next() {
                    Some(5) => codes.next().and_then(|c| u8::try_from(c).ok()),
                    Some(2) => {
                        codes.by_ref().take(3).for_each(drop);
                        None
                    }
                    _ => None,
                };
                if code == 38 {
                    style.color = wanted.filter(|c| *c < 16);
                }
            }
            _ => {}
        }
    }
    style
}

/// Reads a line, from the `style` the one before left.
fn read_line(raw: &str, style: &mut LogStyle) -> LogLine {
    let mut line = LogLine::default();
    let mut raw = raw;
    for (mark, kind) in [
        ("##[group]", LogKind::Group),
        ("##[command]", LogKind::Command),
        ("[command]", LogKind::Command),
        ("##[error]", LogKind::Error),
        ("##[warning]", LogKind::Warning),
        ("##[notice]", LogKind::Notice),
        ("##[debug]", LogKind::Debug),
        ("##[section]", LogKind::Group),
    ] {
        if let Some(rest) = raw.strip_prefix(mark) {
            (line.kind, raw) = (kind, rest);
            break;
        }
    }
    let mut start = 0;
    let mut width = 0;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    let mut params = String::new();
                    // Ends with a letter; anything but `m` is dropped.
                    let end = chars.by_ref().find(|c| {
                        let end = ('\u{40}'..='\u{7e}').contains(c);
                        if !end {
                            params.push(*c);
                        }
                        end
                    });
                    if end == Some('m') {
                        close(&mut line, &mut start, *style);
                        *style = select(&params, *style);
                    }
                }
                // A title or a link: up to BEL or ESC \.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' {
                            chars.next_if_eq(&'\\');
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if width >= MAX_WIDTH {
            continue;
        }
        if c == '\t' {
            line.text.push_str("    ");
            width += 4;
        } else if !c.is_control() && !is_bidi(c) {
            line.text.push(c);
            width += 1;
        }
    }
    close(&mut line, &mut start, *style);
    line
}

/// Characters that reorder the text around them: a log could show a
/// command that is not the one run.
const fn is_bidi(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

/// Records the style of the text written since `start`.
fn close(line: &mut LogLine, start: &mut usize, style: LogStyle) {
    let end = line.text.len();
    if end > *start && style != LogStyle::default() {
        line.styles.push((*start..end, style));
    }
    *start = end;
}

/// The lines of a log: the last [`MAX_LINES`], and whether some were left
/// out before them.
#[must_use]
pub fn log_lines(text: &str) -> (Vec<LogLine>, bool) {
    let text = text.trim_start_matches('\u{feff}');
    let skip = text.lines().count().saturating_sub(MAX_LINES);
    let mut style = LogStyle::default();
    let lines = text
        .lines()
        .skip(skip)
        .map(without_date)
        .filter(|l| !l.starts_with("##[endgroup]"))
        .map(|l| read_line(l, &mut style))
        .collect();
    (lines, skip > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<LogLine> {
        log_lines(text).0
    }

    #[test]
    fn dates_and_runner_commands_are_read() {
        let log = "\u{feff}2026-01-01T00:00:00.1234567Z ##[group]Run cargo test\r\n\
                   2026-01-01T00:00:00.1234567Z [command]cargo test\n\
                   2026-01-01T00:00:00.1234567Z ##[endgroup]\n\
                   2026-01-01T00:00:00.1234567Z \n\
                   2026-01-01T00:00:01.1234567Z ##[error]Process completed with exit code 1.\n\
                   no date\n";
        let read: Vec<(LogKind, String)> = lines(log).into_iter().map(|l| (l.kind, l.text)).collect();
        assert_eq!(
            read,
            [
                (LogKind::Group, "Run cargo test".to_string()),
                (LogKind::Command, "cargo test".to_string()),
                (LogKind::Plain, String::new()),
                (LogKind::Error, "Process completed with exit code 1.".to_string()),
                (LogKind::Plain, "no date".to_string()),
            ]
        );
    }

    #[test]
    fn colours_are_kept_and_other_sequences_dropped() {
        let l = &lines("a \u{1b}[1;31mred\u{1b}[0m b\u{1b}[2K\u{1b}]0;title\u{7}\tc\u{8}\u{202e}")[0];
        assert_eq!(l.text, "a red b    c");
        let red = LogStyle {
            color: Some(1),
            bold: true,
        };
        assert_eq!(l.styles, [(2..5, red)]);
        // A style goes on until it is changed, over the lines.
        let two = lines("\u{1b}[92mgreen\nstill\u{1b}[m no");
        assert_eq!(two[1].styles[0].0, 0..5);
        assert_eq!(two[1].styles[0].1.color, Some(10));
        assert_eq!(two[1].styles.len(), 1);
    }

    #[test]
    fn larger_palettes_do_not_leak_their_numbers() {
        let l = &lines("\u{1b}[38;2;1;31;4mx\u{1b}[38;5;9my\u{1b}[38;5;200mz\u{1b}[48;5;1mw")[0];
        assert_eq!(l.text, "xyzw");
        assert_eq!(l.styles.len(), 1);
        assert_eq!((l.styles[0].0.clone(), l.styles[0].1.color), (1..2, Some(9)));
    }

    #[test]
    fn an_unfinished_sequence_and_long_lines_are_bounded() {
        assert_eq!(lines("a\u{1b}[31")[0].text, "a");
        assert_eq!(lines("a\u{1b}")[0].text, "a");
        assert_eq!(lines(&"é".repeat(5_000))[0].text.chars().count(), MAX_WIDTH);
        let (kept, cut) = log_lines(&"x\n".repeat(MAX_LINES + 5));
        assert_eq!((kept.len(), cut), (MAX_LINES, true));
    }
}
