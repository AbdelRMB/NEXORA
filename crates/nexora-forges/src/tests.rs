//! A server that answers like GitLab and Bitbucket.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock};
use nexora_db::Db;
use nexora_secrets::Store;

use super::*;

/// The questions received: first line, authorization, body.
type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

fn database(dir: &tempfile::TempDir) -> Arc<Db> {
    let db = Db::open(&dir.path().join("test.db")).unwrap();
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    Arc::new(db)
}

struct World {
    forges: Forges,
    clock: Arc<FakeClock>,
    seen: Seen,
    _dir: tempfile::TempDir,
}

fn world(answer: impl Fn(&str, &str, &str) -> (u16, String) + Send + 'static) -> World {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let kept = seen.clone();
    let url = base.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let first = first.trim().trim_end_matches(" HTTP/1.1").to_string();
            let (mut length, mut token) = (0, String::new());
            loop {
                let mut header = String::new();
                reader.read_line(&mut header).unwrap();
                let Some((name, value)) = header.split_once(':') else {
                    break;
                };
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => length = value.trim().parse().unwrap(),
                    "authorization" => token = value.trim().to_string(),
                    _ => {}
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            let (status, text) = answer(&first, &token, &body);
            let text = text.replace("BASE", &url);
            kept.lock().unwrap().push((first, token, body));
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ));
    let db = database(&dir);
    World {
        forges: Forges::new(db, Arc::new(Store::memory()), clock.clone(), Some(base)),
        clock,
        seen,
        _dir: dir,
    }
}

fn gitlab() -> Place {
    Place::new(Kind::GitLab, "gitlab.com", "group/sub", "app").unwrap()
}

fn bitbucket() -> Place {
    Place::new(Kind::Bitbucket, "bitbucket.org", "team", "app").unwrap()
}

#[test]
fn a_place_is_checked_and_has_its_pages() {
    assert_eq!(
        gitlab().change_url(3),
        "https://gitlab.com/group/sub/app/-/merge_requests/3"
    );
    assert_eq!(
        bitbucket().change_url(3),
        "https://bitbucket.org/team/app/pull-requests/3"
    );
    for (host, owner, name) in [
        ("gitlab.com", "..", "app"),
        ("gitlab.com", "a", "b?x"),
        ("gitlab.com", "a//b", "c"),
        ("gitlab.com", "", "c"),
        ("gitlab", "a", "b"),
        ("gitlab.com:80", "a", "b"),
        ("a@gitlab.com", "a", "b"),
    ] {
        assert!(
            Place::new(Kind::GitLab, host, owner, name).is_err(),
            "{host} {owner} {name}"
        );
    }
    assert!(Place::new(Kind::Bitbucket, "bitbucket.org", "a/b", "c").is_err());
}

#[test]
fn a_public_repository_of_gitlab_needs_no_account() {
    let w = world(|first, _, _| {
        let at = "GET /api/gitlab/projects/group%2Fsub%2Fapp";
        let Some(path) = first.strip_prefix(at) else {
            return (404, "{}".into());
        };
        let body = match path.split('?').next().unwrap() {
            "" => {
                r#"{"description":"An app","default_branch":"main","visibility":"public","issues_enabled":true}"#
            }
            "/merge_requests" => {
                r#"[{"iid":7,"title":"Faster\u202e","description":"**Why**","state":"opened","draft":true,"author":{"username":"ann"},"source_branch":"fast","target_branch":"main","updated_at":"2026-01-02T10:00:00.123Z","user_notes_count":2}]"#
            }
            "/issues" => {
                r#"[{"iid":3,"title":"Slow","description":null,"state":"closed","author":{"username":"bob"},"labels":["bug"],"updated_at":"2026-01-02T10:00:00Z","user_notes_count":0}]"#
            }
            "/pipelines" => {
                r#"[{"id":99,"status":"failed","ref":"main","sha":"0123456789abcdef","created_at":"2026-01-02T10:00:00Z"},{"id":98,"status":"manual","ref":null,"sha":"","created_at":""}]"#
            }
            "/merge_requests/7/notes" => {
                r#"[{"author":{"username":"bob"},"body":"Good","created_at":"2026-01-02T10:00:00Z","system":false},{"author":{"username":"bob"},"body":"approved","created_at":"","system":true}]"#
            }
            _ => return (404, "{}".into()),
        };
        (200, body.into())
    });
    let (f, place) = (&w.forges, gitlab());
    let repository = f.repository(&place).unwrap();
    assert_eq!((repository.branch.as_str(), repository.private), ("main", false));
    let changes = f.changes(&place, false, 1).unwrap();
    assert!(!changes.more);
    let change = &changes.list[0];
    assert_eq!(
        (change.number, change.title.as_str(), change.draft),
        (7, "Faster", true)
    );
    assert_eq!((change.author.as_str(), change.source.as_str()), ("ann", "fast"));
    assert_eq!(change.updated, 1_767_348_000_000);
    let issue = f.issues(&place, true, 1).unwrap().list.remove(0);
    assert_eq!(
        (issue.stage, issue.labels),
        (Stage::Closed, vec!["bug".to_string()])
    );
    let runs = f.runs(&place, 1).unwrap().list;
    assert_eq!(
        (runs[0].state, runs[0].commit.as_str()),
        (RunState::Failed, "01234567")
    );
    assert_eq!(runs[1].state, RunState::Waiting);
    let comments = f.comments(&place, Subject::Change(7)).unwrap();
    assert_eq!(comments.len(), 1);
    assert!(
        w.seen
            .lock()
            .unwrap()
            .iter()
            .all(|(_, token, _)| token.is_empty())
    );
}

#[test]
fn bitbucket_is_read_with_the_same_words() {
    let w = world(|first, token, _| {
        if first == "POST /site/oauth2/access_token" {
            // key:s3cret
            return if token == "Basic a2V5OnMzY3JldA==" {
                (200, r#"{"access_token":"abc","expires_in":7200}"#.into())
            } else {
                (400, r#"{"error":"invalid_grant"}"#.into())
            };
        }
        if token != "Bearer abc" {
            return (404, "{}".into());
        }
        let body = match first.split('?').next().unwrap() {
            "GET /api/bitbucket/user" => r#"{"display_name":"Ann"}"#,
            "GET /api/bitbucket/repositories/team/app" => {
                r#"{"description":"","mainbranch":{"name":"main"},"is_private":true}"#
            }
            "GET /api/bitbucket/repositories/team/app/pullrequests" => {
                r#"{"values":[{"id":5,"title":"Fix","state":"MERGED","author":{"display_name":"Bob"},"source":{"branch":{"name":"fix"}},"destination":{"branch":{"name":"main"}},"updated_on":"2026-01-02T10:00:00.5+00:00","comment_count":1}],"next":"x"}"#
            }
            "GET /api/bitbucket/repositories/team/app/pipelines/" => {
                r#"{"values":[{"build_number":12,"state":{"name":"COMPLETED","result":{"name":"SUCCESSFUL"}},"target":{"ref_name":"main","commit":{"hash":"abcdef0123"}},"created_on":"2026-01-02T10:00:00Z"},{"build_number":13,"state":{"name":"IN_PROGRESS"},"target":{}}]}"#
            }
            "GET /api/bitbucket/repositories/team/app/pullrequests/5/comments" => {
                r#"{"values":[{"user":{"display_name":"Ann"},"content":{"raw":"Yes"},"created_on":""},{"deleted":true}]}"#
            }
            _ => return (404, "{}".into()),
        };
        (200, body.into())
    });
    let (f, place) = (&w.forges, bitbucket());
    assert_eq!(f.repository(&place).unwrap_err().code(), ErrorCode::ForgeNotFound);
    let refused = f.connect_bitbucket("key", "wrong").unwrap_err();
    assert_eq!(refused.code(), ErrorCode::ForgeAppRefused);
    assert_eq!(f.accounts().unwrap(), []);
    assert_eq!(f.connect_bitbucket("key", "s3cret").unwrap().login, "Ann");
    assert!(f.repository(&place).unwrap().private);
    let changes = f.changes(&place, true, 1).unwrap();
    assert!(changes.more);
    assert_eq!(
        (changes.list[0].stage, changes.list[0].target.as_str()),
        (Stage::Merged, "main")
    );
    let runs = f.runs(&place, 1).unwrap().list;
    assert_eq!(
        (runs[0].state, runs[1].state),
        (RunState::Passed, RunState::Running)
    );
    assert_eq!(f.comments(&place, Subject::Change(5)).unwrap().len(), 1);
    // The token of the consumer is asked for again once it ends.
    let asked = |w: &World| {
        let seen = w.seen.lock().unwrap();
        seen.iter()
            .filter(|(first, _, _)| first.starts_with("POST"))
            .count()
    };
    let before = asked(&w);
    w.clock.advance(Duration::from_hours(2));
    f.repository(&place).unwrap();
    assert_eq!(asked(&w), before + 1);
    f.disconnect("bitbucket.org").unwrap();
    assert_eq!(f.repository(&place).unwrap_err().code(), ErrorCode::ForgeNotFound);
}

#[test]
fn gitlab_is_connected_in_the_browser_and_its_tokens_are_replaced() {
    let polls = Mutex::new(0);
    let w = world(move |first, token, body| {
        match first {
        "POST /oauth/authorize_device" if body.contains("client_id=good") => (
            200,
            r#"{"device_code":"dc","user_code":"ABCD","verification_uri":"BASE/oauth/device","expires_in":300,"interval":0}"#.into(),
        ),
        "POST /oauth/authorize_device" => (401, r#"{"error":"invalid_client"}"#.into()),
        "POST /oauth/token" if body.contains("device_code=dc") => {
            let mut polls = polls.lock().unwrap();
            *polls += 1;
            if *polls == 1 {
                (400, r#"{"error":"authorization_pending"}"#.into())
            } else {
                (200, r#"{"access_token":"one","refresh_token":"r1","expires_in":7200}"#.into())
            }
        }
        "POST /oauth/token" if body.contains("refresh_token=r1") => (
            200,
            r#"{"access_token":"two","refresh_token":"r2","expires_in":7200}"#.into(),
        ),
        "POST /oauth/token" => (400, r#"{"error":"invalid_grant"}"#.into()),
        "GET /api/gitlab/user" => (200, r#"{"username":"ann"}"#.into()),
        _ if token == "Bearer one" || token == "Bearer two" => (200, r#"{"visibility":"private"}"#.into()),
        _ => (401, "{}".into()),
    }
    });
    let f = &w.forges;
    let place = Place::new(Kind::GitLab, "git.example.com", "a", "b").unwrap();
    assert_eq!(
        f.approve("git.example.com", "bad").unwrap_err().code(),
        ErrorCode::ForgeAppRefused
    );
    assert_eq!(
        f.repository(&place).unwrap_err().code(),
        ErrorCode::ForgeAccountNeeded
    );
    let approval = f.approve("https://git.example.com/", "good").unwrap();
    assert_eq!(approval.code, "ABCD");
    let account = f.wait(&approval.id).unwrap();
    assert_eq!(
        (account.host.as_str(), account.login.as_str()),
        ("git.example.com", "ann")
    );
    assert!(f.repository(&place).unwrap().private);
    let last = |w: &World| w.seen.lock().unwrap().last().unwrap().1.clone();
    assert_eq!(last(&w), "Bearer one");
    // Two hours later the token is replaced; then the server refuses.
    w.clock.advance(Duration::from_hours(2));
    f.repository(&place).unwrap();
    assert_eq!(last(&w), "Bearer two");
    w.clock.advance(Duration::from_hours(2));
    assert_eq!(f.repository(&place).unwrap_err().code(), ErrorCode::ForgeExpired);
    // The account stays, to be connected again.
    assert_eq!(f.accounts().unwrap().len(), 1);
    // The token of a server never goes to another one.
    let other = Place::new(Kind::GitLab, "gitlab.com", "a", "b").unwrap();
    assert_eq!(
        f.repository(&other).unwrap_err().code(),
        ErrorCode::ForgeAccountNeeded
    );
    assert_eq!(last(&w), "");
}

#[test]
fn an_approval_can_be_given_up() {
    let w = world(|first, _, _| {
        match first {
        "POST /oauth/authorize_device" => (
            200,
            r#"{"device_code":"dc","user_code":"ABCD","verification_uri":"BASE/oauth/device","expires_in":300,"interval":0}"#.into(),
        ),
        _ => (400, r#"{"error":"authorization_pending"}"#.into()),
    }
    });
    let approval = w.forges.approve("gitlab.com", "good").unwrap();
    w.forges.give_up(&approval.id);
    assert_eq!(
        w.forges.wait(&approval.id).unwrap_err().code(),
        ErrorCode::Cancelled
    );
    assert_eq!(
        w.forges.wait(&approval.id).unwrap_err().code(),
        ErrorCode::NotFound
    );
}

/// The real ones, on public repositories.
#[test]
#[ignore = "asks gitlab.com and bitbucket.org"]
fn the_real_forges_answer() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir);
    let f = Forges::new(
        db,
        Arc::new(Store::memory()),
        Arc::new(nexora_core::SystemClock),
        None,
    );
    for (kind, owner, name) in [
        (Kind::GitLab, "gitlab-org", "gitlab-runner"),
        (Kind::Bitbucket, "atlassian", "aui"),
    ] {
        let place = Place::new(kind, kind.public(), owner, name).unwrap();
        assert_ne!(f.repository(&place).unwrap().branch, "");
        let change = f.changes(&place, true, 1).unwrap().list.remove(0);
        assert!(change.number > 0 && change.updated > 0 && !change.source.is_empty());
        assert!(f.runs(&place, 1).unwrap().list[0].created > 0);
        let comments = f.comments(&place, Subject::Change(change.number));
        assert_eq!(comments.is_err(), kind == Kind::GitLab);
        assert_eq!(
            f.issues(&place, false, 1).unwrap().list.is_empty(),
            kind == Kind::Bitbucket
        );
    }
}
