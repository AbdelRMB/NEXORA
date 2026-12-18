use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock};
use nexora_db::Db;

use super::*;

fn store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000),
    ));
    (Store::new(db, clock), dir)
}

fn profile(name: &str) -> Profile {
    Profile {
        name: name.into(),
        kind: "general".into(),
        dir_mode: "project".into(),
        ..Profile::default()
    }
}

fn command(name: &str, text: &str) -> Command {
    Command {
        name: name.into(),
        command: text.into(),
        ..Command::default()
    }
}

#[test]
fn fingerprints_are_sha256() {
    assert_eq!(
        fingerprint("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn a_changed_startup_command_loses_its_approval() {
    let (s, _d) = store();
    let mut p = profile("  Dev  ");
    p.startup = "pnpm dev".into();
    p.env.insert("PORT".into(), "3000".into());
    let p = s.save_profile(p).unwrap();
    assert_eq!(p.name, "Dev");
    assert!(!p.approved);
    s.approve_startup(&p.id).unwrap();
    let mut p = s.profile(&p.id).unwrap();
    assert!(p.approved);
    assert_eq!(p.env.get("PORT").map(String::as_str), Some("3000"));
    p.name = "Dev server".into();
    let mut p = s.save_profile(p).unwrap();
    assert!(p.approved, "same command: still approved");
    p.startup = "pnpm dev --open".into();
    let p = s.save_profile(p).unwrap();
    assert!(!p.approved);
    let copy = s.duplicate_profile(&p.id, "Copy").unwrap();
    assert_ne!(copy.id, p.id);
    assert_eq!(s.profiles("").unwrap().len(), 2);
    s.reorder_profiles(&[copy.id.clone(), p.id.clone()]).unwrap();
    assert_eq!(s.profiles("").unwrap()[0].id, copy.id);
    s.delete_profile(&copy.id).unwrap();
    assert_eq!(s.profile(&copy.id).unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn profiles_are_validated() {
    let (s, _d) = store();
    let field = |p: Profile| {
        s.save_profile(p)
            .unwrap_err()
            .params()
            .get("field")
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(field(profile("")), "name");
    assert_eq!(
        field(Profile {
            kind: "x".into(),
            ..profile("a")
        }),
        "kind"
    );
    assert_eq!(
        field(Profile {
            args: "\"open".into(),
            ..profile("a")
        }),
        "args"
    );
    let mut env = profile("a");
    env.env.insert("1BAD".into(), "x".into());
    assert_eq!(field(env), "env");
    for bad in ["..\\x", "C:\\x", "\\x", "/x", "a/../../x"] {
        let p = Profile {
            dir_mode: "relative".into(),
            dir_value: bad.into(),
            ..profile("a")
        };
        assert_eq!(field(p), "dir", "{bad}");
    }
    let ok = s
        .save_profile(Profile {
            dir_mode: "relative".into(),
            dir_value: "web\\app".into(),
            ..profile("a")
        })
        .unwrap();
    assert_eq!(ok.dir_value, "web\\app");
}

#[test]
fn profiles_resolve_their_folder_inside_the_project() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("web")).unwrap();
    let p = Profile {
        dir_mode: "relative".into(),
        dir_value: "web".into(),
        ..profile("a")
    };
    let got = p.resolve_dir(Some(dir.path())).unwrap().unwrap();
    assert!(got.ends_with("web"));
    assert_eq!(
        p.resolve_dir(None).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let home = Profile {
        dir_mode: "home".into(),
        ..profile("a")
    };
    assert_eq!(home.resolve_dir(Some(dir.path())).unwrap(), None);
}

#[test]
fn commands_keep_their_approval_until_the_text_changes() {
    let (s, _d) = store();
    let c = s.save_command(command("Build", "cargo build")).unwrap();
    assert!(!c.approved);
    s.approve_command(&c.id).unwrap();
    let mut c = s.command(&c.id).unwrap();
    assert!(c.approved);
    c.favorite = true;
    let mut c = s.save_command(c).unwrap();
    assert!(c.approved && c.favorite);
    c.command = "cargo build --release".into();
    let c = s.save_command(c).unwrap();
    assert!(!c.approved);
    assert_eq!(
        s.save_command(command("x", "a\nb")).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    s.delete_command(&c.id).unwrap();
    assert_eq!(s.commands("").unwrap(), Vec::<Command>::new());
}

#[test]
fn runs_are_recorded_with_their_exit_code() {
    let (s, _d) = store();
    let c = s.save_command(command("Test", "cargo test")).unwrap();
    s.record_run(&HistoryEntry {
        command_id: c.id.clone(),
        name: c.name.clone(),
        command: c.command.clone(),
        session_id: "s1".into(),
        ..HistoryEntry::default()
    })
    .unwrap();
    s.record_exit("s1", 3).unwrap();
    let h = s.history("", 10).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].exit_code, Some(3));
    assert_eq!(s.command(&c.id).unwrap().run_count, 1);
}

#[test]
fn the_layout_round_trips() {
    let (s, _d) = store();
    assert_eq!(s.layout().unwrap(), (String::new(), Vec::new()));
    let session = SavedSession {
        id: Id::new().as_str().to_string(),
        title: "dev".into(),
        shell_id: "pwsh".into(),
        dir: std::env::temp_dir().display().to_string(),
        content: "hello".into(),
        ..SavedSession::default()
    };
    s.save_layout("{\"tabs\":[]}", std::slice::from_ref(&session))
        .unwrap();
    let (layout, sessions) = s.layout().unwrap();
    assert_eq!(layout, "{\"tabs\":[]}");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].content, "hello");
    assert_eq!(
        s.save_layout("not json", &[]).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let bad = SavedSession {
        id: "nope".into(),
        ..session
    };
    assert_eq!(
        s.save_layout("{}", &[bad]).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
}
