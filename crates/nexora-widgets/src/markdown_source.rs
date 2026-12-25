//! Markdown as it is typed: its colours, and the commands of the editor
//! (bold, links, lists, checkboxes) as changes of the text.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla, StrikethroughStyle, UnderlineStyle};
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;

use crate::code::{Token, highlight, style_of};

/// Styled byte ranges, in order and apart from each other.
pub type Styles = Vec<(Range<usize>, HighlightStyle)>;

/// Code coloured in a text at most: past it, code blocks stay plain while
/// they are typed.
const MAX_CODE: usize = 16 * 1024;

/// The colours of the code blocks of the last text, by language and code:
/// only the block being typed is read again.
#[derive(Debug, Default)]
pub struct CodeColors(RefCell<HashMap<(String, String), Colored>>);

/// The tokens of each line of a code block.
type Colored = Rc<Vec<Vec<Token>>>;

impl CodeColors {
    fn of(&self, language: &str, code: &str) -> Colored {
        let key = (language.to_string(), code.to_string());
        if let Some(found) = self.0.borrow().get(&key) {
            return found.clone();
        }
        let tokens = Rc::new(highlight(code, language).unwrap_or_default());
        let mut kept = self.0.borrow_mut();
        if kept.len() > 64 {
            kept.clear();
        }
        kept.insert(key, tokens.clone());
        tokens
    }
}

/// The start of a line that is an item of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    /// Bytes before the marker.
    indent: usize,
    /// The number of an ordered list.
    number: Option<u64>,
    /// `-`, `*`, `+`, `.` or `)`.
    mark: char,
    /// Where the marker ends, space included.
    marker_end: usize,
    /// Done or not, for a checkbox.
    task: Option<bool>,
    /// Where the text starts.
    content: usize,
}

fn item_of(line: &str) -> Option<Item> {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (number, mark) = if digits == 0 {
        (
            None,
            rest.chars().next().filter(|c| matches!(c, '-' | '*' | '+'))?,
        )
    } else if digits < 10 {
        let mark = rest[digits..].chars().next().filter(|c| matches!(c, '.' | ')'))?;
        (Some(rest[..digits].parse().ok()?), mark)
    } else {
        return None;
    };
    let after = indent + digits + 1;
    if !line[after..].starts_with(' ') {
        return None;
    }
    let marker_end = after + 1;
    let text = &line[marker_end..];
    let task = match text.as_bytes() {
        [b'[', b' ', b']', b' ', ..] | [b'[', b' ', b']'] => Some(false),
        [b'[', b'x' | b'X', b']', b' ', ..] | [b'[', b'x' | b'X', b']'] => Some(true),
        _ => None,
    };
    let content = if task.is_some() {
        (marker_end + 4).min(line.len())
    } else {
        marker_end
    };
    Some(Item {
        indent,
        number,
        mark,
        marker_end,
        task,
        content,
    })
}

/// The mark and the length of a fence (`` ``` ``), when the line is one.
fn fence_of(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start_matches(' ');
    let mark = rest.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = rest.chars().take_while(|c| *c == mark).count();
    (line.len() - rest.len() < 4 && len >= 3).then_some((mark, len))
}

struct Colors {
    mark: HighlightStyle,
    heading: HighlightStyle,
    list: HighlightStyle,
    done: HighlightStyle,
    quote: HighlightStyle,
    code: HighlightStyle,
    strong: HighlightStyle,
    emphasis: HighlightStyle,
    strike: HighlightStyle,
    link: HighlightStyle,
}

impl Colors {
    fn new(theme: &Theme) -> Self {
        let p = theme.palette;
        let color = |c: Hsla| HighlightStyle {
            color: Some(c),
            ..HighlightStyle::default()
        };
        let line = StrikethroughStyle {
            thickness: px(1.0),
            color: None,
        };
        let accent = Hsla::from(theme.accent_text());
        Self {
            mark: color(p.text_faint.into()),
            heading: HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..color(p.text.into())
            },
            list: HighlightStyle {
                font_weight: Some(FontWeight::SEMIBOLD),
                ..color(accent)
            },
            done: HighlightStyle {
                strikethrough: Some(line),
                ..color(p.text_faint.into())
            },
            quote: HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..color(p.text_muted.into())
            },
            code: color(p.ansi[3].into()),
            strong: HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..HighlightStyle::default()
            },
            emphasis: HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..HighlightStyle::default()
            },
            strike: HighlightStyle {
                strikethrough: Some(line),
                ..color(p.text_muted.into())
            },
            link: HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                }),
                ..color(accent)
            },
        }
    }
}

/// The text between two `mark`, both tight against it.
fn between<'a>(rest: &'a str, mark: &str) -> Option<&'a str> {
    let inside = rest.strip_prefix(mark)?;
    let end = inside.find(mark)?;
    let text = &inside[..end];
    let tight = !text.is_empty() && !text.starts_with(' ') && !text.ends_with(' ');
    tight.then_some(text)
}

fn link_len(rest: &str) -> Option<(usize, usize)> {
    let close = rest.find("](")?;
    if rest[1..close].contains(['[', ']']) {
        return None;
    }
    let end = rest[close..].find(')')?;
    Some((close, close + end + 1))
}

/// The marks inside a line, from the byte `from`.
fn inline(line: &str, from: usize, base: usize, colors: &Colors, out: &mut Styles) {
    let mut at = from;
    let mut before = ' ';
    while at < line.len() {
        let rest = &line[at..];
        let Some(c) = rest.chars().next() else { break };
        let mut style = |start: usize, end: usize, style: HighlightStyle| {
            if end > start {
                out.push((base + at + start..base + at + end, style));
            }
        };
        let word = before.is_alphanumeric();
        let taken = match c {
            '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            '`' => {
                let ticks = rest.bytes().take_while(|b| *b == b'`').count();
                match rest[ticks..].find(&rest[..ticks]) {
                    Some(end) => {
                        let end = ticks + end + ticks;
                        style(0, end, colors.code);
                        end
                    }
                    None => ticks,
                }
            }
            '*' | '_' | '~' => {
                let double = &rest[..rest.bytes().take_while(|b| char::from(*b) == c).count().min(2)];
                let found = between(rest, double).filter(|_| c == '*' || !word);
                match (found, double.len(), c) {
                    (Some(text), 2, '~') => {
                        style(0, text.len() + 4, colors.strike);
                        text.len() + 4
                    }
                    (Some(_), 1, '~') | (None, _, _) => double.len(),
                    (Some(text), marks, _) => {
                        let styled = if marks == 2 {
                            colors.strong
                        } else {
                            colors.emphasis
                        };
                        style(0, marks, colors.mark);
                        style(marks, marks + text.len(), styled);
                        style(marks + text.len(), text.len() + 2 * marks, colors.mark);
                        text.len() + 2 * marks
                    }
                }
            }
            '[' => {
                let wiki = rest
                    .strip_prefix("[[")
                    .and_then(|r| r.find("]]").filter(|end| *end > 0 && !r[..*end].contains('[')));
                if let Some(end) = wiki {
                    style(0, 2, colors.mark);
                    style(2, 2 + end, colors.link);
                    style(2 + end, end + 4, colors.mark);
                    end + 4
                } else if let Some((text, end)) = link_len(rest) {
                    style(0, 1, colors.mark);
                    style(1, text, colors.link);
                    style(text, end, colors.mark);
                    end
                } else {
                    1
                }
            }
            'h' if !word && (rest.starts_with("https://") || rest.starts_with("http://")) => {
                let end = rest
                    .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '"'))
                    .unwrap_or(rest.len());
                style(0, end, colors.link);
                end
            }
            _ => c.len_utf8(),
        };
        before = line[at..at + taken].chars().next_back().unwrap_or(' ');
        at += taken;
    }
}

/// The colours of a Markdown source.
#[must_use]
pub fn styles(text: &str, theme: &Theme, codes: &CodeColors) -> Styles {
    let colors = Colors::new(theme);
    let mut out = Vec::new();
    // The open code block: its fence, its language and where it starts.
    let mut open: Option<((char, usize), String, usize)> = None;
    let mut coloured = 0;
    let mut start = 0;
    for full in text.split_inclusive('\n') {
        let base = start;
        start += full.len();
        let line = full.trim_end_matches(['\n', '\r']);
        let whole = base..base + line.len();
        match (&open, fence_of(line)) {
            (Some(((mark, len), language, from)), Some((m, l))) if m == *mark && l >= *len => {
                let code = &text[*from..base];
                coloured += code.len();
                if !code.is_empty() && !language.is_empty() && coloured <= MAX_CODE {
                    code_styles(code, language, *from, theme, codes, &mut out);
                }
                out.push((whole, colors.mark));
                open = None;
            }
            (Some(_), _) => {}
            (None, Some(fence)) => {
                let info = line.trim_start_matches([' ', fence.0]);
                let language = info.split([' ', ',', '{']).next().unwrap_or_default();
                out.push((whole, colors.mark));
                open = Some((fence, language.to_string(), start));
            }
            (None, None) => line_styles(line, base, &colors, &mut out),
        }
    }
    out.retain(|(range, _)| !range.is_empty());
    out
}

fn code_styles(code: &str, language: &str, from: usize, theme: &Theme, codes: &CodeColors, out: &mut Styles) {
    let tokens = codes.of(language, code);
    let mut at = from;
    for (line, tokens) in code.split_inclusive('\n').zip(tokens.iter()) {
        for (range, kind) in tokens {
            out.push((at + range.start..at + range.end, style_of(*kind, theme)));
        }
        at += line.len();
    }
}

/// The colours of a text that is only code.
pub(crate) fn code_only(text: &str, language: &str, theme: &Theme, codes: &CodeColors) -> Styles {
    let mut out = Styles::new();
    code_styles(text, language, 0, theme, codes, &mut out);
    out.retain(|(range, _)| !range.is_empty());
    out
}

fn line_styles(line: &str, base: usize, colors: &Colors, out: &mut Styles) {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        let mark = line.len() - trimmed.len() + hashes;
        out.push((base..base + mark, colors.mark));
        out.push((base + mark..base + line.len(), colors.heading));
    } else if trimmed.starts_with('>') {
        out.push((base..base + line.len(), colors.quote));
    } else if trimmed.len() >= 3
        && matches!(trimmed.as_bytes()[0], b'-' | b'*' | b'_')
        && trimmed.trim_end().bytes().all(|b| b == trimmed.as_bytes()[0])
    {
        out.push((base..base + line.len(), colors.mark));
    } else if let Some(item) = item_of(line) {
        out.push((base + item.indent..base + item.content, colors.list));
        if item.task == Some(true) {
            out.push((base + item.content..base + line.len(), colors.done));
        } else {
            inline(line, item.content, base, colors, out);
        }
    } else {
        inline(line, 0, base, colors, out);
    }
}

/// A change of the text, and what is selected after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// What is replaced (bytes).
    pub range: Range<usize>,
    /// By what.
    pub text: String,
    /// Selected after, in the new text.
    pub selection: Range<usize>,
}

fn line_at(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// Puts `mark` around the selection, or takes it away.
#[must_use]
pub fn wrap(text: &str, selection: &Range<usize>, mark: &str) -> Edit {
    let (n, inside) = (mark.len(), &text[selection.clone()]);
    // `*` inside `**` is not italic.
    let lone = |outer: &str| mark != "*" || !outer.ends_with("**") || outer.ends_with("***");
    if text[..selection.start].ends_with(mark)
        && text[selection.end..].starts_with(mark)
        && lone(&text[..selection.start])
    {
        return Edit {
            range: selection.start - n..selection.end + n,
            text: inside.to_string(),
            selection: selection.start - n..selection.end - n,
        };
    }
    if inside.len() > 2 * n
        && inside.starts_with(mark)
        && inside.ends_with(mark)
        && (mark != "*" || !inside.starts_with("**") || inside.starts_with("***"))
    {
        let bare = &inside[n..inside.len() - n];
        return Edit {
            range: selection.clone(),
            text: bare.to_string(),
            selection: selection.start..selection.start + bare.len(),
        };
    }
    // The spaces around a word stay outside the marks.
    let bare = inside.trim();
    let (start, bare) = if bare.is_empty() {
        (selection.start, inside)
    } else {
        (selection.end - inside.trim_start().len(), bare)
    };
    Edit {
        range: start..start + bare.len(),
        text: format!("{mark}{bare}{mark}"),
        selection: start + n..start + n + bare.len(),
    }
}

/// Makes the selection a link, its address selected; a selected address
/// becomes the target.
#[must_use]
pub fn link(text: &str, selection: &Range<usize>) -> Edit {
    let inside = &text[selection.clone()];
    if crate::markdown::safe_link(inside) && !inside.contains(char::is_whitespace) {
        return Edit {
            range: selection.clone(),
            text: format!("[]({inside})"),
            selection: selection.start + 1..selection.start + 1,
        };
    }
    let start = selection.start + inside.len() + 3;
    Edit {
        range: selection.clone(),
        text: format!("[{inside}](https://)"),
        selection: start..start + "https://".len(),
    }
}

/// Code: `` ` `` around words, a block around lines.
#[must_use]
pub fn code(text: &str, selection: &Range<usize>) -> Edit {
    let line = line_at(text, selection.start);
    let empty_line = selection.is_empty() && text[line.clone()].trim().is_empty();
    if !empty_line && !text[selection.clone()].contains('\n') {
        return wrap(text, selection, "`");
    }
    let range = line.start..line_at(text, selection.end).end;
    let inside = &text[range.clone()];
    let start = range.start + 4;
    Edit {
        text: format!("```\n{inside}\n```"),
        selection: start..start + inside.len(),
        range,
    }
}

/// What Enter does in a list: the next item, or the end of the list when
/// the item is empty. `None`: a plain line break.
#[must_use]
pub fn enter(text: &str, selection: &Range<usize>) -> Option<Edit> {
    let bounds = line_at(text, selection.start);
    let line = &text[bounds.clone()];
    let item = item_of(line)?;
    if selection.start < bounds.start + item.content {
        return None;
    }
    if line[item.content..].trim().is_empty() && selection.is_empty() {
        return Some(Edit {
            range: bounds.clone(),
            text: String::new(),
            selection: bounds.start..bounds.start,
        });
    }
    let indent = &line[..item.indent];
    let mark = item
        .number
        .map_or_else(|| item.mark.to_string(), |n| format!("{}{}", n + 1, item.mark));
    let task = if item.task.is_some() { "[ ] " } else { "" };
    let text = format!("\n{indent}{mark} {task}");
    let at = selection.start + text.len();
    Some(Edit {
        range: selection.clone(),
        text,
        selection: at..at,
    })
}

/// Whether Tab moves the lines selected instead of the focus.
#[must_use]
pub fn takes_tab(text: &str, selection: &Range<usize>) -> bool {
    item_of(&text[line_at(text, selection.start)]).is_some()
}

/// Changes every line of the selection, keeping it on them.
fn each_line(text: &str, selection: &Range<usize>, mut change: impl FnMut(&str) -> String) -> Edit {
    let range = line_at(text, selection.start).start..line_at(text, selection.end).end;
    let old = &text[range.clone()];
    let new: Vec<String> = old.split('\n').map(&mut change).collect();
    let new = new.join("\n");
    let selection = if selection.is_empty() {
        // The cursor keeps its place from the end of the line.
        let from_end = range.end - selection.start;
        let at = range.start + new.len().saturating_sub(from_end);
        at..at
    } else {
        range.start..range.start + new.len()
    };
    Edit {
        range,
        text: new,
        selection,
    }
}

/// Moves the lines selected one level in, or out.
#[must_use]
pub fn indent(text: &str, selection: &Range<usize>, out: bool) -> Edit {
    indent_with(text, selection, out, "  ")
}

/// Moves the lines selected one level of `unit` in, or out.
pub(crate) fn indent_with(text: &str, selection: &Range<usize>, out: bool, unit: &str) -> Edit {
    each_line(text, selection, |line| {
        if out {
            let spaces = line
                .bytes()
                .take_while(|b| *b == b' ')
                .count()
                .min(unit.len().max(2));
            line.strip_prefix('\t').unwrap_or(&line[spaces..]).to_string()
        } else if line.is_empty() {
            String::new()
        } else {
            format!("{unit}{line}")
        }
    })
}

/// What a line can be made into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// `## `: one level more at each time, then none.
    Heading,
    /// `- `.
    List,
    /// `- [ ] `.
    Task,
    /// `> `.
    Quote,
}

/// Makes the lines selected into `kind`, or back into plain lines.
#[must_use]
pub fn set_line(text: &str, selection: &Range<usize>, kind: LineKind) -> Edit {
    each_line(text, selection, |line| {
        let indent = line.len() - line.trim_start().len();
        let (space, body) = line.split_at(indent);
        match kind {
            LineKind::Heading => {
                let level = body.bytes().take_while(|b| *b == b'#').count();
                let bare = body[level..].trim_start();
                match level {
                    0..=2 => format!("{} {bare}", "#".repeat(level + 1)),
                    _ => bare.to_string(),
                }
            }
            LineKind::Quote => body
                .strip_prefix("> ")
                .map_or_else(|| format!("> {line}"), |bare| format!("{space}{bare}")),
            LineKind::List | LineKind::Task => {
                let item = item_of(line);
                let bare = item.as_ref().map_or(body, |i| &line[i.content..]);
                let same = item.is_some_and(|i| i.task.is_some() == (kind == LineKind::Task));
                match (same, kind) {
                    (true, _) => format!("{space}{bare}"),
                    (false, LineKind::Task) => format!("{space}- [ ] {bare}"),
                    (false, _) => format!("{space}- {bare}"),
                }
            }
        }
    })
}

/// Checks or unchecks the box of a line, when `at` is on it.
#[must_use]
pub fn toggle_task(text: &str, at: usize) -> Option<Edit> {
    let bounds = line_at(text, at);
    let item = item_of(&text[bounds.clone()])?;
    let done = item.task?;
    let open = bounds.start + item.marker_end;
    if !(open..open + 3).contains(&at) {
        return None;
    }
    Some(Edit {
        range: open + 1..open + 2,
        text: if done { " " } else { "x" }.to_string(),
        selection: open + 3..open + 3,
    })
}

/// The title of the `[[link]]` at `at`.
#[must_use]
pub fn wiki_at(text: &str, at: usize) -> Option<String> {
    let line = line_at(text, at);
    let open = text[line.start..at].rfind("[[")? + line.start + 2;
    let end = open + text[open..line.end].find("]]")?;
    (at <= end).then(|| {
        let inner = &text[open..end];
        inner.split('|').next().unwrap_or(inner).trim().to_string()
    })
}

/// The start of a title being typed after `[[`, and where it starts.
#[must_use]
pub fn wiki_typed(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let line = line_at(text, cursor);
    let open = text[line.start..cursor].rfind("[[")? + line.start + 2;
    let typed = &text[open..cursor];
    (!typed.contains([']', '|']) && typed.chars().count() <= 80).then_some((open, typed))
}

/// The start of a mention being typed: where its `@` or `#` is, which one,
/// and what follows it. One inside a word (an address) is not a mention.
#[must_use]
pub fn mention_typed(text: &str, cursor: usize) -> Option<(usize, char, &str)> {
    let line = line_at(text, cursor);
    let before = &text[line.start..cursor];
    let at = before.rfind(['@', '#'])?;
    let typed = &before[at + 1..];
    let sigil = before[at..].chars().next()?;
    let apart = before[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | ',' | ';' | ':' | '"' | '*' | '_'));
    (apart
        && typed.chars().count() <= 40
        && typed
            .chars()
            .all(|c| c.is_alphanumeric() || (sigil == '@' && c == '-')))
    .then_some((line.start + at, sigil, typed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn apply(text: &str, edit: &Edit) -> String {
        let mut text = text.to_string();
        text.replace_range(edit.range.clone(), &edit.text);
        assert!(text.get(edit.selection.clone()).is_some(), "{edit:?}");
        text
    }

    #[test]
    fn a_mention_starts_a_word() {
        assert_eq!(mention_typed("Voir @ad", 8), Some((5, '@', "ad")));
        assert_eq!(mention_typed("é\n(#12", 7), Some((4, '#', "12")));
        assert_eq!(mention_typed("@", 1), Some((0, '@', "")));
        for none in ["a@b", "@ada ", "# Titre", "##", "", "#a-b"] {
            assert_eq!(mention_typed(none, none.len()), None, "{none}");
        }
    }

    #[test]
    fn marks_go_around_and_away() {
        let bold = wrap("un mot ici", &(3..6), "**");
        assert_eq!(apply("un mot ici", &bold), "un **mot** ici");
        assert_eq!(bold.selection, 5..8);
        let back = wrap("un **mot** ici", &(5..8), "**");
        assert_eq!(apply("un **mot** ici", &back), "un mot ici");
        let whole = wrap("un **mot** ici", &(3..10), "**");
        assert_eq!(apply("un **mot** ici", &whole), "un mot ici");
        let both = wrap("un **mot** ici", &(5..8), "*");
        assert_eq!(apply("un **mot** ici", &both), "un ***mot*** ici");
        let spaced = wrap("un mot ici", &(2..7), "*");
        assert_eq!(apply("un mot ici", &spaced), "un *mot* ici");
        let empty = wrap("a ", &(2..2), "**");
        assert_eq!((apply("a ", &empty), empty.selection), ("a ****".into(), 4..4));
    }

    #[test]
    fn links_and_code() {
        let edit = link("voir ici", &(5..8));
        let text = apply("voir ici", &edit);
        assert_eq!(text, "voir [ici](https://)");
        assert_eq!(&text[edit.selection], "https://");
        assert_eq!(
            apply("https://x.dev", &link("https://x.dev", &(0..13))),
            "[](https://x.dev)"
        );
        assert_eq!(apply("a b", &code("a b", &(2..3))), "a `b`");
        assert_eq!(apply("a\nb", &code("a\nb", &(0..3))), "```\na\nb\n```");
        assert_eq!(apply("", &code("", &(0..0))), "```\n\n```");
        assert_eq!(wiki_at("voir [[A b|x]] là", 9).as_deref(), Some("A b"));
        assert_eq!(wiki_at("voir [[A b]] là", 13), None);
        assert_eq!(wiki_typed("voir [[Pl", 9), Some((7, "Pl")));
        assert_eq!(wiki_typed("voir [[Pl]]", 11), None);
    }

    #[test]
    fn lists_go_on_and_end() {
        let on = |text: &str| enter(text, &(text.len()..text.len())).map(|e| apply(text, &e));
        assert_eq!(on("- a").as_deref(), Some("- a\n- "));
        assert_eq!(on("  9. a").as_deref(), Some("  9. a\n  10. "));
        assert_eq!(on("- [x] a").as_deref(), Some("- [x] a\n- [ ] "));
        assert_eq!(on("- a\n- ").as_deref(), Some("- a\n"));
        assert_eq!(on("texte"), None);
        assert_eq!(enter("- a", &(0..0)), None, "before the marker");
        assert!(takes_tab("- a", &(3..3)) && !takes_tab("a", &(1..1)));
        let inner = indent("- a\n- b", &(5..5), false);
        assert_eq!(
            (apply("- a\n- b", &inner), inner.selection),
            ("- a\n  - b".into(), 7..7)
        );
        assert_eq!(apply("  - b", &indent("  - b", &(4..4), true)), "- b");
    }

    #[test]
    fn lines_change_kind() {
        let set = |text: &str, kind| apply(text, &set_line(text, &(0..text.len()), kind));
        assert_eq!(set("a\nb", LineKind::List), "- a\n- b");
        assert_eq!(set("- a\n- b", LineKind::List), "a\nb");
        assert_eq!(set("- a", LineKind::Task), "- [ ] a");
        assert_eq!(set("- [x] a", LineKind::List), "- a");
        assert_eq!(set("a", LineKind::Heading), "# a");
        assert_eq!(set("### a", LineKind::Heading), "a");
        assert_eq!(set("a", LineKind::Quote), "> a");
        assert_eq!(set("> a", LineKind::Quote), "a");
        let text = "- [ ] a\n- [x] b";
        assert_eq!(apply(text, &toggle_task(text, 3).unwrap()), "- [x] a\n- [x] b");
        assert_eq!(apply(text, &toggle_task(text, 10).unwrap()), "- [ ] a\n- [ ] b");
        assert_eq!(toggle_task(text, 7), None, "on the text");
    }

    proptest! {
        #[test]
        fn fuzz_styles_are_in_order_and_edits_stay_inside(
            text in r"[-#>*_~`\[\]()|x1. é\n]{0,60}|(- \[ \] a\n|```rust\nfn a\(\) \{\}\n|\*\*b\*\* ){0,6}",
            a in 0usize..70,
            b in 0usize..70,
        ) {
            let mut end = 0;
            for (range, _) in styles(&text, &Theme::default(), &CodeColors::default()) {
                prop_assert!(range.start >= end && range.end <= text.len());
                prop_assert!(text.get(range.clone()).is_some());
                end = range.end;
            }
            let floor = |i: usize| (0..=i.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap();
            let selection = floor(a.min(b))..floor(a.max(b));
            for mark in ["**", "*", "`"] {
                apply(&text, &wrap(&text, &selection, mark));
            }
            apply(&text, &link(&text, &selection));
            apply(&text, &code(&text, &selection));
            if let Some(edit) = enter(&text, &selection) {
                apply(&text, &edit);
            }
            for kind in [LineKind::Heading, LineKind::List, LineKind::Task, LineKind::Quote] {
                apply(&text, &set_line(&text, &selection, kind));
            }
            apply(&text, &indent(&text, &selection, false));
            apply(&text, &indent(&text, &selection, true));
            if let Some(edit) = toggle_task(&text, selection.start) {
                apply(&text, &edit);
            }
            let _ = (wiki_at(&text, selection.start), wiki_typed(&text, selection.start));
        }
    }
}
