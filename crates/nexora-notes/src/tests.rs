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
