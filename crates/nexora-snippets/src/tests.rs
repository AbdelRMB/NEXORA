//! Tests of the snippets on a migrated database.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock, Id};
use nexora_db::queries::projects::{InsertTagParams, insert_tag};
use nexora_db::{Db, DbResultExt};
use proptest::prelude::*;

use crate::*;

struct Fixture {
    repo: Repository,
    db: Arc<Db>,
    clock: Arc<FakeClock>,
    _dir: tempfile::TempDir,
}

fn open() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_hours(500_000),
    ));
    Fixture {
        repo: Repository::new(db.clone(), clock.clone()),
        db,
        clock,
        _dir: dir,
    }
}

fn draft(title: &str, code: &str) -> Draft {
    Draft {
        title: title.into(),
        code: code.into(),
        ..Draft::default()
    }
}

impl Fixture {
    fn tag(&self, name: &str) -> String {
        let id = Id::new().to_string();
        let params = InsertTagParams {
            id: id.clone(),
            name: name.into(),
            color: None,
        };
        self.db.write(|tx| insert_tag(tx, &params).db()).unwrap();
        id
    }

    fn one(&self, id: &str) -> Snippet {
        let all = self.repo.list().unwrap();
        all.into_iter().find(|s| s.id == id).unwrap()
    }
}

#[test]
fn a_snippet_is_created_changed_used_and_deleted() {
    let f = open();
    let tag = f.tag("serveur");
    let mut d = draft("  Lancer \n le serveur ", "npm run dev\n");
    d.tags = vec![tag];
    let id = f.repo.create(&d).unwrap();
    let s = f.one(&id);
    assert_eq!(
        (s.title.as_str(), s.language.as_str()),
        ("Lancer le serveur", "bash")
    );
    assert_eq!(
        (s.code.as_str(), s.tags[0].name.as_str()),
        ("npm run dev\n", "serveur")
    );
    f.clock.advance(Duration::from_mins(1));
    f.repo.used(&id).unwrap();
    f.repo.set_favorite(&id, true).unwrap();
    d.language = "powershell".into();
    d.tags.clear();
    f.repo.update(&id, &d).unwrap();
    let s = f.one(&id);
    assert_eq!((s.uses, s.favorite, s.language.as_str()), (1, true, "powershell"));
    assert_eq!(s.used_at, Some(s.updated_at));
    assert_eq!(s.tags, []);
    f.repo.delete(&id).unwrap();
    assert_eq!(f.repo.list().unwrap(), []);
    assert_eq!(f.repo.delete(&id).unwrap_err().code(), ErrorCode::NotFound);
    assert_eq!(f.repo.update(&id, &d).unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn what_is_typed_is_checked() {
    let f = open();
    let long = "x".repeat(MAX_CODE + 1);
    for bad in [
        draft(" ", "x"),
        draft("x", " \n"),
        draft("x", &long),
        draft(&"x".repeat(201), "x"),
    ] {
        assert_eq!(
            f.repo.create(&bad).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
    }
    let mut unknown = draft("x", "x");
    unknown.language = "klingon".into();
    assert!(f.repo.create(&unknown).is_err());
}

#[test]
fn categories_are_ordered_and_leave_their_snippets() {
    let f = open();
    let names = || -> Vec<String> {
        let all = f.repo.categories().unwrap();
        all.into_iter().map(|c| c.name).collect()
    };
    let a = f.repo.create_category("Git").unwrap();
    f.repo.create_category("SQL").unwrap();
    let c = f.repo.create_category("Docker").unwrap();
    assert_eq!(names(), ["Git", "SQL", "Docker"]);
    f.repo.move_category(&c, true).unwrap();
    f.repo.move_category(&a, true).unwrap();
    assert_eq!(names(), ["Git", "Docker", "SQL"]);
    f.repo.move_category(&a, false).unwrap();
    assert_eq!(names(), ["Docker", "Git", "SQL"]);
    let taken = f.repo.create_category("git").unwrap_err();
    assert_eq!(taken.code(), ErrorCode::Conflict);
    assert!(f.repo.rename_category(&a, "sql").is_err());
    f.repo.rename_category(&a, "GIT").unwrap();
    let id = f.repo.create(&draft("x", "x")).unwrap();
    f.repo.file(&id, Some(&a)).unwrap();
    assert_eq!(f.one(&id).category_id, Some(a.clone()));
    f.repo.delete_category(&a).unwrap();
    assert_eq!(f.one(&id).category_id, None);
}

#[test]
fn every_word_is_searched_everywhere() {
    let s = Snippet {
        title: "Annuler le commit".into(),
        description: "Garde les fichiers".into(),
        language: "bash".into(),
        code: "git reset --SOFT HEAD~1".into(),
        ..Snippet::default()
    };
    let has = |text: &str| {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        s.has(&words)
    };
    assert!(has("") && has("COMMIT soft") && has("bash fichiers"));
    assert!(!has("commit hard"));
}

/// What an exchange keeps of a library.
fn kept(f: &Fixture) -> Vec<(Snippet, Option<String>)> {
    let categories = f.repo.categories().unwrap();
    let list = f.repo.list().unwrap();
    list.into_iter()
        .map(|mut s| {
            let category = s.category_id.take();
            let name = categories.iter().find(|c| Some(&c.id) == category.as_ref());
            s.id = String::new();
            for t in &mut s.tags {
                t.id = String::new();
            }
            (s, name.map(|c| c.name.clone()))
        })
        .collect()
}

#[test]
fn an_export_gives_the_same_library_back() {
    let from = open();
    let tag = from.tag("Été");
    let git = from.repo.create_category("Git").unwrap();
    from.repo.create_category("Vide").unwrap();
    let mut d = draft("Annuler", "git reset --soft HEAD~1\r\n");
    d.description = "Le dernier commit".into();
    d.tags = vec![tag];
    d.category_id = Some(git);
    let id = from.repo.create(&d).unwrap();
    from.repo.used(&id).unwrap();
    from.repo.set_favorite(&id, true).unwrap();
    from.repo.create(&draft("Autre", "SELECT 1")).unwrap();
    let text = from.repo.export().unwrap();

    let to = open();
    let library = Library::parse(&text).unwrap();
    assert_eq!((library.len(), library.tags()), (2, vec!["Été".to_string()]));
    let tags = HashMap::from([("été".to_string(), to.tag("Été"))]);
    let done = to.repo.import(&library, Duplicates::Skip, &tags).unwrap();
    assert_eq!((done.added, done.replaced), (2, 0));
    assert_eq!(kept(&to), kept(&from));
    let names = |f: &Fixture| {
        f.repo
            .categories()
            .unwrap()
            .into_iter()
            .map(|c| c.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&to), names(&from));
    assert_eq!(to.repo.export().unwrap(), text);
}

#[test]
fn snippets_already_there_are_kept_replaced_or_doubled() {
    let f = open();
    let id = f.repo.create(&draft("Un", "echo a")).unwrap();
    let text = f.repo.export().unwrap().replace("echo a", "echo b");
    let library = Library::parse(&text).unwrap();
    let plan = library.plan(&f.repo.list().unwrap());
    assert_eq!((plan.new, plan.duplicates), (0, 1));
    let tags = HashMap::new();
    f.repo.import(&library, Duplicates::Skip, &tags).unwrap();
    assert_eq!(f.one(&id).code, "echo a");
    let done = f.repo.import(&library, Duplicates::Replace, &tags).unwrap();
    assert_eq!((done.added, done.replaced), (0, 1));
    assert_eq!(f.one(&id).code, "echo b");
    f.repo.import(&library, Duplicates::Both, &tags).unwrap();
    assert_eq!(f.repo.list().unwrap().len(), 2);
}

#[test]
fn a_wrong_file_says_what_is_wrong() {
    let field = |text: &str| {
        let e = Library::parse(text).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument);
        format!("{e:?}")
    };
    assert!(field("hello").contains("format"));
    assert!(field(r#"{"format":"other","version":1,"snippets":[]}"#).contains("format"));
    assert!(field(r#"{"format":"nexora.snippets","version":2,"snippets":[]}"#).contains("version"));
    let empty =
        r#"{"format":"nexora.snippets","version":1,"snippets":[{"title":"a","code":"x"},{"title":"b"}]}"#;
    let told = field(empty);
    assert!(told.contains("code") && told.contains("index"), "{told}");
    // Unknown fields and languages do not stop an import.
    let other = r#"{"format":"nexora.snippets","version":1,"new":1,"snippets":[{"title":"a","code":"x","language":"klingon"}]}"#;
    assert_eq!(Library::parse(other).unwrap().len(), 1);
}

#[test]
fn languages_are_guessed() {
    for (code, language) in [
        ("fn main() {\n    println!(\"a\");\n}", "rust"),
        ("const a = 1;\nconsole.log(a === 2);", "javascript"),
        (
            "interface User {\n  name: string;\n  age: number;\n}",
            "typescript",
        ),
        ("def add(a, b):\n    return a + b\n\nprint(add(1, 2))", "python"),
        (
            "public class A {\n  public static void main(String[] a) { System.out.println(1); }\n}",
            "java",
        ),
        ("using System;\nConsole.WriteLine(\"a\");", "cs"),
        (
            "package main\n\nfunc main() {\n\tx := 1\n\tfmt.Println(x)\n}",
            "go",
        ),
        ("#include <iostream>\nint main() { std::cout << 1; }", "cpp"),
        ("#include <stdio.h>\nint main(void) { printf(\"a\"); }", "c"),
        ("<?php echo 1;", "php"),
        ("SELECT id FROM users\nWHERE name = 'a'\nORDER BY id", "sql"),
        ("select * from t", "sql"),
        (
            "Get-ChildItem -Path . | Where-Object { $_.Length -gt 1 }",
            "powershell",
        ),
        ("git reset --soft HEAD~1", "bash"),
        ("#!/usr/bin/env python3\nx = 1", "python"),
        ("docker compose up -d", "bash"),
        ("@echo off\nset A=1", "bat"),
        (
            "FROM node:22\nWORKDIR /app\nCOPY . .\nCMD [\"node\"]",
            "dockerfile",
        ),
        (".a {\n  color: red;\n  padding: 4px;\n}", "css"),
        ("<!DOCTYPE html>\n<html></html>", "html"),
        ("<div class=\"a\">b</div>", "html"),
        ("<?xml version=\"1.0\"?><a/>", "xml"),
        ("<project><a>1</a></project>", "xml"),
        ("{\"a\": [1, 2]}", "json"),
        ("[package]\nname = \"a\"\nedition = \"2024\"", "toml"),
        ("[core]\neditor = vim\nautocrlf = true2", "ini"),
        ("name: CI\non:\n  push:\n    branches: main", "yaml"),
        ("diff --git a/a b/a\n--- a/a\n+++ b/a", "diff"),
        ("# Titre\n\n## Partie\n\n- [ ] faire", "markdown"),
        ("Bonjour, ceci est un texte.", "text"),
        ("x", "text"),
        ("", "text"),
    ] {
        assert_eq!(detect(code), language, "{code}");
    }
}

#[test]
fn snippets_from_elsewhere_are_checked() {
    let draft = |title: &str, language: &str, code: &str| Draft {
        title: title.into(),
        language: language.into(),
        code: code.into(),
        ..Draft::default()
    };
    let f = open();
    f.repo.create(&draft("retry.rs", "rust", "old")).unwrap();
    let (library, left_out) = Library::of(vec![
        draft("retry.rs", "rust", "fn retry() {}"),
        draft("notes.xyz", "no such language", "text"),
        draft("empty.txt", "text", ""),
    ]);
    assert_eq!((library.len(), left_out), (2, 1));
    let plan = library.plan(&f.repo.list().unwrap());
    assert_eq!((plan.new, plan.duplicates), (1, 1));
    let done = f
        .repo
        .import(&library, Duplicates::Replace, &HashMap::new())
        .unwrap();
    assert_eq!((done.added, done.replaced), (1, 1));
    let list = f.repo.list().unwrap();
    assert_eq!(list.iter().filter(|s| s.code == "fn retry() {}").count(), 1);
    assert!(list.iter().all(|s| s.created_at > 0 && s.created_at < i64::MAX));
}

proptest! {
    #[test]
    fn any_text_has_a_known_language(code in "(?s).{0,300}") {
        let language = detect(&code);
        prop_assert!(LANGUAGES.iter().any(|(l, _)| *l == language));
    }

    #[test]
    fn any_file_is_read_or_refused(text in "(?s).{0,200}") {
        let _ = Library::parse(&text);
    }
}

#[test]
fn a_snippet_goes_to_another_computer() {
    let (here, there) = (open(), open());
    let shell = here.repo.create_category("Shell").unwrap();
    let new = Draft {
        category_id: Some(shell),
        ..draft("List", "ls -la")
    };
    let id = here.repo.create(&new).unwrap();
    let mut sent = here.repo.outgoing(None).unwrap().remove(0);
    assert_eq!(sent.snippet.category, "Shell");
    sent.snippet.tags = vec![("blue".into(), "#0000ff".into())];
    there.repo.receive(&id, None, &sent.snippet, 50).unwrap();
    there.repo.used(&id).unwrap();
    sent.updated_at = 50;
    assert_eq!(there.repo.outgoing(None).unwrap(), [sent.clone()]);

    // A category renamed there is renamed here; its uses here are kept.
    sent.snippet.category = "Terminal".into();
    there.repo.receive(&id, None, &sent.snippet, 60).unwrap();
    let names: Vec<_> = there
        .repo
        .categories()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["Terminal"]);
    assert_eq!(there.repo.list().unwrap()[0].uses, 1);

    let mut wrong = sent.snippet.clone();
    wrong.language = "nope".into();
    let refused = there.repo.receive(&id, None, &wrong, 70).unwrap_err();
    assert_eq!(refused.code(), ErrorCode::InvalidArgument);
    there.repo.forget(&id).unwrap();
    assert_eq!(there.repo.outgoing(None).unwrap(), []);
}
