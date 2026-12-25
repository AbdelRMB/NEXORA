//! Tests with several computers that share a folder.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{AppError, ErrorCode, FakeClock, Id};
use nexora_db::Db;
use nexora_secrets::Store as Vault;
use proptest::prelude::*;
use serde_json::{Value as Json, json};

use crate::*;

/// Notes in folders, kept in memory; a text is written in lower case, like
/// something a computer says in its own way.
#[derive(Default)]
struct Things(RefCell<Kept>);

/// By kind and identifier, what they are and their last change.
type Kept = BTreeMap<(&'static str, String), (Json, i64)>;

const KINDS: &[&str] = &["note", "folder"];

impl Local for Things {
    fn items(&self, _: &Known) -> Result<Vec<Item>, AppError> {
        let all = self.0.borrow();
        let item = |((kind, id), (data, changed)): (&(&'static str, String), &(Json, i64))| Item {
            kind,
            id: id.clone(),
            data: data.clone(),
            changed: *changed,
            unplaced: Vec::new(),
        };
        Ok(all.iter().map(item).collect())
    }

    fn kinds(&self) -> &'static [&'static str] {
        KINDS
    }

    fn put(&self, kind: &str, id: &str, data: &Json, arrival: Arrival) -> Result<Option<Item>, AppError> {
        let text = data["text"]
            .as_str()
            .ok_or_else(|| AppError::new(ErrorCode::InvalidArgument))?;
        let kind = KINDS.iter().find(|k| **k == kind).copied().unwrap_or_default();
        let mut folder = data["folder"].as_str();
        if let Some(name) = folder
            && !self.0.borrow().contains_key(&("folder", name.to_string()))
        {
            if !arrival.alone {
                return Err(AppError::new(ErrorCode::NotFound));
            }
            folder = None;
        }
        let data = json!({ "text": text.to_lowercase(), "folder": folder });
        self.0
            .borrow_mut()
            .insert((kind, id.to_string()), (data.clone(), arrival.at));
        Ok(Some(Item {
            kind,
            id: id.to_string(),
            data,
            changed: arrival.at,
            unplaced: Vec::new(),
        }))
    }

    fn remove(&self, kind: &str, id: &str) -> Result<(), AppError> {
        self.0.borrow_mut().retain(|(k, i), _| *k != kind || i != id);
        Ok(())
    }
}

struct Computer {
    spaces: Spaces,
    space: String,
    things: Things,
    clock: Arc<FakeClock>,
    _dir: tempfile::TempDir,
}

fn spaces(dir: &Path, clock: &Arc<FakeClock>) -> Spaces {
    let db = Db::open(&dir.join("nexora.db")).unwrap();
    nexora_db::migrate::migrate(&db, &dir.join("backups"), SystemTime::now()).unwrap();
    Spaces::new(Arc::new(db), Arc::new(Vault::memory()), clock.clone())
}

fn clock() -> Arc<FakeClock> {
    Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_hours(500_000),
    ))
}

impl Computer {
    fn new(folder: &Path, key: Option<Key>, clock: &Arc<FakeClock>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let spaces = spaces(dir.path(), clock);
        let space = spaces.join(Role::Mine, "Mine", folder, key).unwrap().id;
        Self {
            spaces,
            space,
            things: Things::default(),
            clock: clock.clone(),
            _dir: dir,
        }
    }

    fn write(&self, kind: &'static str, id: &str, text: &str, folder: Option<&str>) {
        let now = nexora_core::clock::unix_millis(nexora_core::Clock::now(&*self.clock));
        let data = json!({ "text": text, "folder": folder });
        self.things
            .0
            .borrow_mut()
            .insert((kind, id.to_string()), (data, now));
    }

    fn delete(&self, id: &str) {
        self.things.0.borrow_mut().retain(|(_, i), _| i != id);
    }

    fn text(&self, id: &str) -> Option<String> {
        let all = self.things.0.borrow();
        let found = all.get(&("note", id.to_string()))?;
        found.0["text"].as_str().map(ToString::to_string)
    }

    fn sync(&self) -> Synced {
        self.clock.advance(Duration::from_secs(1));
        self.spaces.sync(&self.space, "PC", &self.things).unwrap()
    }

    fn sync_error(&self) -> ErrorCode {
        self.spaces
            .sync(&self.space, "PC", &self.things)
            .unwrap_err()
            .code()
    }
}

/// Two computers of the same space.
fn two(folder: &Path) -> (Computer, Computer) {
    let clock = clock();
    let first = Computer::new(folder, None, &clock);
    first.sync();
    let key = first.spaces.key(&first.space).unwrap();
    (first, Computer::new(folder, Some(key), &clock))
}

#[test]
fn a_key_is_copied_as_text() {
    let key = Key::new();
    let text = key.text();
    assert_eq!(text.reveal().len(), 62);
    let typed = format!(" {} ", text.reveal().to_lowercase().replace('-', " "));
    assert_eq!(Key::parse(&typed).unwrap(), key);
    // One letter for another.
    let first = if text.reveal().starts_with('2') { '3' } else { '2' };
    let wrong = format!("{first}{}", &text.reveal()[1..]);
    for wrong in [wrong.as_str(), "", "2222-2222", &typed.repeat(2), "é"] {
        assert_eq!(Key::parse(wrong).unwrap_err().code(), ErrorCode::InvalidArgument);
    }
    assert_eq!(format!("{key:?}"), "Key(…)");
}

#[test]
fn a_file_is_opened_with_its_key_and_its_name_only() {
    let key = Key::new();
    let mut file = key.seal("a", b"secret text").unwrap();
    assert_eq!(key.open("a", &file).unwrap(), b"secret text");
    assert_eq!(key.open("b", &file), None);
    assert_eq!(Key::new().open("a", &file), None);
    assert!(!file.windows(6).any(|w| w == b"secret"));
    // The same text gives another file.
    assert_ne!(key.seal("a", b"secret text").unwrap(), file);
    let last = file.len() - 1;
    file[last] ^= 1;
    assert_eq!(key.open("a", &file), None);
    for cut in [0, 5, 20, 40] {
        assert_eq!(key.open("a", &file[..cut]), None);
    }
}

#[test]
fn what_changes_on_a_computer_changes_on_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.write("note", "n1", "hello", None);
    a.sync();
    let done = b.sync();
    assert_eq!((done.received, done.refused, done.devices.len()), (1, 0, 1));
    assert_eq!(done.devices[0].name, "PC");
    assert_eq!(b.text("n1").unwrap(), "hello");
    // Nothing more to say.
    assert_eq!((a.sync().received, b.sync().received), (0, 0));
    b.write("note", "n1", "changed", None);
    b.sync();
    a.sync();
    assert_eq!(a.text("n1").unwrap(), "changed");
    a.delete("n1");
    a.sync();
    b.sync();
    assert_eq!(b.text("n1"), None);
    // Written again after a deletion.
    b.write("note", "n1", "back", None);
    b.sync();
    a.sync();
    assert_eq!(a.text("n1").unwrap(), "back");
}

#[test]
fn the_last_change_wins_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.write("note", "n", "first", None);
    a.sync();
    b.sync();
    a.write("note", "n", "of a", None);
    b.write("note", "n", "of b", None);
    a.sync();
    b.sync();
    a.sync();
    assert_eq!(
        (a.text("n"), b.text("n")),
        (Some("of b".into()), Some("of b".into()))
    );
    // Deleted here, changed later there: it comes back.
    a.delete("n");
    a.sync();
    b.write("note", "n", "kept", None);
    b.sync();
    a.sync();
    assert_eq!(
        (a.text("n"), b.text("n")),
        (Some("kept".into()), Some("kept".into()))
    );
}

#[test]
fn another_way_to_say_the_same_is_not_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.write("note", "n", "Hello", None);
    a.sync();
    b.sync();
    assert_eq!(b.text("n").unwrap(), "hello");
    for _ in 0..3 {
        assert_eq!((b.sync().received, a.sync().received), (0, 0));
    }
    assert_eq!(a.text("n").unwrap(), "Hello");
}

#[test]
fn a_thing_waits_for_what_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.write("folder", "f", "work", None);
    a.write("note", "n", "inside", Some("f"));
    // Its folder is nowhere.
    a.write("note", "alone", "outside", Some("lost"));
    a.sync();
    let done = b.sync();
    assert_eq!((done.received, done.refused), (3, 0));
    let all = b.things.0.borrow();
    assert_eq!(all[&("note", "n".to_string())].0["folder"], "f");
    assert_eq!(all[&("note", "alone".to_string())].0["folder"], Json::Null);
}

#[test]
fn a_wrong_change_is_refused_and_the_others_are_written() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.things
        .0
        .borrow_mut()
        .insert(("note", "bad".into()), (json!(3), 1));
    a.write("note", "good", "fine", None);
    a.sync();
    let done = b.sync();
    assert_eq!((done.received, done.refused), (1, 1));
    assert_eq!(b.text("good").unwrap(), "fine");
}

#[test]
fn a_folder_that_is_away_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared");
    std::fs::create_dir(&shared).unwrap();
    let (a, b) = two(&shared);
    a.write("note", "n", "text", None);
    std::fs::rename(&shared, dir.path().join("away")).unwrap();
    assert_eq!(a.sync_error(), ErrorCode::SyncFolder);
    std::fs::rename(dir.path().join("away"), &shared).unwrap();
    a.sync();
    b.sync();
    assert_eq!(b.text("n").unwrap(), "text");
}

#[test]
fn files_of_others_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    a.write("note", "n", "text", None);
    a.sync();
    let folder = dir.path().join("NEXORA");
    // A copy made by what carries the folder, and a file of someone else.
    let mine = std::fs::read_dir(&folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let copy = mine.file_stem().unwrap().to_string_lossy().into_owned() + " (1).nxsync";
    std::fs::copy(&mine, folder.join(copy)).unwrap();
    std::fs::write(folder.join("notes.txt"), "mine").unwrap();
    assert_eq!(b.sync().devices.len(), 1);
    // A damaged file does not stop the others.
    std::fs::write(folder.join(format!("{}.nxsync", Id::new())), "damaged").unwrap();
    assert_eq!(b.sync().devices.len(), 1);
    std::fs::write(&mine, "damaged").unwrap();
    assert_eq!(b.sync_error(), ErrorCode::SyncKey);
    assert_eq!(b.text("n").unwrap(), "text");
}

#[test]
fn a_space_is_joined_with_its_key() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two(dir.path());
    let own = tempfile::tempdir().unwrap();
    let other = spaces(own.path(), &a.clock);
    let code = |r: Result<Space, AppError>| r.unwrap_err().code();
    let join = |role, name: &str, key| other.join(role, name, dir.path(), key);
    assert_eq!(code(join(Role::Mine, "x", None)), ErrorCode::SyncKey);
    assert_eq!(code(join(Role::Mine, "x", Some(Key::new()))), ErrorCode::SyncKey);
    assert_eq!(code(join(Role::Mine, " ", None)), ErrorCode::InvalidArgument);
    let absent = other.join(Role::Mine, "x", &dir.path().join("absent"), None);
    assert_eq!(code(absent), ErrorCode::InvalidArgument);
    // One space of the user, one space for a folder.
    let elsewhere = a.spaces.join(Role::Mine, "x", own.path(), None);
    assert_eq!(code(elsewhere), ErrorCode::Conflict);
    let again = a.spaces.join(Role::Team, "x", dir.path(), None);
    assert_eq!(code(again), ErrorCode::Conflict);
    // Leaving keeps the data and removes the file.
    b.write("note", "n", "text", None);
    b.sync();
    a.sync();
    b.spaces.leave(&b.space).unwrap();
    assert_eq!(b.spaces.list().unwrap(), []);
    assert_eq!(b.spaces.key(&b.space).unwrap_err().code(), ErrorCode::SyncKey);
    assert_eq!(b.text("n").unwrap(), "text");
    assert_eq!(a.sync().devices, []);
    assert_eq!(a.text("n").unwrap(), "text");
}

#[test]
fn a_thing_is_shared_with_a_team_by_choice() {
    let dir = tempfile::tempdir().unwrap();
    let own = tempfile::tempdir().unwrap();
    let spaces = spaces(own.path(), &clock());
    let team = spaces.join(Role::Team, "Team", dir.path(), None).unwrap();
    assert_eq!(spaces.shared_with("note", "n").unwrap(), Vec::<String>::new());
    spaces.share(&team.id, "note", "n", true).unwrap();
    assert_eq!(
        spaces.shared_with("note", "n").unwrap(),
        std::slice::from_ref(&team.id)
    );
    spaces.share(&team.id, "note", "n", false).unwrap();
    assert_eq!(spaces.shared_with("note", "n").unwrap(), Vec::<String>::new());
    assert_eq!(
        spaces.share("absent", "note", "n", true).unwrap_err().code(),
        ErrorCode::NotFound
    );
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Whatever is done in whatever order, two computers that both
    /// synchronized say the same.
    #[test]
    fn computers_end_up_the_same(steps in proptest::collection::vec((0..2_usize, 0..4_u8, 0..3_u8), 1..25)) {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = two(dir.path());
        let both = [&a, &b];
        for (i, (who, what, id)) in steps.into_iter().enumerate() {
            let id = format!("n{id}");
            match what {
                0 | 1 => both[who].write("note", &id, &format!("text {i}"), None),
                2 => both[who].delete(&id),
                _ => { both[who].sync(); }
            }
        }
        for _ in 0..2 {
            a.sync();
            b.sync();
        }
        let texts = |c: &Computer| (0..3).map(|i| c.text(&format!("n{i}"))).collect::<Vec<_>>();
        prop_assert_eq!(texts(&a), texts(&b));
        prop_assert_eq!(a.sync().received, 0);
    }
}
