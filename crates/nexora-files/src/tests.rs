use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use nexora_core::ErrorCode;
use proptest::prelude::*;

use crate::list::{is_heavy, is_program, parent_of};
use crate::preview::decode;
use crate::*;

struct Project {
    dir: tempfile::TempDir,
    root: Root,
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// A project next to a file it may not read.
fn project() -> Project {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    write(&app.join("src/main.rs"), "fn main() {}\n");
    write(&app.join("README.md"), "# App\n");
    write(&app.join(".env"), "A=1\n");
    write(&app.join(".git/config"), "[core]\n");
    write(&app.join("node_modules/x/index.js"), "x");
    write(&dir.path().join("outside/secret.txt"), "secret");
    let root = Root::new(&app.to_string_lossy()).unwrap();
    Project { dir, root }
}

impl Project {
    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        write(&self.root.path().join(path), bytes);
    }

    fn names(&self, rel: &str) -> Vec<String> {
        let listing = self.root.list(rel).unwrap();
        listing.entries.into_iter().map(|e| e.name).collect()
    }
}

#[test]
fn a_folder_is_listed_folders_first() {
    let p = project();
    p.write("b.txt", "12345");
    p.write("A.txt", "");
    assert_eq!(
        p.names(""),
        ["node_modules", "src", ".env", "A.txt", "b.txt", "README.md"]
    );
    let src = p.root.list("src/").unwrap().entries;
    assert_eq!((src[0].path.as_str(), src[0].size), ("src/main.rs", 13));
    assert_eq!(
        (src[0].kind, src[0].link, src[0].hidden),
        (Kind::File, None, false)
    );
    assert!(src[0].modified > 0);
    let all = p.root.list("").unwrap().entries;
    assert!(all.iter().any(|e| e.name == ".env" && e.hidden));
    assert_eq!(p.root.list("gone").unwrap_err().code(), ErrorCode::PathNotFound);
    assert!(is_heavy("Node_Modules") && !is_heavy("src"));
    assert_eq!((parent_of("a/b/c"), parent_of("a")), ("a/b", ""));
}

#[test]
fn nothing_outside_of_the_project_is_read() {
    let p = project();
    let secret = p.dir.path().join("outside").join("secret.txt");
    for path in [
        "..",
        "../outside/secret.txt",
        "src/../../outside/secret.txt",
        r"src\..\..\outside\secret.txt",
        r"\outside",
        "/outside",
        "src/main.rs:stream",
        secret.to_str().unwrap(),
    ] {
        assert!(p.root.list(path).is_err(), "{path} listed");
        assert!(p.root.preview(path).is_err(), "{path} read");
        assert!(p.root.shown_path(path).is_err(), "{path} shown");
    }
}

#[cfg(windows)]
#[test]
fn links_are_followed_only_inside_the_project() {
    let p = project();
    let make = |target: &Path, name: &str| {
        nexora_platform::junction::create(target, &p.root.path().join(name)).unwrap();
    };
    make(&p.dir.path().join("outside"), "out");
    make(&p.root.path().join("src"), "in");
    make(&p.dir.path().join("nowhere"), "lost");
    make(Path::new(r"\\server.invalid\share"), "far");
    let listing = p.root.list("").unwrap().entries;
    let of = |name: &str| {
        let e = listing.iter().find(|e| e.name == name).unwrap();
        (e.kind, e.link)
    };
    assert_eq!(of("out"), (Kind::File, Some(Link::Outside)));
    assert_eq!(of("in"), (Kind::Folder, Some(Link::Inside)));
    assert_eq!(of("lost"), (Kind::File, Some(Link::Broken)));
    assert_eq!(of("far"), (Kind::File, Some(Link::Outside)));
    assert_eq!(p.names("in"), ["main.rs"]);
    let found = ["in/main.rs", "out/a/b.txt", "src/main.rs", "top.txt"].map(String::from);
    assert_eq!(p.root.without_linked(found.to_vec()), ["src/main.rs", "top.txt"]);
    for path in ["out", "out/secret.txt"] {
        assert_eq!(p.root.list(path).unwrap_err().code(), ErrorCode::PathOutsideRoot);
        assert_eq!(
            p.root.preview(path).unwrap_err().code(),
            ErrorCode::PathOutsideRoot
        );
    }
    // Followed once by the tree, never by the search.
    assert_eq!(
        p.root.walk(&|| false).unwrap(),
        [".env", "README.md", "far", "lost", "out", "src/main.rs"]
    );
}

#[test]
fn a_very_large_folder_is_cut() {
    let p = project();
    let big = p.root.path().join("big");
    fs::create_dir(&big).unwrap();
    for i in 0..MAX_ENTRIES + 5 {
        fs::File::create(big.join(format!("{i}.txt"))).unwrap();
    }
    let listing = p.root.list("big").unwrap();
    assert_eq!((listing.entries.len(), listing.truncated), (MAX_ENTRIES, true));
}

#[test]
fn a_text_is_read_in_its_encoding() {
    let p = project();
    let show = |bytes: &[u8]| {
        p.write("t.txt", bytes);
        match p.root.preview("t.txt").unwrap().content {
            Content::Text { text, encoding, .. } => (text, encoding.name()),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(show("é €".as_bytes()), ("é €".into(), "UTF-8"));
    assert_eq!(show(b"\xef\xbb\xbfhi"), ("hi".into(), "UTF-8 BOM"));
    assert_eq!(show(b"\xff\xfeh\0i\0"), ("hi".into(), "UTF-16 LE"));
    assert_eq!(show(b"\xfe\xff\0h\0i"), ("hi".into(), "UTF-16 BE"));
    assert_eq!(show(b"caf\xe9 \x80"), ("café €".into(), "Windows-1252"));
    assert_eq!(show(b""), (String::new(), "UTF-8"));
}

#[test]
fn binary_and_long_files_are_recognised() {
    let p = project();
    p.write("a.bin", [1, 2, 0, 3]);
    assert_eq!(p.root.preview("a.bin").unwrap().content, Content::Binary);
    // Long: the start only, whole lines, a character cut in two or not.
    let line = "é".repeat(50) + "\n";
    let long = line.repeat(usize::try_from(MAX_TEXT).unwrap() / line.len() + 10);
    p.write("long.txt", &long);
    let preview = p.root.preview("long.txt").unwrap();
    assert_eq!(preview.size, long.len() as u64);
    let Content::Text {
        text,
        partial,
        encoding,
    } = preview.content
    else {
        panic!("not a text");
    };
    assert!(partial && encoding == Encoding::Utf8);
    assert!(text.len() as u64 <= MAX_TEXT && text.ends_with('\n') && long.starts_with(&text));
    assert_eq!(p.root.preview("src").unwrap_err().code(), {
        // Windows refuses to open a folder as a file.
        if cfg!(windows) {
            ErrorCode::PathAccessDenied
        } else {
            ErrorCode::PathInvalid
        }
    });
}

#[test]
fn images_are_known_by_their_content() {
    let p = project();
    p.write("a.png", b"\x89PNG\r\n\x1a\nrest");
    let Content::Image { kind, bytes, source } = p.root.preview("a.png").unwrap().content else {
        panic!("not an image");
    };
    assert_eq!((kind, bytes.len(), source), (ImageKind::Png, 12, None));
    p.write("fake.png", "text");
    assert!(matches!(
        p.root.preview("fake.png").unwrap().content,
        Content::Text { .. }
    ));
    let big = fs::File::create(p.root.path().join("big.jpg")).unwrap();
    std::io::Write::write_all(&mut &big, b"\xff\xd8\xff").unwrap();
    big.set_len(MAX_IMAGE + 1).unwrap();
    assert_eq!(p.root.preview("big.jpg").unwrap().content, Content::TooLarge);
}

#[test]
fn a_drawing_runs_nothing_and_reads_no_other_file() {
    let p = project();
    // The same red square, embedded or named by its path.
    let red = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>"#;
    p.write("red.svg", red);
    let picture = |text: &str| {
        p.write("d.svg", text);
        match p.root.preview("d.svg").unwrap().content {
            Content::Image {
                kind: ImageKind::Png,
                bytes,
                source: Some(source),
            } => {
                assert_eq!(source, text);
                bytes
            }
            other => panic!("{other:?}"),
        }
    };
    let empty = picture(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#);
    assert_ne!(picture(red), empty);
    let named = p.root.path().join("red.svg").to_string_lossy().replace('\\', "/");
    for href in [
        "red.svg",
        &named,
        "file:///C:/x.png",
        "//server.invalid/share/x.png",
    ] {
        let drawing = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" onload="alert(1)"><script>alert(1)</script><image href="{href}" width="10" height="10"/></svg>"#
        );
        assert_eq!(picture(&drawing), empty, "{href} was read");
    }
    p.write("broken.svg", "<svg><");
    assert!(matches!(
        p.root.preview("broken.svg").unwrap().content,
        Content::Text { .. }
    ));
}

#[test]
fn programs_are_known() {
    for name in ["a.exe", "a.BAT", "x.y.ps1", "a.js", "a.lnk", "a.msi", "a.vbs"] {
        assert!(is_program(name), "{name}");
    }
    for name in ["a.txt", "exe", "a.png", "README", "a.exe.txt"] {
        assert!(!is_program(name), "{name}");
    }
}

#[test]
fn changes_are_told_by_folder() {
    let p = project();
    let (tx, rx) = mpsc::channel();
    let watcher = Watcher::new(&p.root, Duration::from_millis(100), move |folders| {
        let _ = tx.send(folders);
    })
    .unwrap();
    p.write("src/new.rs", "x");
    p.write("node_modules/x/other.js", "x");
    p.write(".git/index", "x");
    let mut told = std::collections::BTreeSet::new();
    while let Ok(folders) = rx.recv_timeout(Duration::from_secs(if told.is_empty() { 10 } else { 1 })) {
        told.extend(folders.unwrap());
    }
    assert!(told.contains("src"), "{told:?}");
    assert!(
        !told
            .iter()
            .any(|f| f.contains("node_modules") || f.contains(".git")),
        "{told:?}"
    );
    // The rules of git: any folder may be shown otherwise.
    p.write(".gitignore", "*.log");
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), None);
    while rx.recv_timeout(Duration::from_millis(400)).is_ok() {}
    drop(watcher);
    p.write("src/late.rs", "x");
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
}

#[test]
fn favorites_are_kept_by_project() {
    let dir = tempfile::tempdir().unwrap();
    let db = std::sync::Arc::new(nexora_db::Db::open(&dir.path().join("n.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    let ids = [
        nexora_core::Id::new().to_string(),
        nexora_core::Id::new().to_string(),
    ];
    db.write(|tx| {
        for id in &ids {
            tx.execute(
                "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at) VALUES (?1, 'p', ?1, ?1, 'manual', 1, 1)",
                [id],
            )
            .map_err(nexora_core::AppError::internal)?;
        }
        Ok(())
    })
    .unwrap();
    let favorites = Favorites::new(db, std::sync::Arc::new(nexora_core::SystemClock));
    for path in ["src/main.rs", "README.md", "README.md"] {
        favorites.set(&ids[0], path, true).unwrap();
    }
    assert_eq!(favorites.list(&ids[0]).unwrap(), ["README.md", "src/main.rs"]);
    assert_eq!(favorites.list(&ids[1]).unwrap().len(), 0);
    favorites.set(&ids[0], "README.md", false).unwrap();
    assert_eq!(favorites.list(&ids[0]).unwrap(), ["src/main.rs"]);
    assert_eq!(
        favorites.list("x").unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
}

proptest! {
    #[test]
    fn fuzz_decoding_never_fails(bytes in proptest::collection::vec(any::<u8>(), 0..300), partial: bool) {
        if let Some((text, _)) = decode(&bytes, partial) {
            prop_assert!(text.len() <= bytes.len() * 3);
        }
    }

    #[test]
    fn fuzz_paths_never_leave_the_project(rel in r"[a-z./\\: ]{0,24}") {
        let dir = tempfile::tempdir().unwrap();
        let root = Root::new(&dir.path().to_string_lossy()).unwrap();
        if let Ok(path) = root.resolve(&rel) {
            prop_assert!(path.starts_with(root.path()));
        }
    }
}

#[test]
fn a_file_is_opened_and_saved_as_it_was_written() {
    let p = project();
    let encodings = [
        (b"caf\xc3\xa9\n".to_vec(), Encoding::Utf8),
        (b"\xef\xbb\xbfcaf\xc3\xa9\n".to_vec(), Encoding::Utf8Bom),
        (b"\xff\xfec\0a\0f\0\xe9\0".to_vec(), Encoding::Utf16Le),
        (b"\xfe\xff\0c\0a\0f\0\xe9".to_vec(), Encoding::Utf16Be),
        (b"caf\xe9 \x80\r\n".to_vec(), Encoding::Windows1252),
    ];
    for (bytes, encoding) in encodings {
        p.write("x.txt", &bytes);
        let opened = p.root.open("x.txt").unwrap();
        assert_eq!(opened.encoding, encoding);
        assert!(!opened.read_only);
        let stamp = p
            .root
            .save("x.txt", &opened.text, encoding, Some(opened.stamp))
            .unwrap();
        assert_eq!(
            fs::read(p.root.path().join("x.txt")).unwrap(),
            bytes,
            "{encoding:?}"
        );
        assert_eq!(stamp, p.root.stamp("x.txt").unwrap());
    }
    // Windows-1252 cannot write every character.
    let bad = p
        .root
        .save("x.txt", "日本", Encoding::Windows1252, None)
        .unwrap_err();
    assert_eq!(bad.params()["field"], "encoding");
    assert_eq!(encode("€", Encoding::Windows1252), Some(vec![0x80]));
    // Changed meanwhile: nothing is written.
    let opened = p.root.open("README.md").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    p.write("README.md", "# Other\n");
    let conflict = p
        .root
        .save("README.md", "mine", Encoding::Utf8, Some(opened.stamp))
        .unwrap_err();
    assert_eq!(conflict.code(), ErrorCode::Conflict);
    assert_eq!(
        fs::read_to_string(p.root.path().join("README.md")).unwrap(),
        "# Other\n"
    );
    // Nothing is left beside the file.
    assert_eq!(p.names(""), ["node_modules", "src", ".env", "README.md", "x.txt"]);
}

#[test]
fn the_editorconfig_of_a_folder_is_read() {
    let p = project();
    p.write(".editorconfig", "root = true\n");
    p.write("src/.editorconfig", "[*.rs]\nindent_size = 4\n");
    assert_eq!(p.root.editorconfig("").as_deref(), Some("root = true\n"));
    assert!(
        p.root
            .editorconfig("src/")
            .is_some_and(|t| t.contains("indent_size"))
    );
    assert_eq!(p.root.editorconfig("node_modules"), None);
    assert_eq!(p.root.editorconfig(".."), None);
}

#[test]
fn what_cannot_be_edited_is_refused() {
    let p = project();
    p.write("bin.dat", [0u8, 1, 2]);
    assert_eq!(p.root.open("bin.dat").unwrap_err().params()["field"], "binary");
    assert_eq!(p.root.open("src").unwrap_err().code(), ErrorCode::PathInvalid);
    for path in ["../outside/secret.txt", "src/../../outside/secret.txt"] {
        assert!(p.root.open(path).is_err());
        assert!(p.root.save(path, "x", Encoding::Utf8, None).is_err());
    }
    assert_eq!(
        fs::read_to_string(p.dir.path().join("outside/secret.txt")).unwrap(),
        "secret"
    );
    let locked = p.root.path().join("locked.txt");
    write(&locked, "x");
    let mut perms = fs::metadata(&locked).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&locked, perms.clone()).unwrap();
    assert!(p.root.open("locked.txt").unwrap().read_only);
    let denied = p.root.save("locked.txt", "y", Encoding::Utf8, None).unwrap_err();
    assert_eq!(denied.code(), ErrorCode::PathAccessDenied);
    #[allow(
        clippy::permissions_set_readonly_false,
        reason = "the test folder is removed after"
    )]
    perms.set_readonly(false);
    fs::set_permissions(&locked, perms).unwrap();
}

#[test]
fn files_and_folders_are_created_never_over_another() {
    let p = project();
    assert_eq!(p.root.create_folder("src", "lib").unwrap(), "src/lib");
    assert_eq!(p.root.create_file("src/lib", "mod.rs").unwrap(), "src/lib/mod.rs");
    assert_eq!(p.root.create_file("", "notes.txt").unwrap(), "notes.txt");
    assert_eq!(fs::read(p.root.path().join("src/lib/mod.rs")).unwrap(), b"");
    for (folder, name) in [("src", "main.rs"), ("", "src"), ("", "README.MD")] {
        let code = p.root.create_file(folder, name).unwrap_err().code();
        assert_eq!(code, ErrorCode::PathExists, "{name}");
    }
    assert_eq!(
        fs::read_to_string(p.root.path().join("src/main.rs")).unwrap(),
        "fn main() {}\n"
    );
    for name in [
        "", ".", "..", "a/b", r"a\b", "CON", "nul.txt", "a:b", "a?", " a", "a.", ".git", ".GIT",
    ] {
        let code = p.root.create_file("", name).unwrap_err().code();
        assert_eq!(code, ErrorCode::PathInvalid, "{name:?}");
    }
    for folder in ["..", "../outside", "README.md", "missing"] {
        assert!(p.root.create_folder(folder, "x").is_err(), "{folder}");
    }
    assert!(!p.dir.path().join("x").exists() && !p.dir.path().join("outside/x").exists());
}

#[test]
fn an_item_is_renamed_in_its_folder() {
    let p = project();
    assert_eq!(p.root.rename("src/main.rs", "app.rs").unwrap(), "src/app.rs");
    assert_eq!(p.names("src"), ["app.rs"]);
    assert_eq!(p.root.rename("src", "source").unwrap(), "source");
    assert_eq!(p.names("source"), ["app.rs"]);
    // Only the case changes.
    assert_eq!(p.root.rename("README.md", "readme.md").unwrap(), "readme.md");
    assert!(p.names("").contains(&"readme.md".to_string()));
    assert_eq!(
        p.root.rename("readme.md", ".env").unwrap_err().code(),
        ErrorCode::PathExists
    );
    for (rel, name) in [
        ("readme.md", "../out.md"),
        ("readme.md", "a/b"),
        ("", "x"),
        ("missing", "x"),
    ] {
        assert!(p.root.rename(rel, name).is_err(), "{rel} {name}");
    }
    assert!(p.root.path().join("readme.md").exists());
}

#[test]
fn a_copy_takes_the_next_free_name() {
    let p = project();
    p.write("src/deep/a.txt", "a");
    assert_eq!(p.root.duplicate("README.md").unwrap(), "README (2).md");
    assert_eq!(p.root.duplicate("README.md").unwrap(), "README (3).md");
    assert_eq!(
        fs::read_to_string(p.root.path().join("README (3).md")).unwrap(),
        "# App\n"
    );
    assert_eq!(p.root.duplicate("src").unwrap(), "src (2)");
    assert_eq!(
        fs::read_to_string(p.root.path().join("src (2)/deep/a.txt")).unwrap(),
        "a"
    );
    assert_eq!(p.names("src (2)"), ["deep", "main.rs"]);
}

#[test]
fn a_path_typed_creates_its_folders() {
    let p = project();
    assert_eq!(
        p.root.create_at("src", r"ui/kit\button.ts", false).unwrap(),
        "src/ui/kit/button.ts"
    );
    // The folders already there are kept.
    assert_eq!(p.root.create_at("", "src/ui/a.ts", false).unwrap(), "src/ui/a.ts");
    assert_eq!(p.root.create_at("", "docs/en", true).unwrap(), "docs/en");
    assert_eq!(p.names("src/ui"), ["kit", "a.ts"]);
    for path in [
        "../x",
        "new/../../x",
        "a//b",
        "new/",
        "/x",
        "README.md/x",
        "new/..",
    ] {
        assert!(p.root.create_at("", path, false).is_err(), "{path}");
    }
    assert!(!p.dir.path().join("x").exists());
}

#[test]
fn items_are_moved_and_copied_into_a_folder() {
    let p = project();
    p.write("lib/main.rs", "lib");
    p.root.create_folder("src", "deep").unwrap();
    assert_eq!(p.root.copy_into("README.md", "src").unwrap(), "src/README.md");
    assert_eq!(p.root.copy_into("README.md", "").unwrap(), "README (2).md");
    assert_eq!(p.root.copy_into("src/main.rs", "lib").unwrap(), "lib/main (2).rs");
    assert_eq!(
        p.root.move_into("README (2).md", "src/deep").unwrap(),
        "src/deep/README (2).md"
    );
    assert_eq!(p.root.move_into("src/main.rs", "src").unwrap(), "src/main.rs");
    // Never over another.
    let taken = p.root.move_into("src/main.rs", "lib").unwrap_err();
    assert_eq!(taken.code(), ErrorCode::PathExists);
    assert_eq!(
        fs::read_to_string(p.root.path().join("lib/main.rs")).unwrap(),
        "lib"
    );
    // Nor into itself, nor out of the project.
    for folder in ["src", "src/deep"] {
        assert!(p.root.copy_into("src", folder).is_err(), "{folder}");
    }
    assert!(p.root.move_into("src", "src/deep").is_err());
    for folder in ["..", "../outside", "README.md"] {
        assert!(p.root.move_into("src/main.rs", folder).is_err(), "{folder}");
        assert!(p.root.copy_into("src/main.rs", folder).is_err(), "{folder}");
    }
    // From the Explorer.
    let outside = p.dir.path().join("outside");
    assert_eq!(p.root.import(&outside, "lib").unwrap(), "lib/outside");
    assert_eq!(p.names("lib/outside"), ["secret.txt"]);
    assert!(p.root.import(p.root.path(), "lib").is_err());
}

#[test]
fn the_recycle_bin_gets_the_item_itself() {
    let p = project();
    nexora_platform::junction::create(&p.dir.path().join("outside"), &p.root.path().join("out")).unwrap();
    let given = std::cell::RefCell::new(Vec::new());
    let trash = |path: &Path| {
        given.borrow_mut().push(path.to_path_buf());
        Ok(())
    };
    p.root.trash("src/main.rs", trash).unwrap();
    // A link leaving the project goes, not what it leads to.
    p.root.trash("out", trash).unwrap();
    assert_eq!(
        *given.borrow(),
        [
            p.root.path().join("src").join("main.rs"),
            p.root.path().join("out")
        ]
    );
    for rel in ["", "/", "..", "../outside", "out/secret.txt", "missing"] {
        assert!(p.root.trash(rel, trash).is_err(), "{rel:?}");
    }
    assert_eq!(given.borrow().len(), 2);
}

#[test]
fn a_text_is_searched_in_the_files_given() {
    let p = project();
    p.write("src/lib.rs", "pub fn main_loop() {}\n// main\n");
    p.write("src/logo.bin", b"main\0\x01\x02");
    p.write("docs/notes.md", "\u{feff}Main ideas\n");
    let files: Vec<String> = [
        "README.md",
        "docs/notes.md",
        "src/lib.rs",
        "src/logo.bin",
        "src/main.rs",
        "../outside/secret.txt",
    ]
    .map(String::from)
    .to_vec();
    let run = |query: &Query| {
        let mut found = Vec::new();
        let searched = p
            .root
            .search(&files, query, &|| false, &mut |f| found.push(f))
            .unwrap();
        (searched, found)
    };
    let query = Query {
        text: "main".into(),
        ..Query::default()
    };
    let (searched, found) = run(&query);
    // The binary file and the path outside the project are skipped.
    let paths: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["docs/notes.md", "src/lib.rs", "src/main.rs"]);
    assert_eq!((searched.files, searched.hits, searched.truncated), (3, 4, false));
    assert_eq!(found[0].hits[0].text, "Main ideas");
    let only_src = Query {
        include: "src/**".into(),
        exclude: "main.rs".into(),
        ..query.clone()
    };
    let (_, found) = run(&only_src);
    assert_eq!(
        found.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["src/lib.rs"]
    );
    let (searched, found) = p
        .root
        .search(&files, &query, &|| true, &mut |_| {})
        .map(|s| (s, ()))
        .unwrap();
    assert_eq!((searched.files, found), (0, ()));
    let wrong = Query {
        include: "[".into(),
        ..query
    };
    assert!(
        p.root.search(&files, &wrong, &|| false, &mut |_| {}).is_ok(),
        "a bracket is a character"
    );
}
