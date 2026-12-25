//! Tests of the workspaces on a migrated database.

use std::time::{Duration, SystemTime};

use nexora_core::clock::FakeClock;
use nexora_projects::{Remote, Source, Status, Tag};

use super::*;

fn project(id: &str, path: &str) -> Project {
    Project {
        id: id.to_string(),
        name: id.to_string(),
        display_name: String::new(),
        path: path.to_string(),
        description: String::new(),
        primary_language: String::new(),
        language: String::new(),
        technologies: Vec::new(),
        tags: Vec::new(),
        source: Source::Manual,
        status: Status::Active,
        favorite: false,
        is_git: false,
        volume_id: String::new(),
        created_at: 0,
        last_opened_at: 0,
        last_modified_at: 0,
        submodules: 0,
        editor: String::new(),
        color: String::new(),
        icon: String::new(),
        parent_id: String::new(),
        workspace: nexora_projects::Workspace::default(),
        git: None,
        remote: None,
    }
}

fn open() -> (Workspaces, Arc<Db>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    db.write(|tx| {
        for id in ["p1", "p2"] {
            tx.execute(
                "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at) VALUES (?1, ?1, ?1, ?1, 'manual', 1, 1)",
                [id],
            )
            .db()?;
        }
        Ok(())
    })
    .unwrap();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_hours(500_000),
    ));
    (Workspaces::new(db.clone(), clock), db, dir)
}

#[test]
fn rules_add_projects_while_they_hold() {
    let mut rust = project("a", r"D:\Work\api");
    rust.language = "rust".into();
    let mut tagged = project("b", r"C:\code\b");
    tagged.tags = vec![Tag {
        id: "t1".into(),
        name: "client".into(),
        color: String::new(),
    }];
    let mut owned = project("c", r"C:\code\c");
    owned.remote = Some(Remote {
        provider: "github".into(),
        host: "github.com".into(),
        owner: "Acme".into(),
        repo: "c".into(),
        clones: 1,
    });
    let other = project("d", r"D:\Workshop\x");
    let projects = [rust, tagged, owned, other];
    let by = |rules: Rules| {
        let mut w = Workspace::all();
        w.id = "w".into();
        w.rules = rules;
        let mut ids: Vec<String> = w.members(&projects).into_iter().collect();
        ids.sort();
        ids
    };
    assert_eq!(
        by(Rules {
            languages: vec!["Rust".into()],
            ..Rules::default()
        }),
        ["a"]
    );
    assert_eq!(
        by(Rules {
            tags: vec!["t1".into()],
            ..Rules::default()
        }),
        ["b"]
    );
    assert_eq!(
        by(Rules {
            owners: vec!["acme".into()],
            ..Rules::default()
        }),
        ["c"]
    );
    // A folder holds what is inside it, not a sibling with the same start.
    assert_eq!(
        by(Rules {
            folders: vec!["d:/work/".into()],
            ..Rules::default()
        }),
        ["a"]
    );
    assert_eq!(by(Rules::default()), Vec::<String>::new());
    assert_eq!(Workspace::all().members(&projects).len(), 4);
}

#[test]
fn workspaces_are_created_filled_copied_and_removed() {
    let (ws, db, _dir) = open();
    assert_eq!(ws.list().unwrap().len(), 1, "All projects only");
    let a = ws.create("  Client   A ").unwrap();
    let b = ws.create("Perso").unwrap();
    assert_eq!(ws.create(" ").unwrap_err().code(), ErrorCode::InvalidArgument);
    ws.set_projects(&a, &["p1".into(), "p2".into()], true).unwrap();
    ws.set_projects(&a, &["p2".into()], false).unwrap();
    ws.set_rules(
        &a,
        &Rules {
            languages: vec!["go".into()],
            ..Rules::default()
        },
    )
    .unwrap();
    ws.set_layout(&a, "{\"route\":\"/tasks\"}").unwrap();
    let got = ws.get(&a).unwrap();
    assert_eq!(
        (got.name.as_str(), got.projects.as_slice()),
        ("Client A", ["p1".to_string()].as_slice())
    );
    assert_eq!(got.rules.languages, ["go"]);
    let copy = ws.duplicate(&a, "Client A (copie)").unwrap();
    let copied = ws.get(&copy).unwrap();
    assert_eq!(
        (copied.projects, copied.layout),
        (got.projects.clone(), got.layout.clone())
    );
    ws.reorder(&[copy.clone(), b.clone(), a.clone()]).unwrap();
    let names: Vec<String> = ws.list().unwrap().into_iter().map(|w| w.id).collect();
    assert_eq!(names, [ALL.to_string(), copy.clone(), b, a.clone()]);
    // All projects cannot be changed nor removed.
    assert!(ws.delete(ALL).is_err() && ws.set_projects(ALL, &[], true).is_err());
    // Removing a workspace keeps its projects.
    ws.delete(&a).unwrap();
    assert_eq!(ws.get(&a).unwrap_err().code(), ErrorCode::NotFound);
    let projects: i64 = db
        .read(|c| {
            c.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))
                .db()
        })
        .unwrap();
    assert_eq!(projects, 2);
}

#[test]
fn a_document_is_checked_and_finds_the_projects_again() {
    use crate::exchange::{Document, ProjectRef};
    let remote = |owner: &str, repo: &str| Remote {
        provider: "github".into(),
        host: "github.com".into(),
        owner: owner.into(),
        repo: repo.into(),
        clones: 1,
    };
    let project = |id: &str, path: &str, remote: Option<Remote>| Project {
        remote,
        ..project(id, path)
    };
    let there = [
        project("a", "D:/work/app", Some(remote("me", "app"))),
        project("b", "D:/copies/app-old", Some(remote("me", "app"))),
        project("c", "D:/work/tools", None),
    ];
    let find = |path: &str, r: Option<Remote>| {
        ProjectRef::of(&project("", path, r), true)
            .find(&there)
            .map(|p| p.id.clone())
    };
    // By folder, whatever its case and separators.
    assert_eq!(find("d:\\Work\\Tools\\", None).as_deref(), Some("c"));
    // Elsewhere: by remote, the folder of the same name first.
    assert_eq!(
        find("C:/dev/APP", Some(remote("Me", "App"))).as_deref(),
        Some("a")
    );
    assert_eq!(
        find("C:/dev/app-old", Some(remote("me", "app"))).as_deref(),
        Some("b")
    );
    // The same folder with another repository is another project.
    assert_eq!(find("D:/work/app", Some(remote("me", "other"))), None);
    assert_eq!(find("", None), None);

    let mut doc = Document::named("  Client   A ");
    doc.projects.push(ProjectRef::of(&there[0], true));
    let text = doc.write().unwrap();
    let back = Document::parse(&format!("\u{feff}{text}")).unwrap();
    assert_eq!((back.name.as_str(), &back.projects), ("Client A", &doc.projects));
    let field = |text: &str| Document::parse(text).unwrap_err().params().get("field").cloned();
    assert_eq!(field("{}").as_deref(), Some("format"));
    assert_eq!(field("not json").as_deref(), Some("format"));
    assert_eq!(
        field(&text.replace("\"version\": 1", "\"version\": 2")).as_deref(),
        Some("version")
    );
    assert_eq!(
        field(&text.replace("Client", " ").replace('A', " ")).as_deref(),
        Some("name")
    );
    doc.rules.folders = vec!["x".into(); 2001];
    assert_eq!(field(&doc.write().unwrap()).as_deref(), Some("size"));
}
