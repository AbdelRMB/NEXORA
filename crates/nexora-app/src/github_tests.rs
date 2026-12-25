//! Tests of the GitHub service: classification and sync state, then the
//! service on a fresh database (no account, no network).

use nexora_platform::paths::AppPaths;
use nexora_process::{Cmd, Runner};

use super::*;

fn row(project: &str, remote: &str, provider: &str, owner: &str) -> ListGitHubRemotesRow {
    ListGitHubRemotesRow {
        project_id: project.into(),
        name: project.into(),
        remote_name: remote.into(),
        provider: provider.into(),
        owner: owner.into(),
        repo_name: "repo".into(),
        host: format!("{provider}.com"),
        ..ListGitHubRemotesRow::default()
    }
}

#[test]
fn github_remotes_are_recognised_and_origin_comes_first() {
    let gh = row("p", "upstream", "github", "a");
    assert_eq!(github_remote(&gh), Some(("a", "repo")));
    assert_eq!(github_remote(&row("p", "x", "gitlab", "a")), None);
    assert_eq!(github_remote(&row("p", "x", "github", "a/b")), None);
    let mut alias = row("p", "work", "other", "a");
    alias.alias_hostname = "ssh.github.com".into();
    assert_eq!(github_remote(&alias), Some(("a", "repo")));

    let origin = row("p", "origin", "github", "o");
    let other = row("p", "fork", "github", "f");
    assert_eq!(primary_remote(&[&other, &origin]), Some(1));
    let mut tracked = row("p", "fork", "github", "f");
    tracked.upstream = "mine/main".into();
    let mine = row("p", "mine", "github", "m");
    assert_eq!(primary_remote(&[&tracked, &mine]), Some(1));
    assert_eq!(primary_remote(&[&row("p", "x", "gitlab", "a")]), None);
}

#[test]
fn a_repository_is_synced_only_when_verified_on_github() {
    let now = 10_000_000;
    let mut r = row("p", "origin", "github", "o");
    r.upstream = "origin/main".into();
    r.ahead = Some(0);
    r.behind = Some(0);
    let item = repo_item(&r, "o", "repo", None, now);
    assert_eq!(
        (item.sync, item.sync_source),
        (SyncState::Unknown, SyncSource::Fetch)
    );
    assert_eq!(item.level, Level::Remote);

    let mut cache = GithubRepository {
        repo_key: "github.com/o/repo".into(),
        access: "accessible".into(),
        remote_branch: "main".into(),
        remote_sha: "a".repeat(40),
        tracking_sha: "a".repeat(40),
        verified_at: now - 1000,
        ..GithubRepository::default()
    };
    let item = repo_item(&r, "o", "repo", Some(&cache), now);
    assert_eq!(
        (item.sync, item.sync_source),
        (SyncState::Synced, SyncSource::GitHub)
    );
    assert_eq!(item.level, Level::Accessible);

    // GitHub moved since the last fetch.
    cache.remote_sha = "b".repeat(40);
    cache.compare_behind = Some(3);
    let item = repo_item(&r, "o", "repo", Some(&cache), now);
    assert_eq!(item.sync, SyncState::RemoteChangedSinceFetch);
    assert_eq!(item.remote_behind, 3);

    // Too old: back to the local refs.
    cache.verified_at = now - VERIFIED_FOR - 1;
    r.ahead = Some(2);
    let item = repo_item(&r, "o", "repo", Some(&cache), now);
    assert_eq!(
        (item.sync, item.sync_source),
        (SyncState::Ahead, SyncSource::Fetch)
    );

    r.behind = Some(1);
    assert_eq!(
        repo_item(&r, "o", "repo", Some(&cache), now).sync,
        SyncState::Diverged
    );
    r.upstream.clear();
    assert_eq!(
        repo_item(&r, "o", "repo", Some(&cache), now).sync,
        SyncState::NoUpstream
    );
    r.is_detached = 1;
    assert_eq!(
        repo_item(&r, "o", "repo", Some(&cache), now).sync,
        SyncState::Detached
    );

    cache.is_archived = 1;
    let item = repo_item(&r, "o", "repo", Some(&cache), now);
    assert_eq!(
        (item.level, item.access.as_str()),
        (Level::Unavailable, "archived")
    );
    cache.access = "not_found".into();
    assert_eq!(
        repo_item(&r, "o", "repo", Some(&cache), now).level,
        Level::Unavailable
    );
}

fn git(dir: &Path, args: &[&str]) {
    let cmd = Cmd::new("git")
        .args(args.iter().copied())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .dir(dir.display().to_string());
    Runner::new().run(cmd).unwrap();
}

#[test]
fn the_repositories_linked_to_github_are_listed_without_an_account() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.email", "dev@example.com"]);
    git(
        repo.path(),
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    let id = services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();
    let gh = &services.github;
    let status = gh.status().unwrap();
    assert!(status.account.is_none());
    assert!(status.online);
    let list = gh.repositories().unwrap();
    assert!(!list.connected);
    assert_eq!(list.items.len(), 1);
    let item = &list.items[0];
    assert_eq!(item.project_id, id);
    assert_eq!(item.full_name, "octo/demo");
    assert_eq!((item.level, item.sync), (Level::Remote, SyncState::NoUpstream));
    assert_eq!(gh.project(&id).unwrap(), *item);
    assert_eq!(gh.project("nope").unwrap_err().code(), ErrorCode::InvalidArgument);
    assert_eq!(
        gh.refresh_all().unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
    assert_eq!(gh.refresh(&id).unwrap_err().code(), ErrorCode::GitHubNotConnected);
    assert_eq!(
        gh.co_authors(&id).unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
    let attribution = gh.attribution(&id).unwrap();
    assert_eq!(attribution.identity_email, "dev@example.com");
    assert!(!attribution.connected && !attribution.matches);
    assert!(!attribution.warns());
    // Connected, but the addresses of the account could not be read: no
    // warning on a guess.
    let mut a = attribution.clone();
    a.connected = true;
    assert!(!a.warns());
    a.emails_read = true;
    assert!(a.warns());
    a.matches = true;
    assert!(!a.warns());
    gh.logout().unwrap();
}

#[test]
fn urls_licences_and_readmes_of_new_repositories() {
    use super::desktop::{fill_license, readme, same_form};
    assert_eq!(
        same_form("git@github.com:a/b.git", "me/b"),
        "git@github.com:me/b.git"
    );
    assert_eq!(
        same_form("SSH://git@github.com/a/b", "me/b"),
        "git@github.com:me/b.git"
    );
    assert_eq!(
        same_form("https://github.com/a/b.git", "me/b"),
        "https://github.com/me/b.git"
    );
    assert_eq!(
        fill_license("Copyright (c) [year] [fullname]", 2026, "Ada"),
        "Copyright (c) 2026 Ada"
    );
    assert_eq!(readme("demo", ""), "# demo\n");
    assert_eq!(readme("demo", "A tool"), "# demo\n\nA tool\n");
}

#[test]
fn repositories_are_created_and_checked_before_github_is_called() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let gh = &services.github;
    let parent = tempfile::tempdir().unwrap();
    let parent_dir = parent.path().display().to_string();
    let request = |name: &str| CreateRequest {
        parent: parent_dir.clone(),
        name: name.into(),
        ..CreateRequest::default()
    };
    assert_eq!(
        gh.create_repository(&request("bad name")).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    let templated = CreateRequest {
        gitignore: "Rust".into(),
        ..request("templated")
    };
    assert_eq!(
        gh.create_repository(&templated).unwrap_err().code(),
        ErrorCode::GitHubNotConnected,
        "templates come from GitHub"
    );
    assert!(!parent.path().join("templated").exists(), "nothing created");
    let remote = |name: &str| RemoteRequest {
        new: nexora_github::NewRepository {
            name: name.into(),
            ..nexora_github::NewRepository::default()
        },
        ..RemoteRequest::default()
    };
    assert_eq!(
        gh.create_remote(&remote("bad name")).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        gh.create_remote(&remote("demo")).unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
    let id = gh.create_repository(&request("demo")).unwrap();
    assert!(parent.path().join("demo").join(".git").exists());
    assert!(services.git.status(&id).unwrap().head.unborn);
    assert_eq!(
        gh.create_repository(&request("demo")).unwrap_err().code(),
        ErrorCode::Conflict
    );
    let publish = PublishRequest {
        name: "demo".into(),
        ..PublishRequest::default()
    };
    assert_eq!(
        gh.publish(&id, &publish).unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
    assert_eq!(
        gh.clone_repository(&parent_dir, &parent_dir, "copy")
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument,
        "local paths are never cloned"
    );
    assert_eq!(
        gh.fork(&id, "").unwrap_err().code(),
        ErrorCode::GitHubNotConnected
    );
    assert_eq!(
        gh.update_remote_url(&id).unwrap_err().code(),
        ErrorCode::NotFound,
        "not on GitHub"
    );
}

/// The requests received: `METHOD path`, body.
type Requests = Arc<Mutex<Vec<(String, String)>>>;

/// Answers the few requests a new pull request needs, and records them
/// (`METHOD path`, body).
fn pull_api() -> (String, Requests) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let request = first.rsplit_once(' ').map_or("", |(r, _)| r).to_string();
            let (status, answer) = match request.as_str() {
                "GET /user" => ("200 OK", r#"{"id": 1, "login": "octo"}"#),
                "GET /repos/octo/demo" => (
                    "200 OK",
                    r#"{"id": 2, "name": "demo", "full_name": "octo/demo", "default_branch": "main", "owner": {"login": "octo"}}"#,
                ),
                "POST /repos/octo/demo/pulls" => ("201 Created", r#"{"number": 7, "state": "open"}"#),
                _ => ("404 Not Found", r#"{"message": "Not Found"}"#),
            };
            log.lock()
                .unwrap()
                .push((request, String::from_utf8_lossy(&body).into_owned()));
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (url, seen)
}

#[test]
fn a_pull_request_is_opened_after_the_push_of_its_branch() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let (url, seen) = pull_api();
    let gh = GitHubService::new(Deps {
        db: services.db.clone(),
        bus: services.bus.clone(),
        settings: services.settings.clone(),
        jobs: services.jobs.clone(),
        store: Arc::new(Store::memory()),
        git: services.git.clone(),
        discovery: services.discovery.service().clone(),
        api_url: Some(url),
        extensions: services.extensions.clone(),
        wikis: std::env::temp_dir().join("nexora-no-wiki"),
    });
    gh.inner.auth.login_with_token("test-token").unwrap();

    // `origin` is on GitHub; the pushes go to a local bare repository.
    let (repo, bare) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (dir, target) = (repo.path(), bare.path().display().to_string());
    git(bare.path(), &["init", "-q", "--bare", "-b", "main"]);
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Test"]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(
        dir,
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    git(dir, &["config", "remote.origin.pushurl", &target]);
    git(dir, &["push", "-q", "origin", "main"]);
    git(dir, &["switch", "-q", "-c", "feat/zoom"]);
    std::fs::write(dir.join("pull_request_template.md"), "## Why\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "feat: zoom"]);
    let id = services
        .discovery
        .service()
        .add_project(&dir.display().to_string())
        .unwrap();

    let draft = gh.pull_draft(&id).unwrap();
    assert_eq!(draft.repository, "octo/demo");
    assert_eq!((draft.head.as_str(), draft.base.as_str()), ("feat/zoom", "main"));
    assert_eq!(draft.bases, ["main"]);
    assert_eq!(
        (draft.title.as_str(), draft.body.as_str()),
        ("feat: zoom", "## Why\n")
    );
    assert_eq!(draft.push, PushFirst::Publish);
    let posts = || {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r.starts_with("POST"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(posts().is_empty(), "the draft sends nothing");

    let new = nexora_github::NewPull {
        base: draft.base.clone(),
        head: draft.head.clone(),
        title: draft.title.clone(),
        body: draft.body.clone(),
        draft: false,
    };
    // Another branch was checked out since the form was opened.
    git(dir, &["switch", "-q", "main"]);
    assert_eq!(
        gh.create_pull_request(&id, &draft, &new).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    git(dir, &["switch", "-q", "feat/zoom"]);
    // A push that fails opens nothing.
    git(
        dir,
        &["config", "remote.origin.pushurl", &format!("{target}-missing")],
    );
    assert!(gh.create_pull_request(&id, &draft, &new).is_err());
    assert_eq!(posts().len(), 0, "nothing is opened");

    git(dir, &["config", "remote.origin.pushurl", &target]);
    let pull = gh.create_pull_request(&id, &draft, &new).unwrap();
    assert_eq!(pull.number, 7);
    git(bare.path(), &["rev-parse", "--verify", "refs/heads/feat/zoom"]);
    let sent = posts();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].1.contains(r#""head":"feat/zoom""#), "{}", sent[0].1);
}

/// A GitHub that takes its time over the pull request 7 of `octo/demo`;
/// gives the most requests it had at once.
fn slow_pull_api() -> (String, Arc<Mutex<(usize, usize)>>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let load = Arc::new(Mutex::new((0, 0)));
    let shared = load.clone();
    let sha = "a".repeat(40);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (load, sha) = (shared.clone(), sha.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    line.clear();
                }
                {
                    let mut l = load.lock().unwrap();
                    l.0 += 1;
                    l.1 = l.1.max(l.0);
                }
                std::thread::sleep(Duration::from_millis(200));
                load.lock().unwrap().0 -= 1;
                let path = first.split(' ').nth(1).unwrap_or_default();
                let path = path.split('?').next().unwrap_or_default();
                let answer = match path.strip_prefix("/repos/octo/demo").unwrap_or(path) {
                    "/user" => r#"{"id": 1, "login": "octo"}"#.to_string(),
                    "/pulls/7" => format!(r#"{{"number": 7, "state": "open", "head": {{"sha": "{sha}"}}}}"#),
                    p if p == format!("/commits/{sha}/check-runs") => {
                        r#"{"check_runs": [{"name": "build", "status": "completed", "conclusion": "success"}]}"#
                            .to_string()
                    }
                    p if p.ends_with("/check-runs") => r#"{"check_runs": []}"#.to_string(),
                    p if p.ends_with("/status") => r#"{"statuses": []}"#.to_string(),
                    _ => "[]".to_string(),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            });
        }
    });
    (url, load)
}

#[test]
fn a_pull_request_is_read_side_by_side() {
    if Runner::new().look_path("git").is_err() {
        return;
    }
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let (url, load) = slow_pull_api();
    let gh = GitHubService::new(Deps {
        db: services.db.clone(),
        bus: services.bus.clone(),
        settings: services.settings.clone(),
        jobs: services.jobs.clone(),
        store: Arc::new(Store::memory()),
        git: services.git.clone(),
        discovery: services.discovery.service().clone(),
        api_url: Some(url),
        extensions: services.extensions.clone(),
        wikis: std::env::temp_dir().join("nexora-no-wiki"),
    });
    gh.inner.auth.login_with_token("test-token").unwrap();
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(
        repo.path(),
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    let id = services
        .discovery
        .service()
        .add_project(&repo.path().display().to_string())
        .unwrap();

    // The commit known by the list may be an old one: its checks are not shown.
    for head in [None, Some("b".repeat(40)), Some("a".repeat(40))] {
        let detail = gh.pull_request(&id, 7, head.as_deref(), true).unwrap();
        assert_eq!(detail.pull.number, 7);
        assert_eq!(
            detail.checks.items.len(),
            1,
            "checks of the last commit ({head:?})"
        );
    }
    assert!(
        load.lock().unwrap().1 >= 4,
        "the requests do not wait for each other"
    );
}

/// Answers GET requests from `routes` (path without query), 404 otherwise.
fn fixed_api(routes: Vec<(String, serde_json::Value)>) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let asked = first.split_whitespace().nth(1).unwrap_or_default();
            let path = asked.split('?').next().unwrap_or_default();
            let (status, answer) = routes.iter().find(|(p, _)| p == path).map_or_else(
                || ("404 Not Found", "{}".to_string()),
                |(_, v)| {
                    // A text is the content of a file, sent as it is.
                    let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
                    ("200 OK", text)
                },
            );
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nX-OAuth-Scopes: repo, notifications\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    url
}

/// A service connected to `url`, and the project of `octo/demo`.
fn connected_to(url: String, data: &Path, repo: &Path) -> (GitHubService, String) {
    let root = data.to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let gh = GitHubService::new(Deps {
        db: services.db.clone(),
        bus: services.bus.clone(),
        settings: services.settings.clone(),
        jobs: services.jobs.clone(),
        store: Arc::new(Store::memory()),
        git: services.git.clone(),
        discovery: services.discovery.service().clone(),
        api_url: Some(url),
        extensions: services.extensions.clone(),
        wikis: std::env::temp_dir().join("nexora-no-wiki"),
    });
    gh.inner.auth.login_with_token("test-token").unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(
        repo,
        &["remote", "add", "origin", "https://github.com/octo/demo.git"],
    );
    let id = services
        .discovery
        .service()
        .add_project(&repo.display().to_string())
        .unwrap();
    (gh, id)
}

#[gpui::test]
#[allow(clippy::too_many_lines, reason = "one repository, seen from each page")]
fn the_code_and_the_inbox_of_github_are_shown(cx: &mut gpui::TestAppContext) {
    use crate::views::github::code::page::CodePage;
    use crate::views::github::code::{CodeOpened, CodeTree};
    use crate::views::github::notifications::Inbox;
    use nexora_ui::testing::{self, Tree};
    use serde_json::json;

    if Runner::new().look_path("git").is_err() {
        return;
    }
    let (commit, blob) = ("a".repeat(40), "b".repeat(40));
    let r = |path: &str, v| (format!("/repos/octo/demo{path}"), v);
    let url = fixed_api(vec![
        ("/user".into(), json!({"id": 1, "login": "octo"})),
        r(
            "",
            json!({
                "id": 1, "name": "demo", "full_name": "octo/demo", "owner": {"login": "octo"},
                "html_url": "https://github.com/octo/demo", "default_branch": "main",
                "description": "A demo", "visibility": "public", "stargazers_count": 3,
                "license": {"name": "MIT License", "spdx_id": "MIT"}, "topics": ["rust"],
                "permissions": {"push": true},
            }),
        ),
        r("/branches", json!([{"name": "main", "commit": {"sha": commit}}])),
        r("/tags", json!([])),
        r(
            &format!("/git/trees/{commit}"),
            json!({"tree": [{"path": "src/main.rs", "mode": "100644", "type": "blob", "sha": blob, "size": 12}]}),
        ),
        r(&format!("/git/blobs/{blob}"), json!("fn main() {}\n")),
        r("/languages", json!({"Rust": 10})),
        r("/contributors", json!([{"login": "octo", "contributions": 4}])),
        r("/releases", json!([])),
        (
            "/notifications".into(),
            json!([{
                "id": "1", "unread": true, "reason": "mention", "updated_at": "2026-12-01T10:00:00Z",
                "subject": {"title": "Zoom is broken", "type": "Issue",
                    "url": "https://api.github.com/repos/octo/demo/issues/7"},
                "repository": {"full_name": "octo/demo"},
            }]),
        ),
    ]);
    let (data, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (gh, id) = connected_to(url, data.path(), repo.path());
    cx.update(|cx| {
        cx.set_global(nexora_ui::theme::Theme::default());
        nexora_ui::i18n::set_language(nexora_i18n::Lang::En, cx);
    });

    let opened = Arc::new(Mutex::new(Vec::<CodeOpened>::new()));
    let (tree, cx) = cx.add_window_view({
        let (gh, id) = (gh.clone(), id.clone());
        move |window, cx| CodeTree::new(gh, id, window, cx)
    });
    cx.update(|_, cx| {
        let seen = opened.clone();
        cx.subscribe(&tree, move |_, e: &CodeOpened, _| {
            seen.lock().unwrap().push(e.clone());
        })
        .detach();
    });
    cx.run_until_parked();
    assert!(testing::click(cx, gpui::Role::TreeItem, "src"));
    // The first page was asked for before anyone listened.
    assert!(testing::click(cx, gpui::Role::Button, "Home"));
    let home = opened.lock().unwrap()[0].clone();
    assert_eq!((home.at.label.as_str(), home.file.as_ref()), ("main", None));
    cx.update(|window, cx| {
        let first = tree.read(cx).search_focus(cx);
        window.focus(&first, cx);
    });
    cx.simulate_input("main.rs");
    cx.run_until_parked();
    assert!(testing::click(cx, gpui::Role::TreeItem, "main.rs"));
    let file = opened.lock().unwrap().last().unwrap().clone();
    assert_eq!(file.file.as_ref().unwrap().path, "src/main.rs");

    let (page, cx) = cx.cx.add_window_view({
        let (gh, id) = (gh.clone(), id.clone());
        move |_, cx| CodePage::new(gh, id, cx)
    });
    page.update(cx, |p, cx| p.show(home.clone(), cx));
    cx.run_until_parked();
    let shown = Tree::capture(cx);
    assert!(shown.find(gpui::Role::Tab, "Home").is_some());
    assert!(shown.find(gpui::Role::Tab, "Blame").is_none(), "of a file only");
    page.update(cx, |p, cx| p.show(file, cx));
    cx.run_until_parked();
    assert!(testing::click(cx, gpui::Role::Tab, "Blame"));
    assert!(testing::click(cx, gpui::Role::Tab, "History"));
    cx.run_until_parked();
    // Edited there: what was typed is not lost by a click elsewhere.
    assert!(testing::click(cx, gpui::Role::Button, "Edit or rename"));
    page.update(cx, |p, cx| assert!(!p.is_changed(cx)));
    cx.simulate_input("// hi ");
    page.update(cx, |p, cx| p.show(home.clone(), cx));
    cx.run_until_parked();
    assert!(testing::click(cx, gpui::Role::Button, "Keep editing"));
    page.update(cx, |p, cx| assert!(p.is_changed(cx)));
    assert!(testing::click(cx, gpui::Role::Button, "Commit changes…"));
    let shown = Tree::capture(cx);
    assert!(shown.find(gpui::Role::Dialog, "Commit on GitHub").is_some());
    assert!(shown.find(gpui::Role::Button, "Commit to main").is_some());
    assert!(testing::click(cx, gpui::Role::CheckBox, "Commit to a new branch"));
    assert!(
        Tree::capture(cx)
            .find(gpui::Role::Button, "Commit to edit-main-rs")
            .is_some()
    );
    let cancel = Tree::capture(cx).names(gpui::Role::Button);
    assert!(cancel.iter().any(|n| n == "Cancel"));
    testing::keys(cx, "escape");
    page.update(cx, |p, cx| p.show(home.clone(), cx));
    cx.run_until_parked();
    assert!(testing::click(cx, gpui::Role::Button, "Discard changes"));
    assert!(Tree::capture(cx).find(gpui::Role::Tab, "Home").is_some());

    let (_, cx) = cx.cx.add_window_view(move |_, cx| Inbox::new(gh, cx));
    cx.run_until_parked();
    let names = Tree::capture(cx).names(gpui::Role::Button);
    assert!(names.iter().any(|n| n.contains("Zoom is broken")), "{names:?}");
}

#[gpui::test]
#[allow(
    clippy::too_many_lines,
    reason = "one repository, from the list to the comparison"
)]
fn the_commits_of_this_computer_and_of_github_are_one_history(cx: &mut gpui::TestAppContext) {
    use crate::views::github::commits::{CommitChosen, CommitList, CommitView, CompareAsked};
    use gpui::Role;
    use nexora_ui::testing::{self, Tree};
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;

    if Runner::new().look_path("git").is_err() {
        return;
    }
    let (data, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "Ada"]);
    git(repo.path(), &["config", "user.email", "ada@example.com"]);
    for (name, title) in [("a.txt", "Shared"), ("b.txt", "Mine only")] {
        std::fs::write(repo.path().join(name), "one\n").unwrap();
        git(repo.path(), &["add", "."]);
        git(repo.path(), &["commit", "-q", "-m", title]);
    }
    // What the branch was before the last commit.
    git(repo.path(), &["branch", "before", "HEAD~1"]);
    let shared = std::fs::read_to_string(repo.path().join(".git/refs/heads/before")).unwrap();
    let shared = shared.trim().to_string();
    let theirs = "c".repeat(40);
    let commit = |sha: &str, title: &str, date: &str| {
        json!({"sha": sha, "author": {"login": "zoe"}, "commit": {"message": title,
            "verification": {"verified": true}, "author": {"name": "Zoe", "date": date}}})
    };
    let file = json!({"filename": "z.txt", "status": "added", "additions": 1, "deletions": 0, "patch": "@@ -0,0 +1 @@\n+z"});
    let mut detail = commit(&theirs, "Theirs only\n\nThe reason.", "2026-12-01T10:00:00Z");
    detail["files"] = json!([file]);
    let r = |path: &str, v| (format!("/repos/octo/demo{path}"), v);
    let url = fixed_api(vec![
        ("/user".into(), json!({"id": 1, "login": "octo"})),
        r(
            "",
            json!({"id": 1, "name": "demo", "full_name": "octo/demo", "owner": {"login": "octo"},
                "default_branch": "main", "visibility": "public"}),
        ),
        r(
            "/branches",
            json!([{"name": "main", "commit": {"sha": theirs}}, {"name": "next", "commit": {"sha": theirs}}]),
        ),
        r("/tags", json!([])),
        r(
            "/commits",
            json!([
                commit(&theirs, "Theirs only", "2026-12-01T10:00:00Z"),
                commit(&shared, "Shared", "2026-11-01T10:00:00Z"),
            ]),
        ),
        r(&format!("/commits/{theirs}"), detail),
        r(
            "/compare/main...next",
            json!({"ahead_by": 1, "behind_by": 0, "files": [file],
                "commits": [commit(&theirs, "Theirs only", "2026-12-01T10:00:00Z")]}),
        ),
    ]);
    let (gh, id) = connected_to(url, data.path(), repo.path());
    let timeline = gh.timeline(&id, "main", 1, false).unwrap();
    assert_eq!(timeline.fork.as_deref(), Some(shared.as_str()));
    assert_eq!(timeline.commits.len(), 3);

    cx.update(|cx| {
        cx.set_global(nexora_ui::theme::Theme::default());
        nexora_ui::i18n::set_language(nexora_i18n::Lang::En, cx);
    });
    let chosen = Rc::new(RefCell::new(Vec::new()));
    let asked = Rc::new(RefCell::new(Vec::new()));
    let (list, cx) = cx.add_window_view({
        let (gh, id) = (gh.clone(), id.clone());
        move |_, cx| CommitList::new(gh, id, cx)
    });
    cx.update(|_, cx| {
        let (chosen, asked) = (chosen.clone(), asked.clone());
        cx.subscribe(&list, move |_, e: &CommitChosen, _| {
            chosen.borrow_mut().push(e.clone());
        })
        .detach();
        cx.subscribe(&list, move |_, e: &CompareAsked, _| {
            asked.borrow_mut().push(e.clone());
        })
        .detach();
    });
    cx.run_until_parked();
    for title in ["Mine only", "Theirs only"] {
        assert!(testing::click(cx, Role::ListItem, title), "{title}");
    }
    assert!(testing::click(cx, Role::Button, "Compare…"));

    let (view, cx) = cx
        .cx
        .add_window_view(move |_, cx| CommitView::new(gh, id, None, cx));
    let list = std::mem::take(&mut *chosen.borrow_mut());
    for commit in list {
        view.update(cx, |v, cx| v.show(commit.0, cx));
        cx.run_until_parked();
        let names = Tree::capture(cx).names(Role::Button);
        assert!(names.iter().any(|n| n == "Copy the full hash"), "{names:?}");
        view.update(cx, |v, _| assert!(v.is_ready()));
    }
    let asked = asked.borrow_mut().remove(0);
    view.update(cx, |v, cx| v.compare(&asked.refs, "next", cx));
    cx.run_until_parked();
    view.update(cx, |v, _| assert!(v.is_ready()));
}

#[test]
fn another_server_is_kept_and_disconnects_the_accounts() {
    let data = tempfile::tempdir().unwrap();
    let root = data.path().to_string_lossy().into_owned();
    let paths = AppPaths::resolve(|key| (key == "NEXORA_DATA_DIR").then(|| root.clone())).unwrap();
    let services = crate::startup::start(paths).unwrap();
    let github = &services.github;
    let server = GitHubHost::parse("git.example.com").unwrap();
    for wrong in ["an id", ""] {
        let e = github.change_server(&server, wrong).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument);
    }
    assert!(chosen_server(&github.inner.db).is_public());
    github.change_server(&server, "Iv1.abc").unwrap();
    assert_eq!(chosen_server(&github.inner.db), server);
    assert_eq!(github.client_id(), "Iv1.abc");
    assert!(!github.connected());
    github.change_server(&GitHubHost::default(), "").unwrap();
    assert!(chosen_server(&github.inner.db).is_public());
}
