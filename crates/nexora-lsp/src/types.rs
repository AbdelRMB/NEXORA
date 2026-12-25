//! What servers answer, read from JSON without trusting it: a part that is
//! missing or malformed is left out.

use std::ops::Range;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::uri;

/// Most items read of an answer.
const MAX_ITEMS: usize = 5000;

/// A place: a line, and UTF-16 units in it, both from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    /// Line, from 0.
    pub line: usize,
    /// UTF-16 units from the start of the line.
    pub unit: usize,
}

impl Place {
    /// The place of the byte `col` of `text`, the line `line`.
    #[must_use]
    pub fn of(line: usize, text: &str, col: usize) -> Self {
        let before = text.char_indices().take_while(|(i, _)| *i < col);
        Self {
            line,
            unit: before.map(|(_, c)| c.len_utf16()).sum(),
        }
    }

    /// Its byte in `text`, the text of its line.
    #[must_use]
    pub fn byte(self, text: &str) -> usize {
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if units >= self.unit {
                return i;
            }
            units += c.len_utf16();
        }
        text.len()
    }

    fn read(v: &Value) -> Option<Self> {
        Some(Self {
            line: usize::try_from(v["line"].as_u64()?).ok()?,
            unit: usize::try_from(v["character"].as_u64()?).ok()?,
        })
    }

    pub(crate) fn json(self) -> Value {
        json!({ "line": self.line, "character": self.unit })
    }
}

pub(crate) fn range_json(range: &Range<Place>) -> Value {
    json!({ "start": range.start.json(), "end": range.end.json() })
}

fn range(v: &Value) -> Option<Range<Place>> {
    let (start, end) = (Place::read(&v["start"])?, Place::read(&v["end"])?);
    Some(start..end.max(start))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten().take(MAX_ITEMS)
}

/// How serious a problem is, the worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Does not work.
    Error,
    /// May be wrong.
    Warning,
    /// To know.
    Info,
    /// A suggestion.
    Hint,
}

/// A problem found in a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// Where.
    pub range: Range<Place>,
    /// How serious.
    pub severity: Severity,
    /// What.
    pub message: String,
    /// Who found it (`rustc`, `eslint`…), and its code.
    pub source: String,
    /// Code that does nothing, drawn pale.
    pub unnecessary: bool,
    /// As sent, given back to ask for a fix.
    pub(crate) raw: Value,
}

pub(crate) fn problems(v: &Value) -> Vec<Problem> {
    list(v)
        .filter_map(|d| {
            let code = match &d["code"] {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            let source = [text(&d["source"]), code];
            Some(Problem {
                range: range(&d["range"])?,
                severity: match d["severity"].as_u64() {
                    Some(2) => Severity::Warning,
                    Some(3) => Severity::Info,
                    Some(4) => Severity::Hint,
                    _ => Severity::Error,
                },
                message: text(&d["message"]),
                source: source
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
                unnecessary: list(&d["tags"]).any(|t| t == 1),
                raw: d.clone(),
            })
        })
        .collect()
}

/// A change of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    /// What is replaced.
    pub range: Range<Place>,
    /// By what.
    pub text: String,
}

fn text_edit(v: &Value) -> Option<TextEdit> {
    // A completion may give two ranges: what it inserts over is kept.
    let at = if v["insert"].is_object() {
        &v["insert"]
    } else {
        &v["range"]
    };
    Some(TextEdit {
        range: range(at)?,
        text: v["newText"].as_str()?.to_string(),
    })
}

pub(crate) fn text_edits(v: &Value) -> Vec<TextEdit> {
    list(v).filter_map(text_edit).collect()
}

/// Changes of several files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// By file.
    pub files: Vec<(PathBuf, Vec<TextEdit>)>,
    /// It also creates, renames or deletes files: this is not done.
    pub incomplete: bool,
}

pub(crate) fn changes(v: &Value) -> Changes {
    let mut out = Changes::default();
    if let Some(documents) = v["documentChanges"].as_array() {
        for change in documents {
            match uri::to_path(change["textDocument"]["uri"].as_str().unwrap_or_default()) {
                Some(path) => out.files.push((path, text_edits(&change["edits"]))),
                None => out.incomplete = true,
            }
        }
    } else if let Some(files) = v["changes"].as_object() {
        for (address, edits) in files {
            match uri::to_path(address) {
                Some(path) => out.files.push((path, text_edits(edits))),
                None => out.incomplete = true,
            }
        }
    }
    out.files.retain(|(_, edits)| !edits.is_empty());
    out
}

/// What a completion or a symbol is, for its icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// A function or a method.
    Function,
    /// A type, a module.
    Type,
    /// A variable, a field, a constant.
    Value,
    /// A word of the language.
    Keyword,
    /// A piece of code to fill in.
    Snippet,
    /// A file or a folder.
    File,
    /// Anything else.
    #[default]
    Other,
}

fn completion_sort(kind: Option<u64>) -> Sort {
    match kind {
        Some(2..=4) => Sort::Function,
        Some(7..=9 | 13 | 22 | 25) => Sort::Type,
        Some(5 | 6 | 10 | 12 | 20 | 21) => Sort::Value,
        Some(14) => Sort::Keyword,
        Some(15) => Sort::Snippet,
        Some(17 | 19) => Sort::File,
        _ => Sort::Other,
    }
}

fn symbol_sort(kind: Option<u64>) -> Sort {
    match kind {
        Some(6 | 9 | 12) => Sort::Function,
        Some(2..=5 | 10 | 11 | 23 | 26) => Sort::Type,
        Some(7 | 8 | 13..=22) => Sort::Value,
        Some(1) => Sort::File,
        _ => Sort::Other,
    }
}

/// A completion offered.
#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    /// As shown.
    pub label: String,
    /// Such as its type.
    pub detail: String,
    /// Markdown.
    pub documentation: String,
    /// What it is.
    pub sort: Sort,
    /// What is written.
    pub insert: String,
    /// `insert` has places to fill in ([`expand`]).
    pub snippet: bool,
    /// What it replaces; `None`: the word before the cursor.
    pub range: Option<Range<Place>>,
    /// What the word typed is compared with.
    pub filter: String,
    pub(crate) order: String,
    /// Other changes of the file, such as an import.
    pub more: Vec<TextEdit>,
    pub(crate) raw: Value,
}

pub(crate) fn completion(v: &Value) -> Option<Completion> {
    let label = v["label"].as_str()?.to_string();
    let edit = text_edit(&v["textEdit"]);
    let other = |key: &str| {
        v[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(&label)
            .to_string()
    };
    let detail = [
        &v["detail"],
        &v["labelDetails"]["detail"],
        &v["labelDetails"]["description"],
    ];
    Some(Completion {
        detail: detail
            .iter()
            .find_map(|d| d.as_str())
            .unwrap_or_default()
            .trim()
            .to_string(),
        documentation: markdown(&v["documentation"]),
        sort: completion_sort(v["kind"].as_u64()),
        insert: edit
            .as_ref()
            .map_or_else(|| other("insertText"), |e| e.text.clone()),
        snippet: v["insertTextFormat"] == 2,
        range: edit.map(|e| e.range),
        filter: other("filterText"),
        order: other("sortText"),
        more: text_edits(&v["additionalTextEdits"]),
        raw: v.clone(),
        label,
    })
}

/// The completions in the order of the server, and whether typing more must
/// ask again.
pub(crate) fn completions(v: &Value) -> (Vec<Completion>, bool) {
    let items = if v.is_array() { v } else { &v["items"] };
    let mut out: Vec<Completion> = list(items).filter_map(completion).collect();
    out.sort_by(|a, b| a.order.cmp(&b.order));
    (out, v["isIncomplete"] == true)
}

/// A text of documentation, as Markdown.
pub(crate) fn markdown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(markdown)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Value::Object(_) => match (v["language"].as_str(), v["value"].as_str()) {
            (Some(language), Some(code)) => format!("```{language}\n{code}\n```"),
            (None, Some(value)) => value.to_string(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// What a call expects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    /// The whole signature.
    pub label: String,
    /// The parameter being written, in bytes of `label`.
    pub parameter: Option<Range<usize>>,
    /// Markdown.
    pub documentation: String,
}

pub(crate) fn signature(v: &Value) -> Option<Signature> {
    let index = |v: &Value| v.as_u64().and_then(|i| usize::try_from(i).ok());
    let signature = &v["signatures"][index(&v["activeSignature"]).unwrap_or(0)];
    let label = signature["label"].as_str()?.to_string();
    let active = index(&signature["activeParameter"])
        .or_else(|| index(&v["activeParameter"]))
        .unwrap_or(0);
    let parameter = match &signature["parameters"][active]["label"] {
        Value::String(name) => label.find(name.as_str()).map(|i| i..i + name.len()),
        Value::Array(at) => match (at.first().and_then(index), at.get(1).and_then(index)) {
            (Some(start), Some(end)) => {
                let byte = |unit| Place { line: 0, unit }.byte(&label);
                Some(byte(start)..byte(end.max(start)))
            }
            _ => None,
        },
        _ => None,
    };
    Some(Signature {
        parameter: parameter.filter(|r| !r.is_empty()),
        documentation: markdown(&signature["documentation"]),
        label,
    })
}

/// A place in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// The file.
    pub path: PathBuf,
    /// Where in it.
    pub range: Range<Place>,
}

fn location(v: &Value) -> Option<Location> {
    let (address, at) = if v["targetUri"].is_string() {
        (&v["targetUri"], &v["targetSelectionRange"])
    } else {
        (&v["uri"], &v["range"])
    };
    Some(Location {
        path: uri::to_path(address.as_str()?)?,
        range: range(at)?,
    })
}

pub(crate) fn locations(v: &Value) -> Vec<Location> {
    let mut out: Vec<Location> = if v.is_array() {
        list(v).filter_map(location).collect()
    } else {
        location(v).into_iter().collect()
    };
    out.sort_by(|a, b| (&a.path, a.range.start).cmp(&(&b.path, b.range.start)));
    out.dedup();
    out
}

/// A name of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Its name.
    pub name: String,
    /// What it is in.
    pub container: String,
    /// What it is.
    pub sort: Sort,
    /// Where it is.
    pub location: Location,
}

pub(crate) fn symbols(v: &Value) -> Vec<Symbol> {
    list(v)
        .filter_map(|s| {
            let address = s["location"]["uri"].as_str()?;
            Some(Symbol {
                name: s["name"].as_str()?.to_string(),
                container: text(&s["containerName"]),
                sort: symbol_sort(s["kind"].as_u64()),
                location: Location {
                    path: uri::to_path(address)?,
                    range: range(&s["location"]["range"]).unwrap_or_default(),
                },
            })
        })
        .collect()
}

/// A fix or a change offered.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// As shown.
    pub title: String,
    /// The best one.
    pub preferred: bool,
    pub(crate) raw: Value,
}

pub(crate) fn actions(v: &Value) -> Vec<Action> {
    list(v)
        .filter(|a| a["disabled"].is_null())
        .filter_map(|a| {
            Some(Action {
                title: a["title"].as_str()?.to_string(),
                preferred: a["isPreferred"] == true,
                raw: a.clone(),
            })
        })
        .collect()
}

/// A type or the name of a parameter, told in the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    /// Where.
    pub at: Place,
    /// What, with its spaces.
    pub label: String,
}

pub(crate) fn hints(v: &Value) -> Vec<Hint> {
    let mut out: Vec<Hint> = list(v)
        .filter_map(|h| {
            let label = match &h["label"] {
                Value::String(s) => s.clone(),
                parts => list(parts).map(|p| text(&p["value"])).collect(),
            };
            let pad = |key: &str| if h[key] == true { " " } else { "" };
            Some(Hint {
                at: Place::read(&h["position"])?,
                label: format!(
                    "{}{}{}",
                    pad("paddingLeft"),
                    label.replace('\n', " "),
                    pad("paddingRight")
                ),
            })
        })
        .collect();
    out.sort_by_key(|h| h.at);
    out
}

/// The text of a snippet (`${1:name}`, `$0`…), and its first place to fill
/// in, or the last one (`$0`), in bytes.
#[must_use]
pub fn expand(snippet: &str) -> (String, Option<Range<usize>>) {
    let mut out = String::new();
    let mut stops: Vec<(usize, Range<usize>)> = Vec::new();
    expand_into(&mut snippet.chars().peekable(), &mut out, &mut stops, false);
    let first = stops.iter().filter(|(n, _)| *n > 0).min_by_key(|(n, _)| *n);
    let stop = first.or_else(|| stops.first()).map(|(_, r)| r.clone());
    (out, stop)
}

fn expand_into(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    out: &mut String,
    stops: &mut Vec<(usize, Range<usize>)>,
    nested: bool,
) {
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next().unwrap_or('\\')),
            '}' if nested => return,
            '$' => {
                let braces = chars.next_if_eq(&'{').is_some();
                let mut name = String::new();
                while let Some(c) = chars.next_if(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    name.push(c);
                }
                if name.is_empty() {
                    out.push_str(if braces { "${" } else { "$" });
                    continue;
                }
                let start = out.len();
                if braces {
                    match chars.next() {
                        Some(':') => expand_into(chars, out, stops, true),
                        Some('|') => {
                            // The first of the choices.
                            let choices: String = chars.by_ref().take_while(|c| *c != '}').collect();
                            out.push_str(choices.split([',', '|']).next().unwrap_or_default());
                        }
                        Some('/') => while chars.next().is_some_and(|c| c != '}') {},
                        _ => {}
                    }
                }
                if let Ok(number) = name.parse() {
                    stops.push((number, start..out.len()));
                }
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(line: usize, unit: usize) -> Place {
        Place { line, unit }
    }

    #[test]
    fn places_count_utf16_units() {
        let line = "é😀b";
        assert_eq!(Place::of(3, line, 6), at(3, 3));
        assert_eq!(at(3, 3).byte(line), 6);
        assert_eq!(at(3, 99).byte(line), line.len());
    }

    #[test]
    fn problems_keep_what_is_readable() {
        let sent = json!([
            {"range": {"start": {"line": 1, "character": 2}, "end": {"line": 1, "character": 5}}, "severity": 2,
             "code": "E1", "source": "rustc", "message": "unused", "tags": [1]},
            {"message": "nowhere"}
        ]);
        let read = problems(&sent);
        assert_eq!(read.len(), 1);
        assert_eq!((read[0].severity, read[0].unnecessary), (Severity::Warning, true));
        assert_eq!(
            (read[0].source.as_str(), read[0].range.clone()),
            ("rustc E1", at(1, 2)..at(1, 5))
        );
        assert_eq!(problems(&json!("no")), []);
    }

    #[test]
    fn completions_come_in_the_order_of_the_server() {
        let place = json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}});
        let (items, again) = completions(&json!({"isIncomplete": true, "items": [
            {"label": "zeta", "sortText": "1", "kind": 3, "insertTextFormat": 2,
             "textEdit": {"insert": place, "replace": place, "newText": "zeta($1)"}},
            {"label": "alpha", "sortText": "2", "documentation": {"kind": "markdown", "value": "**A**"}}
        ]}));
        assert!(again);
        assert_eq!(
            (items[0].insert.as_str(), items[0].snippet, items[0].sort),
            ("zeta($1)", true, Sort::Function)
        );
        assert_eq!(items[0].range, Some(at(0, 0)..at(0, 2)));
        assert_eq!(
            (items[1].insert.as_str(), items[1].documentation.as_str()),
            ("alpha", "**A**")
        );
    }

    #[test]
    fn a_snippet_becomes_text() {
        assert_eq!(
            expand("for ${1:x} in ${2:xs} {\n\t$0\n}"),
            ("for x in xs {\n\t\n}".into(), Some(4..5))
        );
        assert_eq!(expand("f($1)$0"), ("f()".into(), Some(2..2)));
        assert_eq!(expand("a \\$b ${1|one,two|}"), ("a $b one".into(), Some(5..8)));
        assert_eq!(expand("${1:a${2:b}}"), ("ab".into(), Some(0..2)));
        assert_eq!(expand("cost $"), ("cost $".into(), None));
        assert_eq!(expand("x$0"), ("x".into(), Some(1..1)));
    }

    #[test]
    fn the_parameter_of_a_call_is_found() {
        let sent = json!({"activeParameter": 1, "signatures": [{"label": "f(é: u8, b: u8)",
            "parameters": [{"label": [2, 7]}, {"label": "b: u8"}]}]});
        let read = signature(&sent).unwrap();
        assert_eq!(&read.label[read.parameter.unwrap()], "b: u8");
        assert_eq!(signature(&json!(null)), None);
    }

    #[cfg(windows)]
    #[test]
    fn changes_are_read_by_file() {
        let edit = json!({"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}, "newText": "b"});
        let read = changes(&json!({"documentChanges": [
            {"textDocument": {"uri": "file:///c:/a.rs"}, "edits": [edit]},
            {"kind": "rename", "oldUri": "file:///c:/a.rs", "newUri": "file:///c:/b.rs"}
        ]}));
        assert!(read.incomplete);
        assert_eq!(read.files.len(), 1);
        assert_eq!(read.files[0].1[0].text, "b");
        assert_eq!(
            changes(&json!({"changes": {"file:///c:/a.rs": [edit]}}))
                .files
                .len(),
            1
        );
    }
}
