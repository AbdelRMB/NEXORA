//! Translations: conversion of the ICU JSON catalogues of the Go version into
//! Fluent (`i18n-convert`), checks of the Fluent catalogues (`i18n-check`) and
//! extraction of the keys used by the code (`i18n-extract`).
//!
//! A JSON key `ns:a.b.c` becomes the Fluent message `ns-a-b-c` in
//! `crates/nexora-i18n/locales/<lang>/<ns>.ftl`. Only the subset of ICU used
//! by the catalogues is read: arguments, `number`, `plural` (exact values,
//! categories, `#`) and `select`, with ICU apostrophe quoting.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::tools;

/// Languages of the catalogues; the first one is the source.
pub const LANGUAGES: [&str; 2] = ["en", "fr"];

/// Folder of the Fluent catalogues.
fn locales_dir() -> PathBuf {
    tools::root().join("crates/nexora-i18n/locales")
}

// ---------------------------------------------------------------- ICU model

/// A piece of an ICU message.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// Literal text.
    Text(String),
    /// `{name}` or `{name, number}`.
    Arg(String),
    /// `#` inside a plural: the plural argument.
    Pound(String),
    /// `{name, plural, …}` or `{name, select, …}`.
    Choice {
        /// Argument name.
        arg: String,
        /// Plural (`true`) or select.
        plural: bool,
        /// Variants: key (`=0`, `one`, `other`, a select value) and message.
        variants: Vec<(String, Vec<Part>)>,
    },
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    source: &'a str,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            source,
        }
    }

    fn error(&self, what: &str) -> String {
        format!("{what} at character {} of {:?}", self.pos, self.source)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(&format!("expected `{c}`")))
        }
    }

    fn word(&mut self) -> String {
        let start = self.pos;
        while self
            .peek()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '=' || c == '-')
        {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect()
    }

    /// A message until `}` (inside a variant) or the end; `plural` names the
    /// argument that `#` stands for.
    fn message(&mut self, plural: Option<&str>, nested: bool) -> Result<Vec<Part>, String> {
        let mut parts = Vec::new();
        let mut text = String::new();
        loop {
            let Some(c) = self.peek() else {
                if nested {
                    return Err(self.error("unclosed variant"));
                }
                break;
            };
            match c {
                '}' if nested => break,
                '}' => return Err(self.error("unexpected `}`")),
                '{' => {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(self.placeholder(plural)?);
                }
                '#' if plural.is_some() => {
                    self.pos += 1;
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(Part::Pound(plural.unwrap_or_default().to_string()));
                }
                '\'' => {
                    self.pos += 1;
                    match self.peek() {
                        Some('\'') => {
                            self.pos += 1;
                            text.push('\'');
                        }
                        Some(next) if matches!(next, '{' | '}') || (next == '#' && plural.is_some()) => {
                            // Quoted literal until the next lone apostrophe.
                            loop {
                                match self.peek() {
                                    None => break,
                                    Some('\'') if self.chars.get(self.pos + 1) == Some(&'\'') => {
                                        self.pos += 2;
                                        text.push('\'');
                                    }
                                    Some('\'') => {
                                        self.pos += 1;
                                        break;
                                    }
                                    Some(q) => {
                                        self.pos += 1;
                                        text.push(q);
                                    }
                                }
                            }
                        }
                        _ => text.push('\''),
                    }
                }
                other => {
                    self.pos += 1;
                    text.push(other);
                }
            }
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        Ok(parts)
    }

    fn placeholder(&mut self, plural: Option<&str>) -> Result<Part, String> {
        self.expect('{')?;
        self.skip_spaces();
        let arg = self.word();
        if arg.is_empty() || !is_identifier(&arg) {
            return Err(self.error("invalid argument name"));
        }
        self.skip_spaces();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Part::Arg(arg));
        }
        self.expect(',')?;
        self.skip_spaces();
        let kind = self.word();
        self.skip_spaces();
        match kind.as_str() {
            "number" => {
                self.expect('}')?;
                Ok(Part::Arg(arg))
            }
            "plural" | "select" => {
                self.expect(',')?;
                let is_plural = kind == "plural";
                let mut variants = Vec::new();
                loop {
                    self.skip_spaces();
                    if self.peek() == Some('}') {
                        self.pos += 1;
                        break;
                    }
                    let key = self.word();
                    if key.is_empty() {
                        return Err(self.error("expected a variant key"));
                    }
                    if key.starts_with("offset") {
                        return Err(self.error("plural offsets are not supported"));
                    }
                    self.skip_spaces();
                    self.expect('{')?;
                    let inner = if is_plural { Some(arg.as_str()) } else { plural };
                    let message = self.message(inner, true)?;
                    self.expect('}')?;
                    variants.push((key, message));
                }
                if !variants.iter().any(|(k, _)| k == "other") {
                    return Err(self.error("a choice needs an `other` variant"));
                }
                Ok(Part::Choice {
                    arg,
                    plural: is_plural,
                    variants,
                })
            }
            _ => Err(self.error(&format!("unsupported argument type `{kind}`"))),
        }
    }
}

fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Parses an ICU message.
pub fn parse_icu(source: &str) -> Result<Vec<Part>, String> {
    Parser::new(source).message(None, false)
}

// ------------------------------------------------------------ Fluent writer

/// Escapes literal text for a Fluent pattern: braces, and the characters that
/// would start a variant or an attribute at the beginning of a line.
fn fluent_text(text: &str, out: &mut String, indent: &str) {
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(indent);
        }
        let chars = line.chars();
        let mut first = true;
        for c in chars {
            let line_start = first && i > 0;
            first = false;
            match c {
                '{' => out.push_str("{\"{\"}"),
                '}' => out.push_str("{\"}\"}"),
                '[' | '*' | '.' if line_start => {
                    let _ = write!(out, "{{\"{c}\"}}");
                }
                _ => out.push(c),
            }
        }
    }
}

/// Writes a pattern. Leading and trailing spaces are kept as string literals,
/// since Fluent trims them.
fn fluent_pattern(parts: &[Part], indent: &str) -> String {
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        match part {
            Part::Text(text) => {
                let mut body = text.as_str();
                let mut lead = String::new();
                let mut trail = String::new();
                if i == 0 {
                    let trimmed = body.trim_start_matches(' ');
                    lead = " ".repeat(body.len() - trimmed.len());
                    body = trimmed;
                }
                if i == parts.len() - 1 {
                    let trimmed = body.trim_end_matches(' ');
                    trail = " ".repeat(body.len() - trimmed.len());
                    body = trimmed;
                }
                if !lead.is_empty() {
                    let _ = write!(out, "{{\"{lead}\"}}");
                }
                fluent_text(body, &mut out, indent);
                if !trail.is_empty() {
                    let _ = write!(out, "{{\"{trail}\"}}");
                }
            }
            Part::Arg(name) | Part::Pound(name) => {
                let _ = write!(out, "{{ ${name} }}");
            }
            Part::Choice { arg, variants, .. } => {
                let inner = format!("{indent}    ");
                let _ = write!(out, "{{ ${arg} ->");
                // Exact values first: Fluent takes the first variant that matches.
                let mut ordered: Vec<&(String, Vec<Part>)> =
                    variants.iter().filter(|(k, _)| k.starts_with('=')).collect();
                ordered.extend(variants.iter().filter(|(k, _)| !k.starts_with('=')));
                for (key, message) in ordered {
                    let default = if key == "other" { "*" } else { " " };
                    let key = key.trim_start_matches('=');
                    let value = fluent_pattern(message, &format!("{inner}    "));
                    let value = if value.is_empty() {
                        "{\"\"}".to_string()
                    } else {
                        value
                    };
                    let _ = write!(out, "\n{inner}{default}[{key}] {value}");
                }
                let _ = write!(out, "\n{indent}}}");
            }
        }
    }
    out
}

/// The Fluent message `id = …` for an ICU message.
pub fn to_fluent(id: &str, icu: &str) -> Result<String, String> {
    let parts = parse_icu(icu)?;
    let value = fluent_pattern(&parts, "    ");
    if value.is_empty() {
        return Ok(format!("{id} = {{\"\"}}\n"));
    }
    if value.contains('\n') {
        Ok(format!("{id} =\n    {value}\n"))
    } else {
        Ok(format!("{id} = {value}\n"))
    }
}

/// The argument names of an ICU message, `#` included.
pub fn icu_arguments(parts: &[Part], out: &mut BTreeSet<String>) {
    for part in parts {
        match part {
            Part::Text(_) => {}
            Part::Arg(name) | Part::Pound(name) => {
                out.insert(name.clone());
            }
            Part::Choice { arg, variants, .. } => {
                out.insert(arg.clone());
                for (_, message) in variants {
                    icu_arguments(message, out);
                }
            }
        }
    }
}

// --------------------------------------------------------------- Conversion

/// Flattens a JSON catalogue into `(dotted key, message)`.
fn flatten(value: &Value, prefix: &str, out: &mut Vec<(String, String)>) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(child, &path, out)?;
            }
            Ok(())
        }
        Value::String(text) => {
            out.push((prefix.to_string(), text.clone()));
            Ok(())
        }
        other => Err(format!("{prefix}: unexpected value {other}")),
    }
}

/// The Fluent id of a JSON key of namespace `ns`.
#[must_use]
pub fn fluent_id(ns: &str, dotted: &str) -> String {
    format!("{ns}-{}", dotted.replace('.', "-"))
}

/// Converts one JSON catalogue into a Fluent file.
pub fn convert_catalogue(ns: &str, json: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(json).map_err(|e| format!("{ns}: {e}"))?;
    let mut entries = Vec::new();
    flatten(&value, "", &mut entries)?;
    let mut out = String::from(
        "# Generated from the ICU catalogue of the Go version by `cargo xtask i18n-convert`.\n\n",
    );
    let mut seen = BTreeSet::new();
    for (key, message) in entries {
        let id = fluent_id(ns, &key);
        if !seen.insert(id.clone()) {
            return Err(format!("{ns}:{key}: Fluent id `{id}` is produced twice"));
        }
        let fluent = to_fluent(&id, &message).map_err(|e| format!("{ns}:{key}: {e}"))?;
        let mut icu = BTreeSet::new();
        icu_arguments(&parse_icu(&message)?, &mut icu);
        if fluent_variables(&fluent) != icu {
            return Err(format!("{ns}:{key}: the arguments changed during the conversion"));
        }
        out.push_str(&fluent);
    }
    Ok(out)
}

/// `cargo xtask i18n-convert`: rewrites every Fluent catalogue from the JSON
/// catalogues of `frontend/src/locales`.
pub fn convert() -> Result<(), String> {
    let source = tools::root().join("frontend/src/locales");
    for lang in LANGUAGES {
        let target = locales_dir().join(lang);
        fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        for file in sorted_files(&source.join(lang), "json")? {
            let ns = stem(&file);
            let json = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            let ftl = convert_catalogue(&ns, &json)?;
            let out = target.join(format!("{ns}.ftl"));
            fs::write(&out, ftl).map_err(|e| format!("{}: {e}", out.display()))?;
        }
    }
    println!("Fluent catalogues written to {}", locales_dir().display());
    Ok(())
}

fn sorted_files(dir: &Path, extension: &str) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == extension))
        .collect();
    files.sort();
    Ok(files)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

// ------------------------------------------------------------ Fluent reader

/// A message of a Fluent catalogue, as far as the checks need it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// The value, continuation lines included.
    pub value: String,
}

/// Reads the messages of a Fluent file: `id = value` and its indented
/// continuation lines. Comments and blank lines are skipped.
#[must_use]
pub fn read_fluent(text: &str) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        if line.starts_with(' ') {
            if let Some(id) = &current
                && let Some(entry) = out.get_mut(id)
            {
                let entry: &mut Entry = entry;
                entry.value.push('\n');
                entry.value.push_str(line.trim());
            }
            continue;
        }
        if let Some((id, value)) = line.split_once('=') {
            let id = id.trim().to_string();
            out.insert(
                id.clone(),
                Entry {
                    value: value.trim().to_string(),
                },
            );
            current = Some(id);
        }
    }
    out
}

/// The variables (`$name`) of a Fluent value.
#[must_use]
pub fn fluent_variables(value: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = value;
    while let Some(i) = rest.find('$') {
        rest = &rest[i + 1..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

/// Whether a value translates nothing: empty, or only the empty literal.
fn is_empty_value(value: &str) -> bool {
    let v = value.trim();
    v.is_empty() || v == "{\"\"}"
}

/// Every catalogue: language → namespace → messages.
type Catalogues = BTreeMap<String, BTreeMap<String, BTreeMap<String, Entry>>>;

fn read_catalogues() -> Result<Catalogues, String> {
    let mut out = Catalogues::new();
    for lang in LANGUAGES {
        let dir = locales_dir().join(lang);
        let mut namespaces = BTreeMap::new();
        for file in sorted_files(&dir, "ftl")? {
            let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            namespaces.insert(stem(&file), read_fluent(&text));
        }
        out.insert(lang.to_string(), namespaces);
    }
    Ok(out)
}

// ----------------------------------------------------------- Keys in code

/// The translation keys written in Rust source: `msg!("key"…)`.
/// A prefix (`msg_prefix!("common-errors-")`)
/// marks every key that starts with it as used.
#[must_use]
pub fn keys_in_source(source: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut keys = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for marker in ["msg!(\"", "msg_prefix!(\""] {
        let mut rest = source;
        while let Some(i) = rest.find(marker) {
            // `xmsg!(` is another macro.
            let preceded = rest[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            rest = &rest[i + marker.len()..];
            let Some(end) = rest.find('"') else { break };
            if preceded {
                continue;
            }
            let key = &rest[..end];
            if marker == "msg_prefix!(\"" {
                prefixes.insert(key.to_string());
            } else {
                keys.insert(key.to_string());
            }
        }
    }
    (keys, prefixes)
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn used_keys() -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let mut files = Vec::new();
    rust_sources(&tools::root().join("crates"), &mut files);
    let mut keys = BTreeSet::new();
    let mut prefixes = BTreeSet::new();
    for file in files {
        // The i18n crate documents the macros with examples.
        let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let (k, p) = keys_in_source(&text);
        keys.extend(k);
        prefixes.extend(p);
    }
    Ok((keys, prefixes))
}

// ------------------------------------------------------------------ Checks

/// The problems of the catalogues against each other and the keys used.
#[must_use]
pub fn problems(catalogues: &Catalogues, used: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    let source = LANGUAGES[0];
    let empty = BTreeMap::new();
    let all = |lang: &str| -> BTreeMap<String, Entry> {
        catalogues
            .get(lang)
            .unwrap_or(&empty)
            .values()
            .flat_map(|ns| ns.iter().map(|(k, v)| (k.clone(), v.clone())))
            .collect()
    };
    let reference = all(source);
    for lang in LANGUAGES {
        let messages = all(lang);
        let namespaces: BTreeSet<&String> = catalogues
            .get(lang)
            .map_or_else(BTreeSet::new, |n| n.keys().collect());
        let source_namespaces: BTreeSet<&String> = catalogues
            .get(source)
            .map_or_else(BTreeSet::new, |n| n.keys().collect());
        for ns in source_namespaces.difference(&namespaces) {
            out.push(format!("{lang}: namespace `{ns}` is missing"));
        }
        for (id, entry) in &messages {
            if is_empty_value(&entry.value) {
                out.push(format!("{lang}: `{id}` is empty"));
            }
            match reference.get(id) {
                None if lang != source => out.push(format!("{lang}: `{id}` does not exist in {source}")),
                Some(r) if lang != source => {
                    let (a, b) = (fluent_variables(&r.value), fluent_variables(&entry.value));
                    if a != b {
                        out.push(format!(
                            "{lang}: `{id}` uses the variables {b:?}, {source} uses {a:?}"
                        ));
                    }
                }
                _ => {}
            }
        }
        for id in reference.keys().filter(|id| !messages.contains_key(*id)) {
            out.push(format!("{lang}: `{id}` is missing"));
        }
        for key in used.iter().filter(|k| !messages.contains_key(*k)) {
            out.push(format!("{lang}: `{key}` is used by the code but not defined"));
        }
    }
    out
}

/// `cargo xtask i18n-check`. With `--unused`, also lists the keys no Rust
/// code uses yet (informative while the views are being ported).
pub fn check(list_unused: bool) -> Result<(), String> {
    let catalogues = read_catalogues()?;
    let (used, prefixes) = used_keys()?;
    let found = problems(&catalogues, &used);
    if list_unused {
        let defined: BTreeSet<String> = catalogues
            .get(LANGUAGES[0])
            .into_iter()
            .flat_map(|n| n.values().flat_map(|m| m.keys().cloned()))
            .collect();
        let unused: Vec<&String> = defined
            .iter()
            .filter(|k| !used.contains(*k) && !prefixes.iter().any(|p| k.starts_with(p.as_str())))
            .collect();
        println!(
            "{} of {} keys are not used by Rust code yet",
            unused.len(),
            defined.len()
        );
        for key in unused {
            println!("  {key}");
        }
    }
    if found.is_empty() {
        println!("i18n: catalogues are complete in {}", LANGUAGES.join(" and "));
        Ok(())
    } else {
        for problem in &found {
            eprintln!("  {problem}");
        }
        Err(format!("{} translation problem(s)", found.len()))
    }
}

/// `cargo xtask i18n-extract`: adds every key used by the code and defined
/// nowhere to `<namespace>.ftl` of every language, with an empty value, so
/// that `i18n-check` fails until both translations are written.
pub fn extract() -> Result<(), String> {
    let catalogues = read_catalogues()?;
    let (used, _) = used_keys()?;
    let mut added = 0;
    for lang in LANGUAGES {
        let defined: BTreeSet<String> = catalogues
            .get(lang)
            .into_iter()
            .flat_map(|n| n.values().flat_map(|m| m.keys().cloned()))
            .collect();
        for key in used.iter().filter(|k| !defined.contains(*k)) {
            let Some((ns, _)) = key.split_once('-') else {
                return Err(format!("`{key}` has no namespace prefix"));
            };
            let file = locales_dir().join(lang).join(format!("{ns}.ftl"));
            let mut text = fs::read_to_string(&file).unwrap_or_default();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            let _ = writeln!(text, "{key} = {{\"\"}}");
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            added += 1;
        }
    }
    println!("{added} message(s) added; write them in every language, then run `cargo xtask i18n-check`");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_and_arguments() {
        assert_eq!(to_fluent("a-b", "Hello").ok().as_deref(), Some("a-b = Hello\n"));
        assert_eq!(
            to_fluent("a-b", "Open {name} ({count, number})").ok().as_deref(),
            Some("a-b = Open { $name } ({ $count })\n")
        );
    }

    #[test]
    fn plurals_put_exact_values_first_and_other_as_default() {
        let out =
            to_fluent("p", "{count, plural, one {# file} =0 {No file} other {# files}}").unwrap_or_default();
        assert_eq!(
            out,
            "p =\n    { $count ->\n         [0] No file\n         [one] { $count } file\n        *[other] { $count } files\n    }\n"
        );
    }

    #[test]
    fn nested_choices_and_pound_of_the_inner_plural() {
        let icu = "{kind, select, repo {{n, plural, one {# repo} other {# repos}}} other {—}}";
        let parts = parse_icu(icu).unwrap_or_default();
        let mut args = BTreeSet::new();
        icu_arguments(&parts, &mut args);
        assert_eq!(args, BTreeSet::from(["kind".to_string(), "n".to_string()]));
        let out = to_fluent("x", icu).unwrap_or_default();
        assert!(out.contains("[repo] { $n ->"), "{out}");
        assert!(out.contains("*[other] { $n } repos"), "{out}");
    }

    #[test]
    fn apostrophes_quote_braces() {
        let parts = parse_icu("'{path}' is the folder, it''s here, don't").unwrap_or_default();
        assert_eq!(
            parts,
            vec![Part::Text("{path} is the folder, it's here, don't".into())]
        );
        assert_eq!(
            to_fluent("q", "'{path}'").ok().as_deref(),
            Some("q = {\"{\"}path{\"}\"}\n")
        );
    }

    #[test]
    fn spaces_at_the_edges_and_new_lines_survive() {
        assert_eq!(
            to_fluent("s", " a ").ok().as_deref(),
            Some("s = {\" \"}a{\" \"}\n")
        );
        assert_eq!(
            to_fluent("m", "one\n[two]").ok().as_deref(),
            Some("m =\n    one\n    {\"[\"}two]\n")
        );
        assert_eq!(to_fluent("e", "").ok().as_deref(), Some("e = {\"\"}\n"));
    }

    #[test]
    fn invalid_messages_are_refused() {
        assert!(parse_icu("{count, plural, one {x}}").is_err(), "no other");
        assert!(parse_icu("{count, date}").is_err());
        assert!(parse_icu("a }").is_err());
        assert!(parse_icu("{n, plural, offset:1 other {x}}").is_err());
    }

    #[test]
    fn keys_are_found_in_source_and_prefixes_kept_apart() {
        let src = r#"let a = msg!("ui-dialog-close"); msg!("ui-x", n = 1); msg_prefix!("common-errors-"); xmsg!("no");"#;
        let (keys, prefixes) = keys_in_source(src);
        assert_eq!(
            keys,
            BTreeSet::from(["ui-dialog-close".to_string(), "ui-x".to_string()])
        );
        assert_eq!(prefixes, BTreeSet::from(["common-errors-".to_string()]));
    }

    #[test]
    fn the_reader_and_the_checks_find_missing_empty_and_different_messages() {
        let en = read_fluent("# c\na = Hi { $name }\nb =\n    { $n ->\n       *[other] x\n    }\nc = ok\n");
        assert_eq!(
            fluent_variables(&en["b"].value),
            BTreeSet::from(["n".to_string()])
        );
        let fr = read_fluent("a = Salut\nb = {\"\"}\nd = en trop\n");
        let catalogues = Catalogues::from([
            ("en".to_string(), BTreeMap::from([("ns".to_string(), en)])),
            ("fr".to_string(), BTreeMap::from([("ns".to_string(), fr)])),
        ]);
        let found = problems(&catalogues, &BTreeSet::from(["zz".to_string()]));
        let has = |s: &str| found.iter().any(|p| p.contains(s));
        assert!(has("fr: `a` uses the variables"), "{found:?}");
        assert!(has("fr: `b` is empty"));
        assert!(has("fr: `c` is missing"));
        assert!(has("fr: `d` does not exist in en"));
        assert!(has("en: `zz` is used by the code"));
    }
}
