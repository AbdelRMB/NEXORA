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
    assert_eq!(
        gh.login_with_token("with space").unwrap_err().code(),
        ErrorCode::GitHubTokenInvalid
    );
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
