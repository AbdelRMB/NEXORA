//! Tests of the tasks on a migrated database.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock, Id};
use nexora_db::queries::projects as pq;
use nexora_db::{Db, DbResultExt};

use crate::*;

struct Fixture {
    repo: Repository,
    db: Arc<Db>,
    clock: Arc<FakeClock>,
    _dir: tempfile::TempDir,
}

/// Monday.
const TODAY: &str = "2026-12-21";

fn day(text: &str) -> Day {
    Day::parse_iso(text).unwrap()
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

impl Fixture {
    fn add(&self, title: &str) -> String {
        self.repo
            .create(&NewTask {
                title: title.into(),
                ..NewTask::default()
            })
            .unwrap()
    }

    fn sub(&self, parent: &str, title: &str) -> String {
        self.repo
            .create(&NewTask {
                title: title.into(),
                parent_id: Some(parent.into()),
                ..NewTask::default()
            })
            .unwrap()
    }

    fn get(&self, id: &str) -> Task {
        self.repo
            .list()
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
    }

    fn change(&self, id: &str, change: Change) {
        self.repo
            .update(&[id.to_string()], &[change], day(TODAY))
            .unwrap();
    }

    fn titles(&self) -> Vec<String> {
        self.repo.list().unwrap().into_iter().map(|t| t.title).collect()
    }

    fn tag(&self, name: &str) -> String {
        let id = Id::new().to_string();
        let params = pq::InsertTagParams {
            id: id.clone(),
            name: name.into(),
            color: None,
        };
        self.db.write(|tx| pq::insert_tag(tx, &params).db()).unwrap();
        id
    }
}

#[test]
fn a_task_is_created_changed_and_its_history_kept() {
    let f = open();
    let urgent = f.tag("urgent");
    let id = f
        .repo
        .create(&NewTask {
            title: "  Écrire\nla doc ".into(),
            tags: vec![urgent.clone()],
            start: Some(day("2026-12-30")),
            due: Some(day("2026-12-24")),
            ..NewTask::default()
        })
        .unwrap();
    let task = f.get(&id);
    assert_eq!(task.title, "Écrire la doc");
    assert_eq!(task.tags[0].name, "urgent");
    assert_eq!((task.start, task.due), (task.due, Some(day("2026-12-24"))));

    f.clock.advance(Duration::from_mins(1));
    f.change(&id, Change::Status(Status::Done));
    f.change(&id, Change::Priority(Priority::High));
    f.change(&id, Change::Priority(Priority::High));
    f.change(&id, Change::Tags(Vec::new()));
    let task = f.get(&id);
    assert!(task.is_done() && task.completed_at.is_some() && task.tags.is_empty());
    f.change(&id, Change::Status(Status::Review));
    assert_eq!(f.get(&id).completed_at, None);
    let kinds: Vec<EventKind> = f.repo.events(&id).unwrap().iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            EventKind::Status,
            EventKind::Priority,
            EventKind::Status,
            EventKind::Created
        ]
    );

    let bad = |change| {
        let ids = [id.clone()];
        f.repo.update(&ids, &[change], day(TODAY)).unwrap_err().code()
    };
    assert_eq!(bad(Change::Title("  ".into())), ErrorCode::InvalidArgument);
    assert_eq!(bad(Change::Tags(vec!["x".into()])), ErrorCode::InvalidArgument);
    let unknown = [Id::new().to_string()];
    let missing = f.repo.update(&unknown, &[], day(TODAY)).unwrap_err();
    assert_eq!(missing.code(), ErrorCode::NotFound);
}

#[test]
fn a_task_is_placed_between_two_others() {
    let f = open();
    let (a, b, c) = (f.add("a"), f.add("b"), f.add("c"));
    assert_eq!(f.titles(), ["a", "b", "c"]);
    let place = |id: &str, status, after, before| {
        f.repo.place(id, status, after, before, day(TODAY)).unwrap();
    };
    place(&c, Status::Todo, Some(&a), Some(&b));
    assert_eq!(f.titles(), ["a", "c", "b"]);
    place(&b, Status::Todo, None, Some(&a));
    assert_eq!(f.titles(), ["b", "a", "c"]);
    place(&b, Status::Review, None, None);
    assert_eq!(f.titles(), ["b", "a", "c"]);
    assert_eq!(f.get(&b).status, Status::Review);
    place(&b, Status::Todo, Some(&c), None);
    assert_eq!(f.titles(), ["a", "c", "b"]);
}

#[test]
fn subtasks_have_one_level_and_follow_their_task_to_the_trash() {
    let f = open();
    let task = f.add("task");
    let (one, two) = (f.sub(&task, "one"), f.sub(&task, "two"));
    let deeper = f.repo.create(&NewTask {
        title: "x".into(),
        parent_id: Some(one.clone()),
        ..NewTask::default()
    });
    assert_eq!(deeper.unwrap_err().code(), ErrorCode::InvalidArgument);
    f.change(&one, Change::Status(Status::Done));
    assert_eq!(f.get(&task).subtasks, (1, 2));

    f.repo.delete(std::slice::from_ref(&two)).unwrap();
    f.clock.advance(Duration::from_hours(1));
    f.repo.delete(std::slice::from_ref(&task)).unwrap();
    assert_eq!(f.repo.list().unwrap(), []);
    let trash: Vec<String> = f.repo.trash().unwrap().into_iter().map(|t| t.title).collect();
    assert_eq!(trash, ["task", "two"]);
    // Only what was deleted with it comes back.
    f.repo.restore(std::slice::from_ref(&task)).unwrap();
    assert_eq!(f.titles(), ["task", "one"]);
    f.repo.delete(std::slice::from_ref(&task)).unwrap();
    f.repo.restore(std::slice::from_ref(&two)).unwrap();
    assert_eq!(f.titles(), ["task", "two"], "with the task it belongs to");

    assert_eq!(f.repo.purge().unwrap(), 0);
    f.clock.advance(Duration::from_hours(24 * 31));
    assert_eq!(f.repo.purge().unwrap(), 1);
    assert_eq!(f.repo.trash().unwrap(), []);
}

#[test]
fn a_recurrent_task_comes_back_when_it_is_finished() {
    let f = open();
    let id = f.add("Sauvegarde");
    let sub = f.sub(&id, "vérifier");
    f.change(&sub, Change::Status(Status::Done));
    f.change(&id, Change::Start(Some(day("2026-12-19"))));
    f.change(&id, Change::Due(Some(day(TODAY))));
    f.change(
        &id,
        Change::Recurrence(Some(Rule {
            frequency: Frequency::Weekly,
            ..Rule::default()
        })),
    );
    f.change(&id, Change::Status(Status::Done));
    assert_eq!(f.get(&id).recurrence, None, "the next one carries it on");
    let all = f.repo.list().unwrap();
    assert_eq!(all.len(), 4);
    let next = all
        .iter()
        .find(|t| t.title == "Sauvegarde" && !t.is_done())
        .unwrap();
    assert_eq!(
        (next.start, next.due),
        (Some(day("2026-12-26")), Some(day("2026-12-28")))
    );
    assert_eq!(next.subtasks, (0, 1));
    // Done again: no second copy.
    f.change(&id, Change::Status(Status::Todo));
    f.change(&id, Change::Status(Status::Done));
    assert_eq!(f.repo.list().unwrap().len(), 4);

    // Moving the day moves the day of the week it comes back on.
    f.change(&next.id, Change::Due(Some(day("2026-12-30"))));
    let rule = f.get(&next.id).recurrence.unwrap();
    assert_eq!(rule.to_string(), "FREQ=WEEKLY;INTERVAL=1;BYDAY=WE");
    f.change(&next.id, Change::Due(None));
    assert_eq!(f.get(&next.id).recurrence, None);
    let refused = f
        .repo
        .update(&[sub], &[Change::Recurrence(Some(Rule::default()))], day(TODAY));
    assert_eq!(refused.unwrap_err().code(), ErrorCode::InvalidArgument);
}

#[test]
fn a_reminder_comes_once_before_and_once_after() {
    const NONE: [bool; 0] = [];
    let f = open();
    let id = f.add("Payer");
    f.change(&id, Change::Due(Some(day("2026-12-22"))));
    let at = |d: &str| {
        let list = f.repo.reminders(day(d), i64::MAX).unwrap();
        list.iter().map(|r| r.late).collect::<Vec<_>>()
    };
    // Just changed: nothing is told, nor lost.
    assert_eq!(f.repo.reminders(day("2026-12-21"), 0).unwrap(), []);
    assert_eq!(at("2026-12-20"), NONE);
    assert_eq!(at("2026-12-21"), [false]);
    assert_eq!(at("2026-12-22"), NONE);
    assert_eq!(at("2026-12-23"), [true]);
    assert_eq!(at("2026-12-24"), NONE);
    f.change(&id, Change::Due(Some(day("2026-12-25"))));
    assert_eq!(at("2026-12-24"), [false]);
    f.change(&id, Change::Status(Status::Done));
    assert_eq!(at("2026-12-28"), NONE);
}

#[test]
fn filters_and_orders_are_the_same_for_every_view() {
    let today = day(TODAY);
    let task = |title: &str, priority, due: Option<&str>, key: &str| Task {
        title: title.into(),
        priority,
        due: due.map(day),
        sort_key: key.into(),
        ..Task::default()
    };
    let mut tasks = [
        task("Beta", Priority::Low, None, "1"),
        task("alpha", Priority::Urgent, Some("2026-12-25"), "2"),
        task("Gamma", Priority::None, Some("2026-12-20"), "3"),
    ];
    let titles = |tasks: &[Task]| tasks.iter().map(|t| t.title.clone()).collect::<Vec<_>>();
    tasks.sort_by(|a, b| Sort::Priority.compare(a, b));
    assert_eq!(titles(&tasks), ["alpha", "Beta", "Gamma"]);
    tasks.sort_by(|a, b| Sort::Due.compare(a, b));
    assert_eq!(titles(&tasks), ["Gamma", "alpha", "Beta"]);
    tasks.sort_by(|a, b| Sort::Manual.compare(a, b));
    assert_eq!(titles(&tasks), ["Beta", "alpha", "Gamma"]);

    let shown = |f: &Filter| {
        let found = tasks.iter().filter(|t| f.matches(t, today));
        found.map(|t| t.title.clone()).collect::<Vec<_>>()
    };
    let due = |due| Filter {
        due,
        ..Filter::default()
    };
    assert_eq!(shown(&due(Due::Late)), ["Gamma"]);
    assert_eq!(shown(&due(Due::Week)), ["alpha", "Gamma"]);
    assert_eq!(shown(&due(Due::Never)), ["Beta"]);
    let words = Filter {
        text: "ALP".into(),
        projects: vec![String::new()],
        ..Filter::default()
    };
    assert_eq!((shown(&words), words.count()), (vec!["alpha".to_string()], 1));
}

#[test]
fn days_read_and_write_dates() {
    assert_eq!(day("2028-02-29").iso(), "2028-02-29");
    for text in [
        "2027-02-29",
        "2026-13-01",
        "2026-1",
        "26-01-01",
        "2026-01-01-1",
        "+026-01-01",
    ] {
        assert_eq!(Day::parse_iso(text), None, "{text}");
    }
    assert_eq!(day("2026-12-21").month_start(1).iso(), "2027-01-01");
    assert_eq!(day("2026-12-21").month_start(-12).iso(), "2025-12-01");
    // 23:30 UTC is already the next day in Paris.
    let at = day(TODAY).0 * 86_400_000 + 23 * 3_600_000 + 30 * 60_000;
    assert_eq!(Day::from_millis(at, 60).iso(), "2026-12-22");
    assert_eq!(Day::from_millis(day(TODAY).noon_millis(60), 60), day(TODAY));
}

#[test]
fn a_task_is_linked_to_notes_commits_and_issues() {
    use nexora_db::queries::notes as nq;
    let f = open();
    let id = f.add("Payer");
    let note = Id::new().to_string();
    let write = |deleted_at| {
        let row = nq::NoteRow {
            id: note.clone(),
            title: "Factures".into(),
            title_key: "factures".into(),
            deleted_at,
            ..nq::NoteRow::default()
        };
        f.db.write(|tx| nq::put_note(tx, &row).db().map(drop)).unwrap();
    };
    write(None);
    let link = |kind, reference: &str, title: &str| Link {
        kind,
        reference: reference.into(),
        title: title.into(),
        project_id: None,
    };
    let page = "https://github.com/octo/app/issues/7";
    f.repo
        .link(&id, &link(LinkKind::Note, &note, "Old title"))
        .unwrap();
    f.repo
        .link(&id, &link(LinkKind::Commit, &"AB".repeat(20), "Add it"))
        .unwrap();
    f.repo.link(&id, &link(LinkKind::Issue, page, "Broken")).unwrap();
    // The same one again: its new title only.
    f.repo
        .link(&id, &link(LinkKind::Issue, page, "Repaired"))
        .unwrap();
    let titles = |f: &Fixture| {
        let mut titles: Vec<String> = f.repo.links(&id).unwrap().into_iter().map(|l| l.title).collect();
        titles.sort();
        titles
    };
    // The note has the title it has now.
    assert_eq!(titles(&f), ["Add it", "Factures", "Repaired"]);
    write(Some(1));
    assert_eq!(titles(&f), ["Add it", "Repaired"]);

    let linked = |f: &Fixture| f.repo.linked_to(LinkKind::Commit, &"ab".repeat(20)).unwrap();
    assert_eq!(linked(&f), [(id.clone(), "Payer".to_string())]);
    f.repo.delete(std::slice::from_ref(&id)).unwrap();
    assert_eq!(linked(&f), []);
    f.repo.restore(std::slice::from_ref(&id)).unwrap();
    f.repo.unlink(&id, LinkKind::Commit, &"ab".repeat(20)).unwrap();
    assert_eq!(linked(&f), []);

    for bad in [
        link(LinkKind::Note, "x", "t"),
        link(LinkKind::Commit, "abc", "t"),
        link(LinkKind::Issue, "https://example.com/a/b/issues/1", "t"),
        link(LinkKind::Issue, page, " "),
    ] {
        assert!(f.repo.link(&id, &bad).is_err(), "{bad:?}");
    }
    let unknown = f
        .repo
        .link(&Id::new().to_string(), &link(LinkKind::Issue, page, "t"));
    assert_eq!(unknown.unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn a_task_goes_to_another_computer() {
    let (here, there) = (open(), open());
    let new = |title: &str, parent: Option<String>| NewTask {
        title: title.into(),
        parent_id: parent,
        ..NewTask::default()
    };
    let id = here.repo.create(&new("Water", None)).unwrap();
    let sub = here.repo.create(&new("Balcony", Some(id.clone()))).unwrap();
    let every_day = Rule::parse("FREQ=DAILY").unwrap();
    let changes = [
        Change::Due(Some(day(TODAY))),
        Change::Recurrence(Some(every_day)),
        Change::Priority(Priority::High),
    ];
    here.repo
        .update(std::slice::from_ref(&id), &changes, day(TODAY))
        .unwrap();
    let commit = Link {
        kind: LinkKind::Commit,
        reference: "a".repeat(40),
        title: "Fix".into(),
        project_id: None,
    };
    here.repo.link(&id, &commit).unwrap();
    let sent = here.repo.outgoing(None).unwrap();
    let of = |id: &str| &sent.iter().find(|o| o.id == id).unwrap().task;
    // A subtask waits for its task.
    let early = there.repo.receive(&sub, None, of(&sub), 50).unwrap_err();
    assert_eq!(early.code(), ErrorCode::NotFound);
    there.repo.receive(&id, None, of(&id), 50).unwrap();
    there.repo.receive(&sub, None, of(&sub), 50).unwrap();
    let got: Vec<_> = there
        .repo
        .outgoing(None)
        .unwrap()
        .into_iter()
        .map(|o| (o.id, o.task))
        .collect();
    let expected: Vec<_> = sent.iter().map(|o| (o.id.clone(), o.task.clone())).collect();
    assert_eq!(got, expected);

    // Finished there: the next one comes from there too, not from here.
    let mut done = of(&id).clone();
    done.status = "done".into();
    done.completed_at = Some(60);
    done.recurrence.clear();
    done.links.clear();
    there.repo.receive(&id, None, &done, 60).unwrap();
    assert_eq!(there.repo.outgoing(None).unwrap().len(), 2);
    assert_eq!(there.repo.links(&id).unwrap(), []);
    there.repo.forget(&id).unwrap();
    assert_eq!(there.repo.outgoing(None).unwrap(), []);
}

#[test]
fn a_wrong_task_of_another_computer_is_refused() {
    let f = open();
    let good = portable::Portable {
        title: "Task".into(),
        status: "todo".into(),
        priority: "none".into(),
        place: "V".into(),
        ..portable::Portable::default()
    };
    let id = Id::new().to_string();
    let refused = |change: &dyn Fn(&mut portable::Portable)| {
        let mut task = good.clone();
        change(&mut task);
        let e = f.repo.receive(&id, None, &task, 1).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument, "{task:?}");
    };
    refused(&|t| t.status = "gone".into());
    refused(&|t| t.priority = "9".into());
    refused(&|t| t.place = "V0".into());
    refused(&|t| t.place = "a b".into());
    refused(&|t| t.due = Some(i64::MAX));
    refused(&|t| t.recurrence = "FREQ=NEVER".into());
    refused(&|t| t.links = vec![("commit".into(), "--help".into(), "x".into())]);
    f.repo.receive(&id, None, &good, 1).unwrap();
    // Not under itself.
    refused(&|t| t.parent = Some(id.clone()));
}
