//! Tests of the client and the account against a local server.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use nexora_core::{Bus, ErrorCode, FakeClock};
use nexora_db::Db;
use nexora_secrets::{Secret, Store};

use crate::test_server::{Reply, Server};
use crate::*;
use crate::{slots, wire};

pub(crate) struct Fixture {
    _dir: tempfile::TempDir,
    pub(crate) db: Arc<Db>,
    pub(crate) bus: Bus,
    pub(crate) clock: Arc<FakeClock>,
    pub(crate) store: Arc<Store>,
    pub(crate) client: Client,
    pub(crate) auth: Arc<Auth>,
}

pub(crate) fn fixture(api: &str, oauth: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    let bus = Bus::default();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    ));
    let mut cfg = Config::new(db.clone(), bus.clone(), clock.clone());
    cfg.base_url = api.to_string();
    cfg.retry_delay = Duration::from_millis(1);
    let client = Client::new(cfg);
    let store = Arc::new(Store::memory());
    let mut acfg = AuthConfig::new(db.clone(), store.clone(), bus.clone(), "client-id");
    acfg.oauth_url = oauth.to_string();
    acfg.min_interval = Duration::from_millis(5);
    let auth = Auth::new(acfg, &client);
    Fixture {
        _dir: dir,
        db,
        bus,
        clock,
        store,
        client,
        auth,
    }
}

const USER: &str = r#"{"id":42,"login":"octo","name":"Octo Cat","avatar_url":"https://a/42"}"#;

/// A server whose `/user` accepts the token `good`.
fn user_server(extra: impl Fn(&test_server::Request) -> Option<Reply> + Send + Sync + 'static) -> Server {
    Server::start(move |req| {
        if let Some(r) = extra(req) {
            return r;
        }
        if req.path == "/user" {
            return if req.headers.get("authorization").map(String::as_str) == Some("Bearer good") {
                Reply::json(200, USER).header("X-OAuth-Scopes", "repo, read:org")
            } else {
                Reply::json(401, r#"{"message":"Bad credentials"}"#)
            };
        }
        Reply::json(404, r#"{"message":"Not Found"}"#)
    })
}

#[test]
fn a_token_connects_the_account_and_stays_in_the_vault() {
    let server = user_server(|_| None);
    let f = fixture(&server.url, &server.url);
    assert_eq!(
        f.auth.login_with_token("bad").unwrap_err().code(),
        ErrorCode::GitHubTokenInvalid
    );
    assert_eq!(
        f.auth.login_with_token("a b").unwrap_err().code(),
        ErrorCode::GitHubTokenInvalid
    );
    let acc = f.auth.login_with_token(" good ").unwrap();
    assert_eq!(acc.id, "42");
    assert_eq!(acc.login, "octo");
    assert_eq!(acc.scopes, ["repo", "read:org"]);
    assert_eq!(acc.method, "pat");
    assert_eq!(f.store.get("github:42").unwrap(), Secret::new("good"));
    assert!(f.auth.connected());
    f.auth.logout().unwrap();
    assert!(f.auth.account().unwrap().is_none());
    assert_eq!(
        f.store.get("github:42").unwrap_err().code(),
        ErrorCode::SecretNotFound
    );
    assert_eq!(
        f.client.probe().unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
}

#[test]
fn reads_are_cached_with_their_etag() {
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let server = user_server(move |req| {
        (req.path == "/repos/o/r").then(|| {
            h.fetch_add(1, Ordering::SeqCst);
            if req.headers.get("if-none-match").map(String::as_str) == Some("\"v1\"") {
                Reply::json(304, "")
            } else {
                Reply::json(
                    200,
                    r#"{"id":1,"name":"r","full_name":"o/r","default_branch":"main"}"#,
                )
                .header("ETag", "\"v1\"")
                .header("X-RateLimit-Limit", "5000")
                .header("X-RateLimit-Remaining", "4999")
                .header("X-RateLimit-Reset", "1700003600")
            }
        })
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let ttl = Duration::from_secs(60);
    let (first, meta): (serde_json::Value, _) =
        f.client.get(Priority::View, "/repos/o/r", ttl, false).unwrap();
    assert_eq!(first["full_name"], "o/r");
    assert!(!meta.from_cache);
    assert_eq!(f.client.rate("42").remaining, 4999);
    // Fresh: no request.
    let (_, meta): (serde_json::Value, _) = f.client.get(Priority::View, "/repos/o/r", ttl, false).unwrap();
    assert!(meta.from_cache);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    // Expired: a conditional request answered by 304.
    f.clock.advance(Duration::from_secs(120));
    let (again, meta): (serde_json::Value, _) =
        f.client.get(Priority::View, "/repos/o/r", ttl, false).unwrap();
    assert_eq!(again, first);
    assert!(meta.from_cache);
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert_eq!(server.last().headers.get("if-none-match").unwrap(), "\"v1\"");
    assert_eq!(server.last().headers.get("authorization").unwrap(), "Bearer good");
    // The repository is recorded.
    let repo = f.client.repository(Priority::View, "o", "r", false).unwrap();
    assert_eq!(repo.default_branch.as_deref(), Some("main"));
    let row =
        f.db.read(|c| {
            nexora_db::DbResultExt::db(nexora_db::queries::github::get_github_repository(
                c,
                "github.com/o/r",
            ))
        })
        .unwrap();
    assert_eq!(row.access, "accessible");
}

#[test]
fn one_refusal_does_not_expire_the_account() {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let server = user_server(move |req| {
        (req.path == "/repos/o/r" && c.fetch_add(1, Ordering::SeqCst) == 0)
            .then(|| Reply::json(401, r#"{"message":"Bad credentials"}"#))
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let err = f.client.repository(Priority::User, "o", "r", true).unwrap_err();
    // Sent again: the answer is the one of the second try.
    assert_eq!(err.code(), ErrorCode::GitHubNotFound);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(f.auth.connected());
}

#[test]
fn a_refused_token_expires_the_account_until_it_works_again() {
    let calls = Arc::new(AtomicUsize::new(0));
    let revoked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (c, r) = (calls.clone(), revoked.clone());
    let server = user_server(move |req| {
        if req.path == "/repos/o/r" {
            c.fetch_add(1, Ordering::SeqCst);
        }
        r.load(Ordering::SeqCst)
            .then(|| Reply::json(401, r#"{"message":"Bad credentials"}"#))
    });
    let f = fixture(&server.url, &server.url);
    let events = f.bus.subscribe(Some(Box::new(|n| n == ACCOUNT_CHANGED)), 0);
    f.auth.login_with_token("good").unwrap();
    revoked.store(true, Ordering::SeqCst);
    let err = f.client.repository(Priority::User, "o", "r", true).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubAuthExpired);
    assert_eq!(f.auth.account().unwrap().unwrap().status, "expired");
    assert!(!f.auth.connected());
    let mut statuses = Vec::new();
    while let Ok(e) = events.recv_timeout(Duration::from_millis(50)) {
        if let Some(p) = e.payload::<AccountChanged>() {
            statuses.push(p.status.clone());
        }
    }
    assert_eq!(statuses, ["connected", "expired"]);
    // Not retried: the token is dead.
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    f.auth.refresh_accounts().unwrap();
    assert!(!f.auth.connected());
    revoked.store(false, Ordering::SeqCst);
    f.auth.refresh_accounts().unwrap();
    assert!(f.auth.connected());
}

#[test]
fn errors_become_codes_and_access_states() {
    let server = user_server(|req| match req.path.as_str() {
        "/repos/o/gone" => Some(Reply::json(404, r#"{"message":"Not Found"}"#)),
        "/repos/o/org" => Some(Reply::json(
            403,
            r#"{"message":"Although you appear to have the correct authorization credentials, the `acme` organization has enabled OAuth App access restrictions"}"#,
        )),
        "/repos/o/bad" => Some(Reply::json(
            422,
            r#"{"message":"Validation Failed","errors":[{"message":"name already exists"}]}"#,
        )),
        "/repos/o/limited" => Some(
            Reply::json(403, r#"{"message":"API rate limit exceeded"}"#)
                .header("X-RateLimit-Remaining", "0")
                .header("Retry-After", "30"),
        ),
        _ => None,
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let get = |path: &str| {
        f.client
            .get::<serde_json::Value>(Priority::User, path, Duration::ZERO, true)
            .unwrap_err()
    };
    assert_eq!(get("/repos/o/gone").code(), ErrorCode::GitHubNotFound);
    let org = get("/repos/o/org");
    assert_eq!(org.code(), ErrorCode::GitHubOrgRestricted);
    assert_eq!(org.params()["org"], "acme");
    let bad = get("/repos/o/bad");
    assert_eq!(bad.code(), ErrorCode::GitHubValidation);
    assert_eq!(bad.params()["message"], "Validation Failed — name already exists");
    let limited = get("/repos/o/limited");
    assert_eq!(limited.code(), ErrorCode::GitHubRateLimited);
    // Paused: nothing is sent until the end of the pause.
    let before = server.paths().len();
    assert_eq!(get("/repos/o/gone").code(), ErrorCode::GitHubRateLimited);
    assert_eq!(server.paths().len(), before);
    f.clock.advance(Duration::from_secs(31));
    assert_eq!(
        f.client
            .repository(Priority::User, "o", "gone", true)
            .unwrap_err()
            .code(),
        ErrorCode::GitHubNotFound
    );
    let row =
        f.db.read(|c| {
            nexora_db::DbResultExt::db(nexora_db::queries::github::get_github_repository(
                c,
                "github.com/o/gone",
            ))
        })
        .unwrap();
    assert_eq!(row.access, "not_found");
    assert_eq!(
        f.client
            .repository(Priority::User, "../x", "r", true)
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );
}

#[test]
fn offline_reads_serve_the_cached_copy() {
    let up = Arc::new(Mutex::new(true));
    let alive = up.clone();
    let server = user_server(move |req| {
        (req.path == "/repos/o/r").then(|| {
            if *alive.lock().unwrap() {
                Reply::json(200, r#"{"full_name":"o/r"}"#).header("ETag", "\"x\"")
            } else {
                Reply::json(503, "")
            }
        })
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let ttl = Duration::from_secs(1);
    f.client
        .get::<serde_json::Value>(Priority::View, "/repos/o/r", ttl, false)
        .unwrap();
    // A server error is not a network error: no stale copy.
    *up.lock().unwrap() = false;
    f.clock.advance(Duration::from_secs(5));
    assert_eq!(
        f.client
            .get::<serde_json::Value>(Priority::View, "/repos/o/r", ttl, false)
            .unwrap_err()
            .code(),
        ErrorCode::GitHubUnavailable
    );
    // Unreachable: the copy is served as stale, and the client goes offline.
    let events = f.bus.subscribe(Some(Box::new(|n| n == CONNECTION_CHANGED)), 0);
    let mut cfg = Config::new(f.db.clone(), f.bus.clone(), f.clock.clone());
    // Accepts, then closes at once: a network error without the delay of a
    // refused connection on Windows.
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    cfg.base_url = format!("http://{}", dead.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in dead.incoming() {
            drop(stream);
        }
    });
    cfg.retry_delay = Duration::from_millis(1);
    let offline = Client::new(cfg);
    let weak: std::sync::Weak<dyn Tokens> = Arc::downgrade(&f.auth) as std::sync::Weak<dyn Tokens>;
    offline.set_tokens(weak);
    let (value, meta): (serde_json::Value, _) =
        offline.get(Priority::View, "/repos/o/r", ttl, false).unwrap();
    assert_eq!(value["full_name"], "o/r");
    assert!(meta.stale);
    assert!(!offline.online());
    let e = events.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(!e.payload::<ConnectionChanged>().unwrap().online);
    // Background work is not even tried while offline.
    assert_eq!(
        offline
            .get::<serde_json::Value>(Priority::Background, "/repos/o/other", ttl, false)
            .unwrap_err()
            .code(),
        ErrorCode::GitHubOffline
    );
}

#[test]
fn lists_follow_the_next_links() {
    let server = Server::start(|req| {
        let host = req.headers.get("host").cloned().unwrap_or_default();
        match req.path.as_str() {
            "/user" => Reply::json(200, USER),
            "/user/orgs?per_page=100" => Reply::json(200, r#"[{"login":"a"}]"#).header(
                "Link",
                &format!("<http://{host}/user/orgs?per_page=100&page=2>; rel=\"next\", <x>; rel=\"last\""),
            ),
            "/user/orgs?per_page=100&page=2" => Reply::json(200, r#"[{"login":"b"}]"#)
                // Another host: never followed, the token would leave.
                .header("Link", "<https://elsewhere.test/user/orgs?page=3>; rel=\"next\""),
            _ => Reply::json(404, "{}"),
        }
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let (orgs, _): (Vec<Organization>, _) = f
        .client
        .get_pages(Priority::View, "/user/orgs", TTL_LIST, false, 5)
        .unwrap();
    let logins: Vec<&str> = orgs.iter().map(|o| o.login.as_str()).collect();
    assert_eq!(logins, ["a", "b"]);
    assert!(!server.paths().iter().any(|p| p.contains("page=3")));
}

#[test]
fn the_device_flow_waits_for_the_approval() {
    let polls = Arc::new(AtomicUsize::new(0));
    let p = polls.clone();
    let server = user_server(move |req| match req.path.as_str() {
        "/login/device/code" => {
            assert!(req.body.contains("client_id=client-id"));
            assert!(req.body.contains("scope=repo+read%3Aorg+user%3Aemail"), "{req:?}");
            Some(Reply::json(
                200,
                r#"{"device_code":"dc","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":900,"interval":0}"#,
            ))
        }
        "/login/oauth/access_token" => {
            assert!(req.body.contains("device_code=dc"));
            Some(if p.fetch_add(1, Ordering::SeqCst) < 2 {
                Reply::json(200, r#"{"error":"authorization_pending"}"#)
            } else {
                Reply::json(200, r#"{"access_token":"good"}"#)
            })
        }
        _ => None,
    });
    let f = fixture(&server.url, &server.url);
    assert!(f.auth.device_flow_available());
    assert_eq!(
        f.auth.device_start(&["nope".into()]).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let device = f.auth.device_start(&["workflow".into()]).unwrap();
    assert!(
        server
            .last()
            .body
            .ends_with("scope=repo+read%3Aorg+user%3Aemail+workflow")
    );
    assert_eq!(device.user_code, "ABCD-1234");
    let acc = f.auth.device_wait(&device.id).unwrap();
    assert_eq!(acc.method, "device");
    assert_eq!(polls.load(Ordering::SeqCst), 3);
    assert_eq!(
        f.auth.device_wait(&device.id).unwrap_err().code(),
        ErrorCode::NotFound
    );
    // Cancelled.
    let device = f.auth.device_start(&[]).unwrap();
    f.auth.device_cancel(&device.id);
    assert_eq!(
        f.auth.device_wait(&device.id).unwrap_err().code(),
        ErrorCode::Cancelled
    );
}

#[test]
fn writes_send_json_once() {
    let server = user_server(|req| {
        (req.path == "/user/repos").then(|| {
            assert_eq!(req.method, "POST");
            assert_eq!(req.headers.get("content-type").unwrap(), "application/json");
            let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
            assert_eq!(body["name"], "new");
            assert_eq!(body["private"], true);
            Reply::json(
                201,
                r#"{"id":7,"name":"new","full_name":"octo/new","private":true}"#,
            )
        })
    });
    let f = fixture(&server.url, &server.url);
    f.auth.login_with_token("good").unwrap();
    let repo = f
        .client
        .create_repository(&NewRepository {
            name: "new".into(),
            private: true,
            ..NewRepository::default()
        })
        .unwrap();
    assert_eq!(repo.full_name, "octo/new");
    assert_eq!(repo.visibility(), "private");
    assert_eq!(
        f.client
            .create_repository(&NewRepository {
                name: "a/b".into(),
                ..NewRepository::default()
            })
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );
}

#[test]
fn ssh_aliases_and_scopes() {
    assert!(valid_alias("github-work"));
    assert!(!valid_alias("-oProxyCommand=x"));
    assert!(!valid_alias("Host"));
    assert_eq!(
        parse_hostname("user git\nhostname GitHub.com\nport 22\n"),
        "github.com"
    );
    assert_eq!(parse_hostname("port 22"), "");
    assert_eq!(valid_scopes(&[]).unwrap(), BASE_SCOPES);
    assert_eq!(wire::form_value("a b:c/é"), "a+b%3Ac%2F%C3%A9");
    assert_eq!(wire::path_segment("feat/x y"), "feat%2Fx%20y");
}

#[test]
fn slots_go_to_the_most_urgent_request() {
    let pool = Arc::new(slots::Slots::new(1));
    let held = pool.acquire(Priority::User);
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut threads = Vec::new();
    for p in [Priority::Background, Priority::View, Priority::User] {
        let mine = pool.clone();
        let order = order.clone();
        threads.push(std::thread::spawn(move || {
            let _slot = mine.acquire(p);
            order.lock().unwrap().push(p);
        }));
        while pool.waiting() < threads.len() {
            std::thread::yield_now();
        }
    }
    drop(held);
    for t in threads {
        t.join().unwrap();
    }
    assert_eq!(
        *order.lock().unwrap(),
        [Priority::User, Priority::View, Priority::Background]
    );
}
