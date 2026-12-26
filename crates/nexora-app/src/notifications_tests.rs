use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nexora_db::DbResultExt;

use nexora_core::{Bus, ErrorCode, SystemClock, events};

use super::*;

#[derive(Default)]
struct Fake {
    sessions: HashMap<String, (String, bool, i64)>,
}

impl Lookup for Fake {
    fn project_title(&self, id: &str) -> Option<String> {
        Some(format!("Project {id}"))
    }
    fn session(&self, id: &str) -> Option<(String, bool, i64)> {
        self.sessions.get(id).cloned()
    }
    fn watched(&self, id: &str) -> bool {
        id == "watched"
    }
}

/// `payload` as an event of the bus named `name`.
fn event<T: std::any::Any + Send + Sync>(name: EventName, payload: T) -> Event {
    let bus = Bus::new(Arc::new(SystemClock));
    let sub = bus.subscribe(None, 4);
    bus.publish(name, payload);
    sub.try_recv().unwrap()
}

fn git(operation: &'static str, error: Option<ErrorCode>) -> Event {
    event(
        crate::git::OPERATION_COMPLETED,
        crate::git::OperationCompleted {
            project_id: "p1".into(),
            operation,
            error,
        },
    )
}

#[test]
fn git_operations_notify_success_and_failure() {
    let fake = Fake::default();
    let ok = draft_of(&git("push", None), 0, &fake).unwrap();
    assert_eq!((ok.severity, ok.persistent), (Severity::Success, false));
    assert_eq!(ok.message.key(), "notifications-git-pushed");
    let failed = draft_of(&git("pull", Some(ErrorCode::GitConflict)), 0, &fake).unwrap();
    assert_eq!((failed.severity, failed.persistent), (Severity::Error, true));
    assert_eq!(failed.target, Some(Target::ProjectGit("p1".into())));
    assert!(draft_of(&git("push", Some(ErrorCode::Cancelled)), 0, &fake).is_none());
    assert!(draft_of(&git("stage", None), 0, &fake).is_none());
}

#[test]
fn a_long_command_is_announced_when_nobody_looks() {
    let draft = |id: &str, duration, exit| {
        let ended = nexora_terminal::CommandEnded {
            id: id.into(),
            program: "cargo".into(),
            exit,
            duration,
            ..Default::default()
        };
        draft_of(&event(nexora_terminal::COMMAND_ENDED, ended), 0, &Fake::default())
    };
    let done = draft("s1", 30_000, Some(0)).unwrap();
    assert_eq!(
        (done.message.key(), done.severity),
        ("notifications-terminal-done", Severity::Success)
    );
    assert_eq!(done.target, Some(Target::Terminal("s1".into())));
    assert_eq!(draft("s1", 40_000, Some(3)).unwrap().severity, Severity::Error);
    assert!(draft("s1", 29_999, Some(0)).is_none(), "a short one");
    assert!(draft("watched", 90_000, Some(0)).is_none());
}

#[test]
fn workflows_that_end_are_announced() {
    use nexora_github::RunState;
    let draft = |state| {
        let done = crate::github::WorkflowCompleted {
            project_id: "p1".into(),
            run: 7,
            workflow: "CI".into(),
            branch: "main".into(),
            state,
        };
        draft_of(
            &event(crate::github::WORKFLOW_COMPLETED, done),
            0,
            &Fake::default(),
        )
    };
    let ok = draft(RunState::Success).unwrap();
    assert_eq!((ok.severity, ok.persistent), (Severity::Success, false));
    assert_eq!(ok.target, Some(Target::Actions("p1".into())));
    let failed = draft(RunState::Failure).unwrap();
    assert_eq!((failed.severity, failed.persistent), (Severity::Error, true));
    assert!(draft(RunState::Cancelled).is_none());
}

#[test]
fn news_of_a_pull_request_open_it() {
    use nexora_github::PullNews;
    let draft = |project: Option<&str>, news| {
        let change = crate::github::PullChange {
            project_id: project.map(Into::into),
            repository: "octo/demo".into(),
            number: 7,
            title: "Faster start".into(),
            news,
        };
        draft_of(&event(crate::github::PULL_NEWS, change), 0, &Fake::default()).unwrap()
    };
    let changes = draft(Some("p1"), PullNews::ChangesAsked("ana".into()));
    assert_eq!((changes.severity, changes.persistent), (Severity::Warning, true));
    let target = Target::Pull("p1".into(), 7);
    assert_eq!(Target::parse(&target.as_string()), Some(target.clone()));
    assert_eq!(changes.target, Some(target));
    let approved = draft(None, PullNews::Approved("ana".into()));
    assert_eq!(approved.target, Some(Target::MyPulls));
    assert_ne!(approved.key, changes.key);
}

#[test]
fn conflicts_are_announced() {
    let detected = nexora_git::ConflictDetected {
        project_id: "p1".into(),
        files: 2,
    };
    let event = event(nexora_git::CONFLICT_DETECTED, detected);
    let draft = draft_of(&event, 0, &Fake::default()).unwrap();
    assert_eq!(draft.severity, Severity::Warning);
    assert_eq!(draft.target, Some(Target::ProjectGit("p1".into())));
}

#[test]
fn commands_started_by_nexora_report_failures_and_long_runs() {
    let mut fake = Fake::default();
    fake.sessions.insert("cmd".into(), ("npm test".into(), true, 0));
    fake.sessions
        .insert("shell".into(), ("PowerShell".into(), false, 0));
    let exit = |id: &str, code| {
        event(
            nexora_terminal::manager::SESSION_EXITED,
            nexora_terminal::manager::SessionEvent {
                id: id.into(),
                project_id: String::new(),
                exit_code: Some(code),
            },
        )
    };
    assert_eq!(
        draft_of(&exit("cmd", 1), 1_000, &fake).unwrap().severity,
        Severity::Error
    );
    assert!(draft_of(&exit("cmd", 0), 1_000, &fake).is_none());
    assert_eq!(
        draft_of(&exit("cmd", 0), 60_000, &fake).unwrap().severity,
        Severity::Success
    );
    assert!(draft_of(&exit("shell", 1), 60_000, &fake).is_none());
}

#[test]
fn an_expired_github_connection_is_announced() {
    let fake = Fake::default();
    let changed = |status: &str| {
        event(
            nexora_github::ACCOUNT_CHANGED,
            nexora_github::AccountChanged {
                connected: true,
                status: status.into(),
            },
        )
    };
    assert!(draft_of(&changed("connected"), 0, &fake).is_none());
    assert_eq!(
        draft_of(&changed("expired"), 0, &fake).unwrap().target,
        Some(Target::GitHubSettings)
    );
}

#[test]
fn a_burst_of_successes_makes_one_notification() {
    let mut batcher = Batcher::default();
    let fake = Fake::default();
    let mut out = Vec::new();
    for i in 0..50 {
        let draft = draft_of(&git("push", None), i, &fake).unwrap();
        out.extend(batcher.push(draft, i));
    }
    assert_eq!(out.len(), 0);
    assert_eq!(batcher.flush(GROUP_WINDOW - 1).len(), 0);
    let sent = batcher.flush(GROUP_WINDOW);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].count, 50);
    assert_eq!(sent[0].title().key(), "notifications-git-pushedMany");
}

#[test]
fn duplicates_are_dropped_and_toasts_are_limited_per_category() {
    let mut batcher = Batcher::default();
    let fake = Fake::default();
    let failed = || rules_failed(&fake);
    assert_eq!(batcher.push(failed(), 0).len(), 1);
    assert_eq!(batcher.push(failed(), DUPLICATE_WINDOW - 1).len(), 0);
    assert_eq!(batcher.push(failed(), DUPLICATE_WINDOW).len(), 1);

    let mut batcher = Batcher::default();
    let mut toasts = 0;
    for i in 0..10 {
        let mut draft = draft_of(&git("push", Some(ErrorCode::GitAuthRequired)), 0, &fake).unwrap();
        draft.key = format!("k{i}");
        let sent = batcher.push(draft, 0);
        assert_eq!(sent.len(), 1, "kept even without a toast");
        toasts += usize::from(sent[0].toast);
    }
    assert_eq!(toasts, RATE_LIMIT);
}

fn rules_failed(fake: &Fake) -> Draft {
    draft_of(&git("fetch", Some(ErrorCode::GitAuthRequired)), 0, fake).unwrap()
}

#[test]
fn notifications_are_kept_then_purged() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("n.db")).unwrap();
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    let mut batcher = Batcher::default();
    let draft = rules_failed(&Fake::default());
    let n = batcher.push(draft, 1_000).remove(0);
    store(&db, &n).unwrap();
    let count = || {
        db.read(|c| nexora_db::queries::notifications::count_notifications(c).db())
            .unwrap()
    };
    assert_eq!(count(), 1);
    assert_eq!(purge(&db, 1_000).unwrap(), 0);
    let later = 1_000 + i64::try_from(RETENTION.as_millis()).unwrap() + 1;
    assert_eq!(purge(&db, later).unwrap(), 1);
    assert_eq!(count(), 0);
}

fn registry() -> Registry {
    let store = Box::new(nexora_settings::MemoryStore::default());
    Registry::new(definitions::all(), store, None, Arc::new(SystemClock)).unwrap()
}

#[test]
fn the_centre_lists_reads_and_removes() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("n.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    let bus = Bus::new(Arc::new(SystemClock));
    let changes = bus.subscribe(events::names(&[CENTER_CHANGED]), 8);
    let center = Center::new(db.clone(), bus.clone());
    let mut batcher = Batcher::default();
    let failed = batcher.push(rules_failed(&Fake::default()), 1_000).remove(0);
    store(&db, &failed).unwrap();
    let pushed = draft_of(&git("push", None), 0, &Fake::default()).unwrap();
    batcher.push(pushed.clone(), 2_000);
    batcher.push(pushed, 2_000);
    let pushed = batcher.flush(2_000 + GROUP_WINDOW).remove(0);
    store(&db, &pushed).unwrap();

    // The last one first, with its texts and what it opens.
    let list = center.list(None, false, 10).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].title.key(), "notifications-git-pushedMany");
    assert!(
        list[0]
            .title
            .args()
            .any(|(k, v)| k == "count" && *v == Arg::Number(2.0))
    );
    assert_eq!(list[1].severity, Severity::Error);
    assert_eq!(
        list[1].description.as_ref().map(Msg::key),
        failed.draft.description.as_ref().map(Msg::key)
    );
    assert_eq!(list[1].target, Some(Target::ProjectGit("p1".into())));
    assert_eq!(center.list(Some(Category::Tasks), false, 10).unwrap().len(), 0);

    center.set_read(&list[0].id, true).unwrap();
    assert_eq!(center.unread().unwrap(), 1);
    assert_eq!(center.list(None, true, 10).unwrap()[0].id, list[1].id);
    center.read_all(Some(Category::GitHub)).unwrap();
    assert_eq!(center.unread().unwrap(), 1);
    center.read_all(None).unwrap();
    assert_eq!(center.unread().unwrap(), 0);
    center.delete(&list[0].id).unwrap();
    assert_eq!(center.list(None, false, 10).unwrap().len(), 1);
    center.clear().unwrap();
    assert_eq!(center.list(None, false, 10).unwrap().len(), 0);
    // Told of each change, not of what changed nothing.
    let mut told = 0;
    while changes.try_recv().is_some() {
        told += 1;
    }
    assert_eq!(told, 4);
}

#[test]
fn targets_are_read_back() {
    for target in [
        Target::ProjectGit("a".into()),
        Target::Actions("a".into()),
        Target::Terminal("t".into()),
        Target::Projects,
        Target::GitHubSettings,
        Target::Tasks(None),
        Target::Tasks(Some("x".into())),
    ] {
        assert_eq!(Target::parse(&target.as_string()), Some(target));
    }
    assert_eq!(Target::parse(""), None);
    assert_eq!(Target::parse("project:a:other"), None);
}

#[test]
fn a_kept_message_must_be_one_of_the_notifications() {
    assert!(stored_msg("settings-sections-git".into(), "{}").is_none());
    assert!(stored_msg("notifications-git-pushed".into(), "broken").is_none());
}

#[test]
fn each_category_is_announced_as_chosen() {
    let settings = registry();
    let made = || {
        Batcher::default()
            .push(rules_failed(&Fake::default()), 0)
            .remove(0)
    };
    let applied = |minute| Preferences(&settings).apply(made(), minute);
    let n = applied(0).unwrap();
    assert!(n.toast && n.center && n.system && !n.sound);

    let set = |key: &str, value: serde_json::Value| settings.set(&[(key, value)]).unwrap();
    set(definitions::NOTIFY_GIT, "center,sound".into());
    let n = applied(0).unwrap();
    assert!(!n.toast && n.center && !n.system && n.sound);
    set(definitions::NOTIFY_GIT, "".into());
    assert!(applied(0).is_none());
    assert!(
        settings
            .set(&[(definitions::NOTIFY_GIT, "popup".into())])
            .is_err()
    );
    let channels = Channels::parse("center,sound");
    assert_eq!(channels.to_setting(), "center,sound");
}

#[test]
fn quiet_hours_keep_everything_but_errors_silent() {
    let settings = registry();
    let set = |key: &str, value: serde_json::Value| settings.set(&[(key, value)]).unwrap();
    let preferences = Preferences(&settings);
    let (late, noon) = (23 * 60, 12 * 60);
    assert!(!preferences.quiet(late));
    set(definitions::QUIET_HOURS, true.into());
    // 22:00 to 08:00, over midnight; the end is not quiet.
    assert!(preferences.quiet(late) && preferences.quiet(0) && preferences.quiet(8 * 60 - 1));
    assert!(!preferences.quiet(8 * 60) && !preferences.quiet(noon));
    set(definitions::QUIET_FROM, "11:30".into());
    set(definitions::QUIET_TO, "13:00".into());
    assert!(preferences.quiet(noon) && !preferences.quiet(late));

    let error = Batcher::default()
        .push(rules_failed(&Fake::default()), 0)
        .remove(0);
    let mut warning = error.clone();
    warning.draft.severity = Severity::Warning;
    let quiet = preferences.apply(warning.clone(), noon).unwrap();
    assert!(quiet.center && !quiet.toast && !quiet.system);
    assert!(preferences.apply(error.clone(), noon).unwrap().toast);
    set(definitions::QUIET_LETS_ERRORS, false.into());
    assert!(!preferences.apply(error, noon).unwrap().toast);
    set(definitions::QUIET_HOURS, false.into());
    set(definitions::DO_NOT_DISTURB, true.into());
    assert!(!preferences.apply(warning, late).unwrap().toast);
}

#[test]
fn events_of_the_bus_become_kept_notifications() {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("n.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    let clock: Arc<dyn nexora_core::Clock> = Arc::new(SystemClock);
    let bus = Bus::new(clock.clone());
    let projects = Arc::new(nexora_projects::Repository::new(db.clone(), clock.clone()));
    let sys = nexora_terminal::shells::System {
        getenv: Box::new(|_| String::new()),
        look_path: Box::new(|_| None),
        wsl: Box::new(Vec::new),
    };
    let terminals = Arc::new(nexora_terminal::Manager::new(
        nexora_terminal::shells::Detector::new(sys),
        bus.clone(),
        clock,
    ));
    let notified = bus.subscribe(events::names(&[NOTIFIED]), 4);
    start(&bus, db.clone(), projects, terminals, Arc::new(registry()));
    bus.publish(
        nexora_discovery::events::COMPLETED,
        nexora_discovery::events::Completed {
            run_id: "r".into(),
            totals: nexora_discovery::types::Totals::default(),
            new: 3,
            missing: 0,
            duration_ms: 10,
            cancelled: false,
        },
    );
    let event = notified.recv_timeout(Duration::from_secs(5)).unwrap();
    let n = event.payload::<Notification>().unwrap();
    assert_eq!(n.title().key(), "notifications-discovery-new");
    bus.close();
    let kept = db
        .read(|c| nexora_db::queries::notifications::count_notifications(c).db())
        .unwrap();
    assert_eq!(kept, 1);
}

#[test]
fn tasks_due_are_told_together() {
    use crate::tasks::{TASKS_DUE, TasksDue, When};
    let task = |id: &str| (id.to_string(), format!("Task {id}"));
    let one = TasksDue {
        when: When::Tomorrow,
        tasks: vec![task("t1")],
    };
    let draft = draft_of(&event(TASKS_DUE, one), 0, &Fake::default()).unwrap();
    assert_eq!(draft.message.key().to_string(), "notifications-tasks-tomorrow");
    assert_eq!(draft.target, Some(Target::Tasks(Some("t1".into()))));
    assert!(!draft.persistent);
    let several = TasksDue {
        when: When::Late,
        tasks: vec![task("t1"), task("t2")],
    };
    let draft = draft_of(&event(TASKS_DUE, several), 0, &Fake::default()).unwrap();
    assert_eq!(draft.message.key().to_string(), "notifications-tasks-lateMany");
    assert_eq!(draft.target, Some(Target::Tasks(None)));
    assert_eq!(draft.severity, Severity::Warning);
    // The database takes the category.
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).unwrap();
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    for n in Batcher::default().push(draft, 1) {
        store(&db, &n).unwrap();
    }
}

#[test]
fn an_exported_text_is_never_a_formula() {
    let rows = [
        vec!["=1+1".to_string(), "a \"b\", c".into()],
        vec!["line\nnext".into()],
    ];
    assert_eq!(
        csv(&rows),
        "\u{feff}\"'=1+1\",\"a \"\"b\"\", c\"\r\n\"line\nnext\"\r\n"
    );
}

#[test]
fn what_nexora_says_about_itself_is_kept() {
    use crate::startup::{BACKUP_FAILED, BackupFailed};
    use crate::updates::{UPDATE_READY, UpdateReady};
    let fake = Fake::default();
    let ready = UpdateReady {
        version: "9.0.0".into(),
    };
    let drafts = [
        draft_of(&event(UPDATE_READY, ready), 0, &fake).unwrap(),
        draft_of(
            &event(
                BACKUP_FAILED,
                BackupFailed {
                    code: ErrorCode::DiskFull,
                },
            ),
            0,
            &fake,
        )
        .unwrap(),
        draft_of(&event(crate::storage::DISK_LOW, ()), 0, &fake).unwrap(),
    ];
    let targets = drafts.each_ref().map(|d| d.target.clone().unwrap());
    assert_eq!(targets, [Target::Updates, Target::Storage, Target::Storage]);
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("t.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    for draft in drafts {
        assert!(draft.persistent);
        assert_eq!(draft.category, Category::System);
        for n in Batcher::default().push(draft, 1) {
            store(&db, &n).unwrap();
        }
    }
    let kept = Center::new(db, Bus::new(Arc::new(SystemClock)))
        .list(Some(Category::System), false, 10)
        .unwrap();
    assert_eq!(kept.len(), 3);
    assert!(kept.iter().all(|n| n.target.is_some() && n.description.is_some()));
}

/// The table refuses a category it does not know.
#[test]
fn the_database_takes_every_category() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("t.db")).unwrap();
    nexora_db::migrate::migrate(&db, &dir.path().join("b"), std::time::SystemTime::now()).unwrap();
    for category in Category::ALL {
        let draft = Draft {
            category,
            ..draft_of(&git("pull", Some(ErrorCode::GitConflict)), 0, &Fake::default()).unwrap()
        };
        for n in Batcher::default().push(draft, 1) {
            store(&db, &n).unwrap();
        }
    }
}
