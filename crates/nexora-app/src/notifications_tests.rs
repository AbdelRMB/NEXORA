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
    store(&db, &n).unwrap();
    assert_eq!(clear(&db).unwrap(), 1);
    assert_eq!(count(), 0);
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
    start(&bus, db.clone(), projects, terminals);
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
