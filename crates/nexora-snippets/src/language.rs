//! The languages of the snippets, and how one is guessed from the code.

/// No language: plain text.
pub const TEXT: &str = "text";

/// Every language: its code, and its name (a proper noun, the same in every
/// language of the application; empty for plain text).
pub const LANGUAGES: [(&str, &str); 29] = [
    (TEXT, ""),
    ("bash", "Bash"),
    ("bat", "Batch"),
    ("c", "C"),
    ("cpp", "C++"),
    ("cs", "C#"),
    ("css", "CSS"),
    ("diff", "Diff"),
    ("dockerfile", "Dockerfile"),
    ("go", "Go"),
    ("html", "HTML"),
    ("ini", "INI"),
    ("java", "Java"),
    ("javascript", "JavaScript"),
    ("json", "JSON"),
    ("kotlin", "Kotlin"),
    ("lua", "Lua"),
    ("markdown", "Markdown"),
    ("php", "PHP"),
    ("powershell", "PowerShell"),
    ("python", "Python"),
    ("ruby", "Ruby"),
    ("rust", "Rust"),
    ("sql", "SQL"),
    ("swift", "Swift"),
    ("toml", "TOML"),
    ("typescript", "TypeScript"),
    ("xml", "XML"),
    ("yaml", "YAML"),
];

/// Bytes read to guess a language.
const READ: usize = 20_000;

/// The code of a known language, whatever the case.
#[must_use]
pub fn known(language: &str) -> Option<&'static str> {
    let wanted = language.trim();
    LANGUAGES
        .iter()
        .find(|(code, name)| {
            code.eq_ignore_ascii_case(wanted) || (!name.is_empty() && name.eq_ignore_ascii_case(wanted))
        })
        .map(|(code, _)| *code)
}

/// The name of a language; empty for plain text and unknown ones.
#[must_use]
pub fn name(language: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(code, _)| *code == language)
        .map_or("", |(_, name)| *name)
}

/// What tells a language, and how surely. A mark that starts with `^` is at
/// the start of a line, the spaces before it ignored.
const MARKS: &[(&str, &[(&str, u32)])] = &[
    (
        "rust",
        &[
            ("^fn ", 3),
            ("^pub fn ", 5),
            ("^let mut ", 5),
            ("^impl ", 4),
            ("^use std::", 6),
            ("println!(", 6),
            ("^#[derive", 6),
            (".unwrap()", 4),
            ("&str", 3),
            ("^match ", 1),
            ("::new(", 2),
            ("^mod ", 2),
            ("-> Result<", 5),
        ],
    ),
    (
        "typescript",
        &[
            ("^interface ", 3),
            (": string", 4),
            (": number", 4),
            (": boolean", 4),
            ("^export type ", 5),
            ("^type ", 1),
            ("^import type ", 6),
            (" as const", 4),
            ("Promise<", 3),
            ("^const ", 1),
            ("=> ", 1),
            ("^enum ", 1),
        ],
    ),
    (
        "javascript",
        &[
            ("^const ", 2),
            ("^let ", 2),
            ("^var ", 2),
            ("=> ", 2),
            ("console.log(", 5),
            ("^function ", 3),
            ("require(", 3),
            ("^export default ", 4),
            ("^import ", 1),
            ("===", 3),
            ("document.", 4),
            ("^async function", 4),
            ("await ", 1),
        ],
    ),
    (
        "python",
        &[
            ("^def ", 4),
            ("^elif ", 5),
            ("^import ", 2),
            ("^from ", 2),
            ("print(", 2),
            ("self.", 2),
            ("__name__", 6),
            ("^except", 3),
            ("None", 1),
            ("^with ", 2),
            ("^class ", 1),
            ("lambda ", 2),
            ("^if __", 5),
        ],
    ),
    (
        "java",
        &[
            ("^public class ", 5),
            ("^public static void main", 8),
            ("System.out.", 7),
            ("^import java", 7),
            ("^package ", 2),
            ("^private ", 1),
            ("^@Override", 5),
            ("new ArrayList", 4),
            ("final ", 1),
        ],
    ),
    (
        "cs",
        &[
            ("^using System", 7),
            ("^namespace ", 4),
            ("Console.Write", 7),
            ("^public class ", 2),
            ("^var ", 1),
            ("{ get; set; }", 6),
            ("async Task", 5),
            ("^private readonly ", 4),
            (" => ", 1),
            ("string ", 1),
        ],
    ),
    (
        "kotlin",
        &[
            ("^fun ", 5),
            ("^val ", 4),
            ("^data class ", 6),
            ("println(", 2),
            ("^companion object", 6),
            ("^override fun ", 6),
            (": Int", 1),
        ],
    ),
    (
        "swift",
        &[
            ("^func ", 2),
            ("^import Swift", 7),
            ("^import UIKit", 7),
            ("^guard let ", 6),
            ("^if let ", 3),
            ("^let ", 1),
            ("^@State", 6),
            ("^struct ", 1),
        ],
    ),
    (
        "go",
        &[
            ("^package ", 4),
            ("^func ", 4),
            (" := ", 4),
            ("fmt.", 4),
            ("^import (", 4),
            ("if err != nil", 7),
            ("^defer ", 4),
        ],
    ),
    (
        "cpp",
        &[
            ("std::", 4),
            ("^#include <iostream", 7),
            ("^#include ", 3),
            ("^using namespace ", 6),
            ("cout <<", 6),
            ("^template<", 5),
            ("^template <", 5),
            ("nullptr", 4),
            ("^class ", 1),
        ],
    ),
    (
        "c",
        &[
            ("^#include ", 4),
            ("^#define ", 3),
            ("printf(", 3),
            ("^int main(", 5),
            ("malloc(", 4),
            ("^typedef ", 4),
            ("^struct ", 2),
            ("->", 1),
            ("NULL", 2),
        ],
    ),
    (
        "php",
        &[
            ("<?php", 10),
            ("^$", 1),
            ("->", 1),
            ("echo ", 1),
            ("^public function ", 5),
            ("^namespace App", 5),
            ("$this->", 6),
        ],
    ),
    (
        "ruby",
        &[
            ("^def ", 2),
            ("^end", 3),
            ("^puts ", 4),
            ("^require '", 4),
            (".each do", 6),
            ("^attr_", 6),
            ("do |", 5),
            ("^module ", 2),
        ],
    ),
    (
        "lua",
        &[
            ("^local ", 5),
            ("^function ", 1),
            ("^end", 2),
            (" then", 1),
            ("elseif ", 3),
            ("..", 1),
            ("nil", 1),
            ("^local function ", 4),
        ],
    ),
    (
        "sql",
        &[
            ("^select ", 5),
            ("^insert into ", 6),
            ("^update ", 2),
            ("^delete from ", 6),
            ("^create table ", 7),
            (" from ", 1),
            ("^where ", 4),
            ("^alter table ", 7),
            ("^left join ", 5),
            ("^inner join ", 5),
            ("^join ", 3),
            ("^order by ", 5),
            ("^group by ", 5),
            ("^create index ", 7),
        ],
    ),
    (
        "powershell",
        &[
            ("^get-", 4),
            ("^set-", 3),
            ("^new-", 3),
            ("^remove-", 3),
            ("^param(", 4),
            ("^param (", 4),
            ("^write-host", 7),
            ("^write-output", 7),
            ("| where-object", 7),
            ("| foreach-object", 7),
            ("| select-object", 7),
            ("$env:", 6),
            ("^$", 2),
            (" -eq ", 3),
            ("$_", 4),
            (" -path ", 3),
        ],
    ),
    (
        "bash",
        &[
            ("^sudo ", 5),
            ("^echo ", 3),
            ("^export ", 3),
            ("^fi", 3),
            ("^done", 3),
            ("^if [", 5),
            ("^then", 2),
            ("^cd ", 3),
            ("$(", 2),
            ("^git ", 4),
            ("^npm ", 4),
            ("^cargo ", 4),
            ("^docker ", 4),
            ("^curl ", 5),
            ("| grep ", 5),
            ("^apt", 4),
            ("^mkdir ", 3),
            ("^for ", 1),
            ("; do", 4),
            ("^chmod ", 5),
            ("^ssh ", 5),
            ("^kubectl ", 5),
            ("&& ", 1),
            ("^pnpm ", 4),
            ("^yarn ", 4),
            ("^pip ", 4),
            ("^ls", 2),
            ("${", 1),
            ("^rm ", 3),
        ],
    ),
    (
        "bat",
        &[
            ("^@echo off", 9),
            ("^rem ", 4),
            ("^setlocal", 7),
            ("^goto ", 4),
            ("errorlevel", 5),
            ("^set ", 2),
            ("%~", 5),
            ("^if exist ", 5),
            ("^pause", 3),
        ],
    ),
    (
        "dockerfile",
        &[
            ("^from ", 3),
            ("^run ", 4),
            ("^copy ", 4),
            ("^cmd [", 6),
            ("^entrypoint ", 6),
            ("^workdir ", 6),
            ("^expose ", 5),
            ("^env ", 2),
        ],
    ),
    (
        "css",
        &[
            ("^@media", 6),
            ("px;", 4),
            ("^color:", 4),
            ("^display:", 5),
            ("^margin", 4),
            ("^padding", 4),
            ("^background", 4),
            ("^.", 1),
            ("^:root", 6),
            ("var(--", 5),
            ("rem;", 3),
        ],
    ),
    (
        "markdown",
        &[
            ("^# ", 2),
            ("^## ", 5),
            ("^### ", 5),
            ("^- [ ] ", 6),
            ("```", 5),
            ("](http", 5),
            ("^> ", 2),
            ("^- ", 1),
            ("**", 1),
        ],
    ),
];

fn count(text: &str, mark: &str) -> u32 {
    let found = match mark.strip_prefix('^') {
        Some(start) => text.lines().filter(|l| l.trim_start().starts_with(start)).count(),
        None => text.matches(mark).count(),
    };
    // Said again and again, a mark tells no more.
    u32::try_from(found.min(3)).unwrap_or(3)
}

/// Languages whose words are written in any case.
fn any_case(language: &str) -> bool {
    matches!(language, "sql" | "powershell" | "bat" | "dockerfile" | "css")
}

/// `key = value` lines, with sections: TOML or INI; `key: value`: YAML.
fn settings(text: &str) -> Option<&'static str> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(['#', ';']))
        .collect();
    let key = |k: &str| {
        !k.is_empty()
            && k.trim()
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '"' | '\''))
    };
    let of = |ok: &dyn Fn(&str) -> bool| !lines.is_empty() && lines.iter().all(|l| ok(l));
    let section = |l: &str| l.starts_with('[') && l.ends_with(']');
    if of(&|l| section(l) || l.split_once('=').is_some_and(|(k, _)| key(k))) {
        let toml = lines.iter().any(|l| {
            l.split_once('=').is_some_and(|(_, v)| {
                let v = v.trim();
                v.starts_with(['"', '[', '{']) || v == "true" || v == "false"
            })
        });
        // A single `a = 1` could be anything.
        return (lines.iter().any(|l| section(l)) || lines.len() > 1).then_some(if toml {
            "toml"
        } else {
            "ini"
        });
    }
    let entry = |l: &str| {
        let l = l.strip_prefix("- ").unwrap_or(l);
        l.strip_suffix(':').is_some_and(key) || l.split_once(": ").is_some_and(|(k, _)| key(k))
    };
    let item = |l: &str| l.starts_with("- ") || l == "---";
    (of(&|l| entry(l) || item(l)) && lines.iter().filter(|l| entry(l)).count() > 1).then_some("yaml")
}

fn script(first: &str) -> Option<&'static str> {
    let line = first.strip_prefix("#!")?;
    [
        ("python", "python"),
        ("node", "javascript"),
        ("deno", "typescript"),
        ("ruby", "ruby"),
        ("pwsh", "powershell"),
        ("php", "php"),
        ("lua", "lua"),
        ("sh", "bash"),
    ]
    .into_iter()
    .find(|(program, _)| line.contains(program))
    .map(|(_, language)| language)
}

fn markup(text: &str, lower: &str) -> Option<&'static str> {
    if !text.starts_with('<') {
        return None;
    }
    if lower.starts_with("<?php") {
        return Some("php");
    }
    if lower.starts_with("<?xml") {
        return Some("xml");
    }
    let html = [
        "<!doctype html",
        "<html",
        "<div",
        "<p",
        "<a",
        "<span",
        "<ul",
        "<head",
        "<body",
        "<script",
        "<h1",
        "<img",
        "<button",
        "<form",
        "<table",
    ];
    let is = |tag: &str| {
        lower
            .strip_prefix(tag)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-'))
    };
    if html.iter().any(|tag| is(tag)) {
        return Some("html");
    }
    text.ends_with('>').then_some("xml")
}

/// The language of `code`, or [`TEXT`] when nothing tells it.
#[must_use]
pub fn detect(code: &str) -> &'static str {
    let mut end = code.len().min(READ);
    while !code.is_char_boundary(end) {
        end -= 1;
    }
    let text = code[..end].trim();
    let lower = text.to_lowercase();
    if text.is_empty() {
        return TEXT;
    }
    if let Some(language) = script(text.lines().next().unwrap_or_default()).or_else(|| markup(text, &lower)) {
        return language;
    }
    if text.starts_with(['{', '['])
        && end == code.len()
        && serde_json::from_str::<serde::de::IgnoredAny>(text).is_ok()
    {
        return "json";
    }
    if text.starts_with("diff --git ") || (text.starts_with("--- ") && text.contains("\n@@ -")) {
        return "diff";
    }
    if let Some(language) = settings(text) {
        return language;
    }
    let mut best = (0, TEXT);
    for (language, marks) in MARKS {
        let text = if any_case(language) { &lower } else { text };
        let score: u32 = marks
            .iter()
            .map(|(mark, weight)| count(text, mark) * weight)
            .sum();
        // The first of equals: the most likely one.
        if score > best.0 {
            best = (score, language);
        }
    }
    if best.0 >= 3 { best.1 } else { TEXT }
}
