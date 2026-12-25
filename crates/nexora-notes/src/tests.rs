//! Tests of the notes on a migrated database.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock};
use nexora_db::Db;
use proptest::prelude::*;

use crate::links::{extract, key, rename};
use crate::*;

struct Fixture {
    repo: Repository,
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
        repo: Repository::new(db, clock.clone()),
        clock,
        _dir: dir,
    }
}

impl Fixture {
    fn add(&self, title: &str, body: &str) -> String {
        self.repo
            .create(&NewNote {
                title: title.into(),
                body: body.into(),
                ..NewNote::default()
            })
            .unwrap()
    }

    fn minutes(&self, n: u64) {
        self.clock.advance(Duration::from_mins(n));
    }

    fn titles(&self) -> Vec<String> {
        self.repo.list().unwrap().into_iter().map(|n| n.title).collect()
    }
}

#[test]
fn a_note_is_saved_unless_another_window_changed_it() {
    let f = open();
    let id = f.add("  Plan   de test ", "un");
    let note = f.repo.get(&id).unwrap();
    assert_eq!((note.title.as_str(), note.version), ("Plan de test", 1));
    let saved = f.repo.save(&id, "Plan", "deux", 1).unwrap();
    assert_eq!(saved.version, 2);
    // Nothing new: the version stays, so the other window can still save.
    assert_eq!(f.repo.save(&id, "Plan", "deux", 2).unwrap().version, 2);
    let late = f.repo.save(&id, "Plan", "trois", 1).unwrap_err();
    assert_eq!(late.code(), ErrorCode::Conflict);
    assert_eq!(f.repo.get(&id).unwrap().body, "deux");
    let mine = f.repo.save_over(&id, "Plan", "trois").unwrap();
    assert_eq!(
        (mine.version, f.repo.get(&id).unwrap().body.as_str()),
        (3, "trois")
    );
    assert_eq!(f.repo.revisions(&id).unwrap()[0].body, "deux", "kept");
    let empty = f.repo.save(&id, " ", "x", 3).unwrap_err();
    assert_eq!(empty.code(), ErrorCode::InvalidArgument);
    let big = "x".repeat(MAX_BODY + 1);
    assert!(f.repo.save(&id, "Plan", &big, 3).is_err());
}

#[test]
fn revisions_are_kept_every_five_minutes_and_come_back() {
    let f = open();
    let id = f.add("Journal", "v1");
    let mut version = 1;
    let mut save = |body: &str| version = f.repo.save(&id, "Journal", body, version).unwrap().version;
    save("v2");
    assert!(f.repo.revisions(&id).unwrap().is_empty(), "just created");
    f.minutes(6);
    save("v3");
    f.minutes(1);
    save("v4");
    let kept: Vec<String> = f
        .repo
        .revisions(&id)
        .unwrap()
        .into_iter()
        .map(|r| r.body)
        .collect();
    assert_eq!(kept, ["v2"]);
    let revision = f.repo.revisions(&id).unwrap().remove(0);
    f.minutes(1);
    f.repo.restore_revision(&revision.id).unwrap();
    assert_eq!(f.repo.get(&id).unwrap().body, "v2");
    assert_eq!(f.repo.revisions(&id).unwrap()[0].body, "v4", "the text replaced");
    let mut version = f.repo.get(&id).unwrap().version;
    for i in 0..60 {
        f.minutes(6);
        version = f
            .repo
            .save(&id, "Journal", &format!("n{i}"), version)
            .unwrap()
            .version;
    }
    let kept = f.repo.revisions(&id).unwrap();
    assert_eq!(kept.len(), usize::try_from(REVISIONS).unwrap());
    assert_eq!(kept[0].body, "n58");
}

#[test]
fn links_lead_to_titles_and_back() {
    let f = open();
    let a = f.add(
        "Accueil",
        "Voir [[plan de TEST]] et [[Absente|elle]], pas `[[Code]]`.",
    );
    let targets = |f: &Fixture| f.repo.targets(&a).unwrap();
    assert!(targets(&f).iter().all(|t| t.note.is_none()));
    let b = f.add("Plan de test", "");
    let found = targets(&f);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].title, "Absente");
    assert_eq!(found[1].note.as_ref(), Some(&b));
    assert_eq!(f.repo.backlinks("PLAN de test").unwrap()[0].id, a);

    // Renamed: the link is broken, then follows.
    f.repo.save(&b, "Feuille", "", 1).unwrap();
    assert!(targets(&f)[1].note.is_none());
    assert_eq!(f.repo.rename_links("Plan de test", "Feuille").unwrap(), 1);
    assert_eq!(
        f.repo.get(&a).unwrap().body,
        "Voir [[Feuille]] et [[Absente|elle]], pas `[[Code]]`."
    );
    assert_eq!(f.repo.backlinks("Feuille").unwrap().len(), 1);
    assert!(f.repo.rename_links("Feuille", "a]]b").is_err());
    f.repo.delete(&[b]).unwrap();
    assert!(targets(&f).iter().all(|t| t.note.is_none()), "in the trash");
}

#[test]
fn folders_nest_move_and_go() {
    let f = open();
    let work = f.repo.create_folder("Travail", None).unwrap();
    let api = f.repo.create_folder("API", Some(&work)).unwrap();
    let taken = f.repo.create_folder("travail", None).unwrap_err();
    assert_eq!(taken.code(), ErrorCode::Conflict);
    assert_eq!(
        f.repo.move_folder(&work, Some(&api)).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let id = f.add("Points", "");
    f.repo
        .update(
            std::slice::from_ref(&id),
            &[Change::Folder(Some(api.clone())), Change::Pinned(true)],
        )
        .unwrap();
    // Kept: the note goes to the root.
    f.repo.delete_folder(&work, false).unwrap();
    assert_eq!(f.repo.folders().unwrap(), []);
    let note = f.repo.get(&id).unwrap();
    assert!(note.folder_id.is_none() && note.pinned && note.deleted_at.is_none());

    let old = f.repo.create_folder("Vieux", None).unwrap();
    let sub = f.repo.create_folder("Dedans", Some(&old)).unwrap();
    f.repo
        .update(std::slice::from_ref(&id), &[Change::Folder(Some(sub.clone()))])
        .unwrap();
    f.repo.rename_folder(&sub, "Dessous").unwrap();
    f.repo.move_folder(&sub, None).unwrap();
    f.repo.move_folder(&sub, Some(&old)).unwrap();
    f.repo.delete_folder(&old, true).unwrap();
    assert_eq!(f.repo.trash().unwrap().len(), 1);
    f.repo.restore(&[id]).unwrap();
    assert_eq!(f.titles(), ["Points"]);

    let mut parent = None;
    for i in 0..10 {
        parent = Some(f.repo.create_folder(&format!("n{i}"), parent.as_deref()).unwrap());
    }
    assert!(f.repo.create_folder("trop", parent.as_deref()).is_err());
}

#[test]
fn the_trash_empties_after_thirty_days() {
    let f = open();
    let id = f.add("Vieille", "texte");
    f.add("Autre", "TEXTE long");
    assert_eq!(f.repo.search("texte").unwrap().len(), 2);
    assert_eq!(f.repo.search("autre LONG").unwrap().len(), 1);
    f.repo.delete(std::slice::from_ref(&id)).unwrap();
    assert_eq!(
        f.repo.save(&id, "Vieille", "x", 1).unwrap_err().code(),
        ErrorCode::NotFound
    );
    f.minutes(29 * 24 * 60);
    assert_eq!(f.repo.purge().unwrap(), 0);
    f.minutes(2 * 24 * 60);
    assert_eq!(f.repo.purge().unwrap(), 1);
    assert_eq!(f.titles(), ["Autre"]);
}

#[test]
fn excerpts_drop_the_marks() {
    let note = Note {
        body: "# Titre\n\n- [ ] faire **ceci**\n> `code` et [[Lien]]".into(),
        ..Note::default()
    };
    assert_eq!(note.excerpt(), "Titre faire ceci code et Lien");
}

#[test]
fn a_link_can_name_a_task_a_project_or_a_commit() {
    use crate::links::{Entity, entity};
    assert_eq!(entity("Task: Pay it: now"), Some(Entity::Task("Pay it: now")));
    assert_eq!(entity("project:NEXORA"), Some(Entity::Project("NEXORA")));
    let commit = |project, hash| Some(Entity::Commit { project, hash });
    assert_eq!(entity("commit:1a2b3c4"), commit(None, "1a2b3c4"));
    assert_eq!(entity("commit: a@b @ 1A2B"), commit(Some("a@b"), "1A2B"));
    for text in [
        "Plan",
        "task:",
        "commit:xyz1",
        "commit:abc",
        "commit:@1a2b",
        "Idea: b",
    ] {
        assert_eq!(entity(text), None, "{text}");
    }
}

#[test]
fn code_holds_no_link() {
    let text =
        "```\n[[a]]\n```\n~~~~\n[[b]]\n~~~\n[[c]]\n~~~~\n`` ` [[d]] `` [[e]] \\[[f]]\n[[g\nh]] [[]] [[ | x]]";
    let titles: Vec<String> = extract(text).into_iter().map(|l| l.title).collect();
    assert_eq!(titles, ["e"]);
    assert_eq!(
        rename("[[A|x]] [[a]] [[b]]", "a", "É").unwrap(),
        "[[É|x]] [[É]] [[b]]"
    );
    assert!(rename("[[b]]", "a", "c").is_none());
}

proptest! {
    #[test]
    fn fuzz_links_are_where_they_say(text in r"[\[\]|`~\\a é\n]{0,80}") {
        for link in extract(&text) {
            let raw = &text[link.range.clone()];
            prop_assert!(raw.starts_with("[[") && raw.ends_with("]]"));
            prop_assert!(!link.title.is_empty() && !key(&link.title).is_empty());
        }
        if let Some(renamed) = rename(&text, "a", "zz") {
            prop_assert!(extract(&renamed).iter().all(|l| key(&l.title) != "a"));
        }
    }
}

#[test]
fn a_folder_is_written_then_read_again() {
    use crate::exchange::Files;
    let f = open();
    let work = f.repo.create_folder("Work", None).unwrap();
    let inner = f.repo.create_folder("a/b", Some(&work)).unwrap();
    let file = |title: &str, folder: &str| {
        f.repo
            .create(&NewNote {
                title: title.into(),
                body: format!("text of {title}"),
                folder_id: Some(folder.into()),
                ..NewNote::default()
            })
            .unwrap()
    };
    file("Plan", &work);
    file("plan", &work);
    file("Deep: one", &inner);
    f.add("Outside", "");
    let dir = tempfile::tempdir().unwrap();
    let (root, count) = f.repo.export_folder(Some(&work), dir.path(), "Work").unwrap();
    assert_eq!((count, root.clone()), (3, dir.path().join("Work")));
    assert!(root.join("a-b").join("Deep- one.md").is_file());
    // A second time goes beside.
    let (second, _) = f.repo.export_folder(None, dir.path(), "Work").unwrap();
    assert_eq!(second, dir.path().join("Work (2)"));
    // What is not Markdown, or hidden, is left alone; what is not text is counted.
    std::fs::write(root.join("image.png"), "x").unwrap();
    std::fs::write(root.join("bad.md"), [0xff, 0xfe, 0x00]).unwrap();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::write(root.join(".git").join("x.md"), "x").unwrap();
    let files = Files::read(std::slice::from_ref(&root)).unwrap();
    assert_eq!((files.files.len(), files.skipped), (3, 1));
    // The folder there is used, and the titles come back whole.
    let g = open();
    let there = g.repo.create_folder("work", None).unwrap();
    let made = g
        .repo
        .import(&files, None, None, &std::collections::HashMap::new())
        .unwrap();
    assert_eq!(made.len(), 3);
    let mut titles = g.titles();
    titles.sort();
    assert_eq!(titles, ["Deep: one", "Plan", "plan"]);
    assert_eq!(g.repo.folders().unwrap().len(), 2);
    assert_eq!(
        g.repo
            .list()
            .unwrap()
            .iter()
            .filter(|n| n.folder_id.as_ref() == Some(&there))
            .count(),
        2
    );
    assert_eq!(Files::read(&[dir.path().join("missing")]).unwrap().skipped, 1);
}

/// What `f` says of its note `id`.
fn sent(f: &Fixture, id: &str) -> Option<portable::Portable> {
    let all = f.repo.outgoing(None).unwrap();
    all.into_iter().find(|o| o.id == id).map(|o| o.note)
}

#[test]
fn a_note_goes_to_another_computer() {
    let (here, there) = (open(), open());
    let work = here.repo.create_folder("Work", None).unwrap();
    let ideas = here.repo.create_folder("Ideas", Some(&work)).unwrap();
    let id = here.add("Plan", "One [[Other]]");
    let changes = [Change::Folder(Some(ideas)), Change::Favorite(true)];
    here.repo.update(std::slice::from_ref(&id), &changes).unwrap();
    let mut note = sent(&here, &id).unwrap();
    assert_eq!(note.folder, ["Work", "Ideas"]);
    note.tags = vec![("blue".into(), "#0000ff".into()), ("odd".into(), "red".into())];
    there.repo.receive(&id, None, &note, 50).unwrap();
    // The color that is not one is left out.
    note.tags[1].1.clear();
    assert_eq!(sent(&there, &id).unwrap(), note);
    assert_eq!(there.repo.get(&id).unwrap().version, 1);
    assert_eq!(there.repo.targets(&id).unwrap().len(), 1);

    // The text replaced is kept, the folder left empty goes away.
    note.body = "Two".into();
    note.folder = vec!["Work".into()];
    there.repo.receive(&id, None, &note, 60).unwrap();
    let after = there.repo.get(&id).unwrap();
    assert_eq!((after.version, after.updated_at), (2, 60));
    assert_eq!(there.repo.revisions(&id).unwrap()[0].body, "One [[Other]]");
    let folders: Vec<_> = there
        .repo
        .folders()
        .unwrap()
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(folders, ["Work"]);

    note.deleted_at = Some(70);
    there.repo.receive(&id, None, &note, 70).unwrap();
    assert_eq!(there.repo.trash().unwrap().len(), 1);
    there.repo.forget(&id).unwrap();
    assert_eq!(sent(&there, &id), None);
}

#[test]
fn a_wrong_note_of_another_computer_is_refused() {
    let f = open();
    let good = portable::Portable {
        title: "Note".into(),
        ..portable::Portable::default()
    };
    let refused = |id: &str, note: &portable::Portable| {
        let e = f.repo.receive(id, None, note, 1).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument);
    };
    refused("../x", &good);
    let id = nexora_core::Id::new().to_string();
    let with = |change: &dyn Fn(&mut portable::Portable)| {
        let mut note = good.clone();
        change(&mut note);
        note
    };
    refused(&id, &with(&|n| n.title.clear()));
    refused(&id, &with(&|n| n.body = "x".repeat(MAX_BODY + 1)));
    refused(&id, &with(&|n| n.folder = vec!["deep".into(); 11]));
    refused(&id, &with(&|n| n.folder = vec![String::new()]));
    refused(&id, &with(&|n| n.tags = vec![(" ".into(), String::new())]));
    assert_eq!(f.repo.folders().unwrap(), []);
    f.repo.receive(&id, None, &good, 1).unwrap();
}
