//! The links between notes: `[[Title]]` or `[[Title|shown text]]`, outside
//! code.

use std::ops::Range;

/// Characters of a link at most: past them, `[[` is only text.
const MAX_LINK: usize = 400;

/// A link found in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Title of the note, on one line.
    pub title: String,
    /// The text shown, when it is not the title.
    pub alias: Option<String>,
    /// Where the link is, brackets included (bytes).
    pub range: Range<usize>,
}

/// What titles are compared by: case and runs of spaces do not count.
#[must_use]
pub fn key(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What a link leads to when it is not a note: `[[task:Title]]`,
/// `[[project:Name]]`, `[[commit:hash]]` or `[[commit:project@hash]]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity<'a> {
    /// A task, by its title.
    Task(&'a str),
    /// A project, by its name.
    Project(&'a str),
    /// A commit.
    Commit {
        /// The name of its project; `None`: the project of the note.
        project: Option<&'a str>,
        /// Its hash, or its start.
        hash: &'a str,
    },
}

/// What the title of a link leads to, when it names something else than a
/// note.
#[must_use]
pub fn entity(title: &str) -> Option<Entity<'_>> {
    let (kind, rest) = title.split_once(':')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    match kind.trim().to_ascii_lowercase().as_str() {
        "task" => Some(Entity::Task(rest)),
        "project" => Some(Entity::Project(rest)),
        "commit" => {
            let (project, hash) = rest
                .rsplit_once('@')
                .map_or((None, rest), |(p, h)| (Some(p.trim()), h.trim()));
            let valid = (4..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit());
            (valid && project != Some("")).then_some(Entity::Commit { project, hash })
        }
        _ => None,
    }
}

/// The opening of a fenced block: its mark and its length.
fn fence(line: &str) -> Option<(char, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let line = &line[indent..];
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = line.chars().take_while(|c| *c == mark).count();
    (indent < 4 && len >= 3).then_some((mark, len))
}

/// Where the code of a line starting with backticks ends: after as many of
/// them.
fn code_span(rest: &str) -> usize {
    let ticks = rest.bytes().take_while(|b| *b == b'`').count();
    let mut at = ticks;
    while let Some(found) = rest[at..].find('`') {
        let start = at + found;
        let len = rest[start..].bytes().take_while(|b| *b == b'`').count();
        at = start + len;
        if len == ticks {
            return at;
        }
    }
    ticks
}

fn read(rest: &str) -> Option<(String, Option<String>, usize)> {
    let inside = rest.strip_prefix("[[")?;
    let end = inside.find("]]")?;
    let inner = &inside[..end];
    if inner.contains('[') || inner.chars().count() > MAX_LINK {
        return None;
    }
    let (title, alias) = inner
        .split_once('|')
        .map_or((inner, None), |(t, a)| (t, Some(a.trim())));
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let alias = alias.filter(|a| !a.is_empty()).map(str::to_string);
    (!title.is_empty()).then_some((title, alias, end + 4))
}

/// The links of a Markdown text, in order.
#[must_use]
pub fn extract(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut open: Option<(char, usize)> = None;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let base = start;
        start += line.len();
        match (open, fence(line)) {
            (Some((mark, len)), Some((m, l))) if m == mark && l >= len => {
                open = None;
                continue;
            }
            (Some(_), _) => continue,
            (None, Some(f)) => {
                open = Some(f);
                continue;
            }
            (None, None) => {}
        }
        let line = line.trim_end_matches(['\n', '\r']);
        let mut at = 0;
        while let Some(found) = line[at..].find(['`', '[', '\\']) {
            at += found;
            let rest = &line[at..];
            if rest.starts_with('`') {
                at += code_span(rest);
            } else if let Some(escaped) = rest.strip_prefix('\\') {
                at += 1 + escaped.chars().next().map_or(0, char::len_utf8);
            } else if let Some((title, alias, len)) = read(rest) {
                links.push(Link {
                    title,
                    alias,
                    range: base + at..base + at + len,
                });
                at += len;
            } else {
                at += 1;
            }
        }
    }
    links
}

/// `text` with the links to `old` leading to `new`; `None` when it has
/// none. The text shown of a link stays.
#[must_use]
pub fn rename(text: &str, old: &str, new: &str) -> Option<String> {
    let old = key(old);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for link in extract(text) {
        if key(&link.title) != old {
            continue;
        }
        out.push_str(&text[at..link.range.start]);
        out.push_str("[[");
        out.push_str(new);
        if let Some(alias) = &link.alias {
            out.push('|');
            out.push_str(alias);
        }
        out.push_str("]]");
        at = link.range.end;
    }
    (at > 0).then(|| {
        out.push_str(&text[at..]);
        out
    })
}

/// Whether a link can be written to a title: the marks of the links would
/// cut it.
#[must_use]
pub fn linkable(title: &str) -> bool {
    !title.contains(['[', ']', '|'])
}
