//! The client and the account against the simulated GitHub.

use std::time::Duration;

use nexora_core::ErrorCode;
use nexora_db::DbResultExt;
use nexora_db::queries::github as q;

use crate::fake::{self, DeviceAnswer, Failure, FakeGitHub, State};
use crate::tests::fixture;
use crate::*;

fn github(repos: usize) -> FakeGitHub {
    let repos = (1..=repos)
        .map(|i| fake::repository(i64::try_from(i).unwrap(), "octo", &format!("repo-{i}")))
        .collect();
    let mut state = State::default();
    state.repos = repos;
    FakeGitHub::start(state)
}

#[test]
fn lists_are_read_page_by_page_then_revalidated_for_free() {
    let gh = github(7);
    gh.with(|s| s.max_page = 3);
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let repos = f.client.user_repositories(true).unwrap();
    assert_eq!(repos.len(), 7);
    assert_eq!(repos[6].full_name, "octo/repo-7");
    assert_eq!(gh.count("/user/repos"), 3);
    // The quota seen by the client is the server's.
    let left = gh.with(|s| s.remaining);
    assert_eq!(f.client.rate("42").remaining, i64::from(left));
    assert_eq!(f.client.rate("42").limit, 5000);
    // Read again: every page answers 304, which costs no quota.
    assert_eq!(f.client.user_repositories(true).unwrap().len(), 7);
    assert_eq!(gh.count("/user/repos"), 6);
    assert_eq!(gh.with(|s| s.remaining), left);
    // A change gives a new ETag: the page is sent again.
    gh.with(|s| s.repos[0]["description"] = "changed".into());
    let repos = f.client.user_repositories(true).unwrap();
    assert_eq!(repos[0].description.as_deref(), Some("changed"));
    assert_eq!(gh.with(|s| s.remaining), left - 1);
}

#[test]
fn an_empty_quota_pauses_the_client_until_the_reset() {
    let gh = github(1);
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| s.remaining = 1);
    f.client
        .repository(Priority::User, "octo", "repo-1", true)
        .unwrap();
    assert_eq!(f.client.rate("42").remaining, 0);
    // The client knows the quota is spent: nothing more is sent.
    let sent = gh.paths().len();
    let err = f
        .client
        .repository(Priority::User, "octo", "repo-1", true)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubRateLimited);
    assert_eq!(gh.paths().len(), sent);
}

#[test]
fn scripted_failures_become_error_codes() {
    let gh = github(2);
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let read = |name: &str| f.client.repository(Priority::User, "octo", name, true);

    // A server error is retried, then the reply is used.
    gh.fail("/repos/octo/repo-1", Failure::Status(502), Some(1));
    assert_eq!(read("repo-1").unwrap().full_name, "octo/repo-1");
    assert_eq!(gh.count("/repos/octo/repo-1"), 2);

    // Until cleared: every attempt fails.
    gh.fail("/repos/octo/repo-2", Failure::Status(503), None);
    assert_eq!(read("repo-2").unwrap_err().code(), ErrorCode::GitHubUnavailable);
    gh.clear_failures();

    assert_eq!(read("missing").unwrap_err().code(), ErrorCode::GitHubNotFound);

    gh.fail(
        "/repos/octo/repo-2",
        Failure::OrgRestricted("acme".into()),
        Some(1),
    );
    let err = read("repo-2").unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubOrgRestricted);
    assert_eq!(err.params()["org"], "acme");

    gh.fail(
        "/user/repos",
        Failure::Validation("name is too long".into()),
        Some(1),
    );
    let err = f
        .client
        .create_repository(&NewRepository {
            name: "new".into(),
            ..NewRepository::default()
        })
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert_eq!(err.params()["message"], "Validation Failed — name is too long");

    // A secondary limit pauses every request for its Retry-After.
    gh.fail(
        "/repos/octo/repo-1",
        Failure::SecondaryRateLimit { retry_after: 60 },
        Some(1),
    );
    assert_eq!(read("repo-1").unwrap_err().code(), ErrorCode::GitHubRateLimited);
    let sent = gh.paths().len();
    assert_eq!(read("repo-2").unwrap_err().code(), ErrorCode::GitHubRateLimited);
    assert_eq!(gh.paths().len(), sent);
    f.clock.advance(Duration::from_secs(61));
    assert_eq!(read("repo-2").unwrap().full_name, "octo/repo-2");

    // A revoked token expires the account.
    gh.fail("/repos/", Failure::Unauthorized, None);
    // GitHub still accepts the token: the account stays connected.
    assert_eq!(read("repo-1").unwrap_err().code(), ErrorCode::GitHubUnavailable);
    assert!(f.auth.connected());
    gh.fail("/user", Failure::Unauthorized, None);
    assert_eq!(read("repo-1").unwrap_err().code(), ErrorCode::GitHubAuthExpired);
    assert!(!f.auth.connected());
}

#[test]
fn writes_change_the_fake_account() {
    let gh = github(0);
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let repo = f
        .client
        .create_repository(&NewRepository {
            name: "made".into(),
            description: "Made by the test".into(),
            private: true,
            ..NewRepository::default()
        })
        .unwrap();
    assert_eq!(repo.full_name, "octo/made");
    assert!(repo.private);
    assert_eq!(f.client.user_repositories(true).unwrap().len(), 1);
    // The same name again is refused like on GitHub.
    let err = f
        .client
        .create_repository(&NewRepository {
            name: "made".into(),
            ..NewRepository::default()
        })
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
}

#[test]
fn the_device_flow_follows_the_scripted_answers() {
    let gh = github(0);
    let f = fixture(gh.url(), gh.url());

    gh.with(|s| {
        s.device = [
            DeviceAnswer::Pending,
            DeviceAnswer::Pending,
            DeviceAnswer::Approve,
        ]
        .into();
    });
    let device = f.auth.device_start(&[]).unwrap();
    assert_eq!(device.user_code, fake::USER_CODE);
    let account = f.auth.device_wait(&device.id).unwrap();
    assert_eq!(account.login, "octo");
    assert_eq!(account.method, "device");
    assert_eq!(gh.count("/login/oauth/access_token"), 3);
    f.auth.logout().unwrap();

    gh.with(|s| s.device = [DeviceAnswer::Pending, DeviceAnswer::Denied].into());
    let device = f.auth.device_start(&[]).unwrap();
    assert_eq!(
        f.auth.device_wait(&device.id).unwrap_err().code(),
        ErrorCode::GitHubDeviceDenied
    );

    gh.with(|s| s.device = [DeviceAnswer::Expired].into());
    let device = f.auth.device_start(&[]).unwrap();
    assert_eq!(
        f.auth.device_wait(&device.id).unwrap_err().code(),
        ErrorCode::GitHubDeviceExpired
    );
    assert!(!f.auth.connected());
}

#[test]
fn a_connection_with_an_end_renews_itself() {
    let gh = github(1);
    let expiring = |access: &str, refresh: &str| fake::Expiring {
        access: access.into(),
        refresh: refresh.into(),
        renewed: 0,
    };
    gh.with(|s| s.expiring = Some(expiring("access-0", "refresh-0")));
    let f = fixture(gh.url(), gh.url());
    let read = || {
        f.client
            .repository(Priority::User, "octo", "repo-1", true)
            .map(|_| ())
    };
    let renewed = || gh.with(|s| s.expiring.as_ref().unwrap().renewed);
    let device = f.auth.device_start(&[]).unwrap();
    f.auth.device_wait(&device.id).unwrap();
    read().unwrap();
    assert_eq!(renewed(), 0);

    // The next day: renewed before the request, once, and stored.
    f.clock.advance(Duration::from_hours(11));
    read().unwrap();
    read().unwrap();
    assert_eq!(renewed(), 1);
    assert!(f.auth.connected());
    let stored = f.store.get("github:42").unwrap();
    assert!(stored.reveal().contains("access-1") && stored.reveal().contains("refresh-1"));

    // A few minutes before the end, GitHub does not answer: the token still
    // serves. Past the end, the request fails, the account stays connected.
    f.clock.advance(Duration::from_mins(7 * 60 + 55));
    gh.fail("/login/", Failure::Status(503), None);
    read().unwrap();
    f.clock.advance(Duration::from_mins(10));
    assert_eq!(read().unwrap_err().code(), ErrorCode::GitHubUnavailable);
    assert!(f.auth.connected());
    gh.clear_failures();
    read().unwrap();
    assert_eq!(renewed(), 2);

    // Ended sooner than announced: renewed too.
    gh.with(|s| s.expiring.as_mut().unwrap().access = "gone".into());
    let _ = read();
    read().unwrap();
    assert_eq!(renewed(), 3);
    assert!(f.auth.connected());

    // GitHub renews it no more: the user has to connect again.
    gh.with(|s| s.expiring = Some(expiring("other", "other")));
    f.clock.advance(Duration::from_hours(9));
    assert_eq!(read().unwrap_err().code(), ErrorCode::GitHubAuthExpired);
    assert!(!f.auth.connected());
}

fn pull_json(number: u64, state: &str, author: &str) -> serde_json::Value {
    serde_json::json!({
        "number": number,
        "title": format!("Change {number}"),
        "state": state,
        "draft": false,
        "merged_at": null,
        "user": {"login": author, "avatar_url": ""},
        "head": {"ref": format!("feat/{number}"), "label": format!("{author}:feat/{number}"), "sha": "a".repeat(40), "repo": {"full_name": "octo/repo-1"}},
        "base": {"ref": "main", "label": "octo:main", "sha": "b".repeat(40), "repo": {"full_name": "octo/repo-1"}},
        "body": "**Why**",
        "created_at": "2026-12-01T10:00:00Z",
        "updated_at": "2026-12-02T10:00:00Z",
        "html_url": format!("https://github.com/octo/repo-1/pull/{number}"),
        "labels": [{"name": "bug", "color": "d73a4a"}],
        "requested_reviewers": [{"login": "hubot"}],
        "assignees": []
    })
}

#[test]
fn pull_requests_are_listed_by_state_and_read_with_their_details() {
    let gh = github(1);
    let base = "/repos/octo/repo-1";
    let mut detail = pull_json(2, "open", "octo");
    detail["commits"] = 3.into();
    detail["mergeable"] = true.into();
    detail["mergeable_state"] = "clean".into();
    gh.with(|s| {
        s.max_page = 2;
        s.routes.insert(
            format!("{base}/pulls"),
            serde_json::json!([
                pull_json(1, "closed", "hubot"),
                pull_json(2, "open", "octo"),
                pull_json(3, "open", "hubot"),
                pull_json(4, "open", "octo"),
            ]),
        );
        s.routes.insert(format!("{base}/pulls/2"), detail);
        s.routes.insert(
            format!("{base}/pulls/2/files"),
            serde_json::json!([{"filename": "a.rs", "status": "modified", "additions": 2, "deletions": 1, "patch": "@@ -1 +1,2 @@\n-a\n+b\n+c"}]),
        );
        s.routes.insert(
            format!("{base}/pulls/2/commits"),
            serde_json::json!([{"sha": "c".repeat(40), "commit": {"message": "feat: zoom\n\nbody", "author": {"name": "Octo", "date": "2026-12-01T10:00:00Z"}}, "author": {"login": "octo"}}]),
        );
        s.routes.insert(
            format!("{base}/issues/2/comments"),
            serde_json::json!([{"id": 9, "user": {"login": "hubot"}, "body": "LGTM", "created_at": "2026-12-01T11:00:00Z"}]),
        );
        s.routes.insert(
            format!("{base}/pulls/2/reviews"),
            serde_json::json!([{"id": 5, "user": {"login": "hubot"}, "state": "APPROVED", "body": "", "submitted_at": "2026-12-01T12:00:00Z"}]),
        );
        s.routes.insert(
            format!("{base}/commits/{}/check-runs", "a".repeat(40)),
            serde_json::json!({"total_count": 1, "check_runs": [{"name": "build", "status": "completed", "conclusion": "success", "html_url": ""}]}),
        );
        s.routes.insert(
            format!("{base}/commits/{}/status", "a".repeat(40)),
            serde_json::json!({"state": "success", "statuses": []}),
        );
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let p = Priority::View;
    // Open ones only, read over two pages.
    let open = f
        .client
        .pulls(p, "octo", "repo-1", PullState::Open, true)
        .unwrap();
    assert_eq!(open.iter().map(|x| x.number).collect::<Vec<_>>(), [2, 3, 4]);
    let all = f.client.pulls(p, "octo", "repo-1", PullState::All, true).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].status(), PullStatus::Closed);
    let mine = PullFilter {
        author: "octo".into(),
        ..PullFilter::default()
    };
    assert_eq!(open.iter().filter(|x| mine.matches(x)).count(), 2);

    let pull = f.client.pull(p, "octo", "repo-1", 2, true).unwrap();
    assert_eq!(pull.commits, 3);
    assert_eq!(pull.mergeable, Some(true));
    assert_eq!(pull.head.branch, "feat/2");
    assert_eq!(pull.labels[0].name, "bug");
    let files = f.client.pull_files(p, "octo", "repo-1", 2, true).unwrap();
    assert_eq!(files[0].additions, 2);
    assert!(files[0].patch.as_deref().unwrap().starts_with("@@"));
    let commits = f.client.pull_commits(p, "octo", "repo-1", 2, true).unwrap();
    assert_eq!(commits[0].title(), "feat: zoom");
    let comments = f.client.issue_comments(p, "octo", "repo-1", 2, true).unwrap();
    assert_eq!(comments[0].body, "LGTM");
    let reviews = f.client.pull_reviews(p, "octo", "repo-1", 2, true).unwrap();
    assert_eq!(reviews[0].state, "APPROVED");
    let checks = f
        .client
        .checks(p, "octo", "repo-1", &pull.head.sha, true)
        .unwrap();
    assert_eq!(checks.state, CheckState::Success);
    assert_eq!(checks.items.len(), 1);
    // Unknown pull request: GitHub's 404.
    let err = f.client.pull(p, "octo", "repo-1", 99, true).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubNotFound);
}

#[test]
fn a_pull_request_is_created_once_and_checked_before_it_is_sent() {
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let new = NewPull {
        base: "main".into(),
        head: "feat/zoom".into(),
        title: "  feat: zoom ".into(),
        body: "Text".into(),
        draft: true,
    };
    for (field, wrong) in [
        (
            "head",
            NewPull {
                head: "main".into(),
                ..new.clone()
            },
        ),
        (
            "base",
            NewPull {
                base: "--x".into(),
                ..new.clone()
            },
        ),
        (
            "title",
            NewPull {
                title: " ".into(),
                ..new.clone()
            },
        ),
    ] {
        let err = f.client.create_pull("octo", "repo-1", &wrong).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument, "{field}");
    }
    let list = || {
        f.client
            .pulls(Priority::View, "octo", "repo-1", PullState::All, true)
            .unwrap()
    };
    let pull = f.client.create_pull("octo", "repo-1", &new).unwrap();
    assert_eq!((pull.number, pull.title.as_str()), (1, "feat: zoom"));
    assert_eq!(pull.status(), PullStatus::Draft);
    assert_eq!(list().len(), 1);
    // GitHub's refusal comes back, and nothing is sent twice.
    let err = f.client.create_pull("octo", "repo-1", &new).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert_eq!(list().len(), 1);
}

#[test]
fn a_pull_request_is_commented_closed_reopened_and_merged() {
    use crate::MergeMethod;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let sha = "a".repeat(40);
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/pulls".into(),
            serde_json::json!([{"number": 1, "state": "open", "head": {"ref": "zoom", "sha": sha}, "base": {"ref": "main"}}]),
        );
    });
    let c = &f.client;
    let comment = c.comment_pull("octo", "repo-1", 1, "Looks good").unwrap();
    assert_eq!(comment.body, "Looks good");
    for bad in ["", "  \n"] {
        assert_eq!(
            c.comment_pull("octo", "repo-1", 1, bad).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
    }
    assert_eq!(
        c.set_pull_open("octo", "repo-1", 1, false).unwrap().state,
        "closed"
    );
    // A closed one is not merged.
    let err = c
        .merge_pull("octo", "repo-1", 1, MergeMethod::Squash, &sha)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert_eq!(c.set_pull_open("octo", "repo-1", 1, true).unwrap().state, "open");
    // The branch moved since it was shown: nothing is merged.
    let moved = "b".repeat(40);
    let err = c
        .merge_pull("octo", "repo-1", 1, MergeMethod::Squash, &moved)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert_eq!(
        c.merge_pull("octo", "repo-1", 1, MergeMethod::Squash, "HEAD")
            .unwrap_err()
            .code(),
        ErrorCode::InvalidArgument
    );
    c.merge_pull("octo", "repo-1", 1, MergeMethod::Squash, &sha)
        .unwrap();
    let merged = gh.with(|s| s.routes["/repos/octo/repo-1/pulls"][0].clone());
    assert_eq!(merged["merge_method"], "squash");
    assert!(merged["merged_at"].is_string());
    // A merged one cannot be reopened.
    assert!(c.set_pull_open("octo", "repo-1", 1, true).is_err());
}

#[test]
fn a_pull_request_is_edited_and_turned_into_a_draft_and_back() {
    use crate::PullEdit;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/pulls".into(),
            serde_json::json!([{"number": 1, "node_id": "PR_kw1", "state": "open", "title": "old", "draft": false,
                "head": {"ref": "zoom"}, "base": {"ref": "main"}}]),
        );
    });
    let c = &f.client;
    let edit = PullEdit {
        title: Some("  feat: zoom ".into()),
        base: Some("dev".into()),
        ..PullEdit::default()
    };
    let pull = c.edit_pull("octo", "repo-1", 1, &edit).unwrap();
    assert_eq!(
        (pull.title.as_str(), pull.base.branch.as_str()),
        ("feat: zoom", "dev")
    );
    for (field, wrong) in [
        (
            "title",
            PullEdit {
                title: Some(" ".into()),
                ..PullEdit::default()
            },
        ),
        (
            "base",
            PullEdit {
                base: Some("a..b".into()),
                ..PullEdit::default()
            },
        ),
    ] {
        let err = c.edit_pull("octo", "repo-1", 1, &wrong).unwrap_err();
        assert_eq!(err.params().get("field").map(String::as_str), Some(field));
    }
    let draft = || gh.with(|s| s.routes["/repos/octo/repo-1/pulls"][0]["draft"].clone());
    c.set_pull_draft("PR_kw1", true).unwrap();
    assert_eq!(draft(), true);
    c.set_pull_draft("PR_kw1", false).unwrap();
    assert_eq!(draft(), false);
    // GitHub's refusal, sent with a 200, is an error.
    let err = c.set_pull_draft("PR_unknown", true).unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert!(c.set_pull_draft("a b", true).is_err());
}

#[test]
fn the_reviewers_labels_assignees_and_milestone_of_a_pull_request_change() {
    use crate::PullMeta;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/pulls".into(),
            serde_json::json!([{"number": 3, "state": "open", "title": "t",
                "requested_reviewers": [{"login": "ann"}], "labels": [{"name": "bug", "color": "d73a4a"}]}]),
        );
        s.routes.insert(
            "/repos/octo/repo-1/labels".into(),
            serde_json::json!([{"name": "bug", "color": "d73a4a"}, {"name": "docs", "color": "0075ca"}]),
        );
        s.routes.insert(
            "/repos/octo/repo-1/milestones".into(),
            serde_json::json!([{"number": 2, "title": "Beta"}]),
        );
    });
    let c = &f.client;
    assert_eq!(c.labels("octo", "repo-1").unwrap().len(), 2);
    assert_eq!(c.milestones("octo", "repo-1").unwrap()[0].title, "Beta");
    let pull = gh.with(|s| s.routes["/repos/octo/repo-1/pulls"][0].clone());
    let pull: PullRequest = serde_json::from_value(pull).unwrap();
    let was = PullMeta::of(&pull);
    assert_eq!(
        (was.reviewers.clone(), was.labels.clone()),
        (vec!["ann".to_string()], vec!["bug".to_string()])
    );
    let now = PullMeta {
        reviewers: vec!["bob".into()],
        labels: vec!["docs".into(), "bug".into()],
        assignees: vec!["octo".into()],
        milestone: Some(2),
    };
    c.set_pull_meta("octo", "repo-1", 3, &was, &now).unwrap();
    let after: PullRequest =
        serde_json::from_value(gh.with(|s| s.routes["/repos/octo/repo-1/pulls"][0].clone())).unwrap();
    let got = PullMeta::of(&after);
    assert_eq!(got.reviewers, vec!["bob".to_string()]);
    assert_eq!(got.labels, vec!["docs".to_string(), "bug".to_string()]);
    assert_eq!(
        (got.assignees, got.milestone),
        (vec!["octo".to_string()], Some(2))
    );
    // Back to no milestone; a bad login is refused before anything is sent.
    let none = PullMeta {
        milestone: None,
        ..now.clone()
    };
    c.set_pull_meta("octo", "repo-1", 3, &now, &none).unwrap();
    assert!(gh.with(|s| s.routes["/repos/octo/repo-1/pulls"][0]["milestone"].is_null()));
    let wrong = PullMeta {
        assignees: vec!["a b".into()],
        ..none.clone()
    };
    let err = c.set_pull_meta("octo", "repo-1", 3, &none, &wrong).unwrap_err();
    assert_eq!(err.params().get("field").map(String::as_str), Some("assignees"));
}

#[test]
fn issues_are_listed_without_the_pull_requests_and_read_with_their_events() {
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let base = "/repos/octo/repo-1";
    let issue =
        |number: u64, state: &str| serde_json::json!({"number": number, "state": state, "title": "t"});
    let mut pull = issue(2, "open");
    pull["pull_request"] = serde_json::json!({"url": "x"});
    gh.with(|s| {
        s.routes.insert(
            format!("{base}/issues"),
            serde_json::json!([issue(1, "open"), pull, issue(3, "closed")]),
        );
        s.routes.insert(format!("{base}/issues/1"), issue(1, "open"));
        s.routes.insert(
            format!("{base}/issues/1/events"),
            serde_json::json!([
                {"event": "labeled", "actor": {"login": "ann"}, "label": {"name": "bug", "color": "d73a4a"}},
                {"event": "renamed", "actor": null, "rename": {"from": "a", "to": "b"}},
            ]),
        );
    });
    let (c, p) = (&f.client, Priority::View);
    let numbers = |state| {
        c.issues(p, "octo", "repo-1", state, true)
            .unwrap()
            .iter()
            .map(|i| i.number)
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers(PullState::Open), [1]);
    assert_eq!(numbers(PullState::All), [1, 3]);
    assert_eq!(c.issue(p, "octo", "repo-1", 1, true).unwrap().number, 1);
    assert!(c.issue(p, "octo", "repo-1", 0, true).is_err());
    let events = c.issue_events(p, "octo", "repo-1", 1, true).unwrap();
    assert_eq!(events[0].label.as_ref().unwrap().name, "bug");
    assert_eq!(events[1].rename.as_ref().unwrap().to, "b");
}

#[test]
fn an_issue_is_opened_edited_sorted_closed_and_reopened() {
    use crate::{CloseReason, IssueEdit, IssueStatus, NewIssue, PullMeta};
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let posts = || gh.count("/repos/octo/repo-1/issues");
    // Refused before anything is sent.
    let empty = NewIssue::default();
    assert_eq!(
        c.create_issue("octo", "repo-1", &empty).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(posts(), 0);
    let new = NewIssue {
        title: " Zoom is lost ".into(),
        body: "Steps".into(),
        meta: PullMeta {
            labels: vec!["bug".into()],
            assignees: vec!["octo".into()],
            milestone: Some(2),
            ..PullMeta::default()
        },
    };
    let issue = c.create_issue("octo", "repo-1", &new).unwrap();
    assert_eq!((issue.number, issue.title.as_str()), (1, "Zoom is lost"));
    assert_eq!(issue.meta(), new.meta);
    let edit = IssueEdit {
        body: Some("More steps".into()),
        ..IssueEdit::default()
    };
    let issue = c.edit_issue("octo", "repo-1", 1, &edit).unwrap();
    assert_eq!(
        (issue.title.as_str(), issue.body.as_deref()),
        ("Zoom is lost", Some("More steps"))
    );
    // Labels and the rest go through the same request as a pull request.
    let now = PullMeta {
        labels: Vec::new(),
        ..issue.meta()
    };
    c.set_pull_meta("octo", "repo-1", 1, &issue.meta(), &now).unwrap();
    let closed = c
        .close_issue("octo", "repo-1", 1, Some(CloseReason::NotPlanned))
        .unwrap();
    assert_eq!(closed.labels, [] as [Label; 0]);
    assert_eq!(closed.status(), IssueStatus::NotPlanned);
    let open = c.close_issue("octo", "repo-1", 1, None).unwrap();
    assert_eq!(open.status(), IssueStatus::Open);
}

#[test]
fn disabled_issues_are_told_from_a_missing_repository() {
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.fail("/repos/octo/repo-1/issues", Failure::Status(410), None);
    let err = f
        .client
        .issues(Priority::View, "octo", "repo-1", PullState::Open, true)
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubNotFound);
    assert!(err.params().contains_key("gone"));
    let err = f
        .client
        .issues(Priority::View, "octo", "other", PullState::Open, true)
        .unwrap_err();
    assert!(!err.params().contains_key("gone"));
}

#[test]
fn runs_and_their_jobs_are_read_and_run_again() {
    use crate::RunState;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/actions/runs".into(),
            serde_json::json!({"total_count": 1, "workflow_runs": [
                {"id": 7, "name": "CI", "status": "completed", "conclusion": "failure", "head_branch": null},
            ]}),
        );
        s.routes.insert(
            "/repos/octo/repo-1/actions/runs/7/jobs".into(),
            serde_json::json!({"total_count": 1, "jobs": [
                {"id": 70, "name": "test", "status": "completed", "conclusion": "failure", "steps": [
                    {"number": 1, "name": "Checkout", "status": "completed", "conclusion": "success"},
                ]},
            ]}),
        );
    });
    let (c, p) = (&f.client, Priority::View);
    let runs = c.runs(p, "octo", "repo-1", true).unwrap();
    assert_eq!((runs[0].id, runs[0].state()), (7, RunState::Failure));
    assert_eq!(runs[0].branch(), "");
    assert_eq!(
        c.branch_runs(p, "octo", "repo-1", "feat/a&b", true)
            .unwrap()
            .len(),
        1
    );
    assert!(c.branch_runs(p, "octo", "repo-1", "--x", true).is_err());
    let jobs = c.jobs(p, "octo", "repo-1", 7, true).unwrap();
    assert_eq!(jobs[0].steps[0].state(), RunState::Success);
    assert!(c.jobs(p, "octo", "repo-1", 0, true).is_err());
    c.rerun("octo", "repo-1", 7, true).unwrap();
    c.rerun("octo", "repo-1", 7, false).unwrap();
    assert_eq!(gh.count("/repos/octo/repo-1/actions/runs/7/rerun"), 2);
}

#[test]
fn a_write_without_a_body_says_so() {
    use crate::test_server::{Reply, Server};
    let gh = FakeGitHub::start(State::default());
    let api = Server::start(|_| Reply::json(200, r#"{"id": 1, "login": "octo"}"#));
    let f = fixture(&api.url, gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let _ = f.client.rerun("octo", "repo-1", 7, false);
    let headers = api.last().headers;
    assert_eq!(
        headers.get("content-length").map(String::as_str),
        Some("0"),
        "{headers:?}"
    );
    assert!(!headers.contains_key("transfer-encoding"));
}

#[test]
fn a_log_is_downloaded_from_its_temporary_address_without_the_token() {
    use crate::test_server::{Reply, Server};
    let gh = FakeGitHub::start(State::default());
    let files = Server::start(|_| Reply::json(200, "0123456789"));
    let address = files.url.replace("127.0.0.1", "localhost");
    let api = Server::start(move |req| {
        if req.path.ends_with("/logs") {
            Reply::json(302, "").header("Location", &format!("{address}/log?sig=x"))
        } else {
            Reply::json(200, r#"{"id": 1, "login": "octo"}"#)
        }
    });
    let f = fixture(&api.url, gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let log = f.client.job_log(Priority::User, "octo", "repo-1", 70).unwrap();
    assert_eq!((log.text.as_str(), log.truncated), ("0123456789", false));
    assert!(!files.last().headers.contains_key("authorization"));
    let (start, cut) = f
        .client
        .download(Priority::User, "/repos/octo/repo-1/actions/jobs/70/logs", 4)
        .unwrap();
    assert_eq!((start.as_slice(), cut), (b"0123".as_slice(), true));
}

#[test]
fn a_workflow_is_read_started_and_stopped() {
    use crate::{InputKind, Workflow};
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    // on:\n  workflow_dispatch:\n    inputs:\n      dry:\n        type: boolean\n
    let file = "b246CiAgd29ya2Zsb3dfZGlzcGF0Y2g6CiAgICBpbnB1dHM6CiAgICAgIGRyeToK\nICAgICAgICB0eXBlOiBib29sZWFuCg==\n";
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/actions/workflows".into(),
            serde_json::json!({"workflows": [
                {"id": 5, "name": "CI", "path": ".github/workflows/ci.yml", "state": "active"},
                {"id": 6, "name": "Pages", "path": "dynamic/pages", "state": "disabled_manually"},
            ]}),
        );
        s.routes.insert(
            "/repos/octo/repo-1/contents/.github/workflows/ci.yml".into(),
            serde_json::json!({"encoding": "base64", "content": file}),
        );
    });
    let (c, p) = (&f.client, Priority::View);
    let list = c.workflows(p, "octo", "repo-1", true).unwrap();
    assert!(list[0].enabled() && list[0].has_file());
    assert!(!list[1].enabled() && !list[1].has_file());
    let inputs = c
        .workflow_inputs(p, "octo", "repo-1", &list[0], "feat/x")
        .unwrap();
    assert_eq!(inputs.unwrap()[0].kind, InputKind::Boolean);
    assert!(c.workflow_inputs(p, "octo", "repo-1", &list[1], "main").is_err());
    let outside = Workflow {
        path: ".github/workflows/../../x".into(),
        ..Workflow::default()
    };
    assert!(c.workflow_inputs(p, "octo", "repo-1", &outside, "main").is_err());

    let values = [("dry".to_string(), "true".to_string())].into();
    c.dispatch("octo", "repo-1", 5, "main", &values).unwrap();
    assert!(c.dispatch("octo", "repo-1", 5, "a..b", &values).is_err());
    c.enable_workflow("octo", "repo-1", 5, false).unwrap();
    c.enable_workflow("octo", "repo-1", 5, true).unwrap();
    c.cancel_run("octo", "repo-1", 7).unwrap();
    for (path, times) in [
        ("workflows/5/dispatches", 1),
        ("workflows/5/disable", 1),
        ("runs/7/cancel", 1),
    ] {
        assert_eq!(gh.count(&format!("/repos/octo/repo-1/actions/{path}")), times);
    }
}

#[test]
fn a_merge_sends_its_message_deletes_the_branch_and_can_wait_for_the_checks() {
    use crate::{MergeMethod, MergeRequest, Rerun};
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let sha = "c".repeat(40);
    gh.with(|s| {
        s.routes.insert(
            "/repos/octo/repo-1/pulls".into(),
            serde_json::json!([{"number": 2, "node_id": "PR_kw2", "state": "open",
                "head": {"ref": "feat/zoom", "sha": sha}, "base": {"ref": "main"}}]),
        );
        s.write_routes.insert(
            "DELETE /repos/octo/repo-1/git/refs/heads/feat/zoom".into(),
            (204, serde_json::Value::Null),
        );
        s.write_routes.insert(
            "POST /repos/octo/repo-1/actions/jobs/9/rerun".into(),
            (201, serde_json::json!({})),
        );
        s.graphql.push((
            "enablePullRequestAutoMerge".into(),
            serde_json::json!({"errors": [{"message": "Auto merge is not allowed for this repository"}]}),
        ));
        s.graphql.push((
            "mergeQueue(branch".into(),
            serde_json::json!({"data": {"repository": {"mergeQueue": {"id": "MQ_1"}}}}),
        ));
    });
    let c = &f.client;
    let request = MergeRequest {
        method: MergeMethod::Squash,
        sha: sha.clone(),
        title: "Zoom (#2)".into(),
        message: "* zoom".into(),
    };
    c.merge_pull_as("octo", "repo-1", 2, &request).unwrap();
    let writes = gh.with(|s| s.writes.clone());
    let (_, _, body) = writes
        .iter()
        .find(|(m, p, _)| m == "PUT" && p.ends_with("/merge"))
        .unwrap();
    assert_eq!(body["commit_title"], "Zoom (#2)");
    assert_eq!(body["commit_message"], "* zoom");
    c.delete_branch("octo", "repo-1", "feat/zoom").unwrap();
    assert!(c.delete_branch("octo", "repo-1", "bad..name").is_err());
    // GitHub's refusal of auto-merge comes back as a validation error.
    let err = c
        .set_auto_merge("PR_kw2", Some((MergeMethod::Merge, "", "")))
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::GitHubValidation);
    assert!(c.merge_queue("octo", "repo-1", "main").unwrap());
    c.rerun_check("octo", "repo-1", Rerun::Job(9)).unwrap();
    assert_eq!(gh.count("/repos/octo/repo-1/actions/jobs/9/rerun"), 1);
}

#[test]
fn a_review_is_sent_with_its_comments_and_threads_are_answered() {
    use crate::{DraftComment, ReviewEvent, Side};
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let sha = "d".repeat(40);
    gh.with(|s| {
        s.write_routes
            .insert("POST /repos/octo/repo-1/pulls/3/reviews".into(), (200, serde_json::json!({"id": 1})));
        s.write_routes.insert(
            "POST /repos/octo/repo-1/pulls/3/comments/11/replies".into(),
            (201, serde_json::json!({"id": 12})),
        );
        s.graphql.push((
            "reviewThreads".into(),
            serde_json::json!({"data": {"repository": {"pullRequest": {
                "reviewThreads": {"nodes": [{"id": "T_1", "path": "a.rs", "line": 2, "diffSide": "RIGHT",
                    "isResolved": false, "isOutdated": false,
                    "comments": {"nodes": [{"databaseId": 11, "author": {"login": "ana"}, "body": "?", "createdAt": "2026-01-01T00:00:00Z"}]}}]},
                "files": {"nodes": [{"path": "a.rs", "viewerViewedState": "VIEWED"}]}}}}}),
        ));
        s.graphql.push(("resolveReviewThread".into(), serde_json::json!({"data": {}})));
    });
    let c = &f.client;
    let state = c.review_state("octo", "repo-1", 3).unwrap();
    assert_eq!(state.threads[0].comments[0].author, "ana");
    assert_eq!(state.viewed.get("a.rs"), Some(&true));
    c.reply_review_comment("octo", "repo-1", 3, 11, "Because")
        .unwrap();
    c.set_thread_resolved("T_1", true).unwrap();
    let comment = DraftComment {
        path: "a.rs".into(),
        line: 5,
        start_line: Some(3),
        side: Side::Right,
        body: "Shorter?".into(),
    };
    // Changes are not requested without a word.
    let err = c
        .submit_review(
            "octo",
            "repo-1",
            3,
            &sha,
            ReviewEvent::RequestChanges,
            " ",
            std::slice::from_ref(&comment),
        )
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::InvalidArgument);
    c.submit_review("octo", "repo-1", 3, &sha, ReviewEvent::Approve, "", &[comment])
        .unwrap();
    let writes = gh.with(|s| s.writes.clone());
    let (_, _, body) = writes.iter().find(|(_, p, _)| p.ends_with("/reviews")).unwrap();
    assert_eq!(body["event"], "APPROVE");
    assert_eq!(body["comments"][0]["start_line"], 3);
    assert_eq!(body["comments"][0]["side"], "RIGHT");
    assert!(body.get("body").is_none());
}

#[test]
fn an_issue_is_locked_pinned_transferred_and_gets_sub_issues() {
    use crate::LockReason;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.write_routes.insert(
            "PUT /repos/octo/repo-1/issues/5/lock".into(),
            (204, serde_json::Value::Null),
        );
        s.write_routes.insert(
            "DELETE /repos/octo/repo-1/issues/5/lock".into(),
            (204, serde_json::Value::Null),
        );
        s.write_routes.insert(
            "POST /repos/octo/repo-1/issues/5/sub_issues".into(),
            (201, serde_json::json!({"number": 5})),
        );
        s.routes.insert(
            "/repos/octo/repo-1/issues/5/sub_issues".into(),
            serde_json::json!([{"number": 6, "id": 60, "title": "child", "state": "open"}]),
        );
        s.graphql.push((
            "repository(owner: $owner, name: $name) { id }".into(),
            serde_json::json!({"data": {"repository": {"id": "R_2"}}}),
        ));
        s.graphql.push((
            "transferIssue".into(),
            serde_json::json!({"data": {"transferIssue": {"issue": {"number": 77}}}}),
        ));
        s.graphql
            .push(("pinIssue".into(), serde_json::json!({"data": {}})));
    });
    let c = &f.client;
    c.lock_issue("octo", "repo-1", 5, Some(Some(LockReason::Resolved)))
        .unwrap();
    c.lock_issue("octo", "repo-1", 5, None).unwrap();
    let writes = gh.with(|s| s.writes.clone());
    assert_eq!(writes[0].2["lock_reason"], "resolved");
    c.pin_issue("I_5", true).unwrap();
    assert_eq!(c.transfer_issue("I_5", "octo", "repo-2").unwrap(), 77);
    assert_eq!(c.sub_issues("octo", "repo-1", 5, true).unwrap()[0].id, 60);
    c.add_sub_issue("octo", "repo-1", 5, 60).unwrap();
    assert!(c.add_sub_issue("octo", "repo-1", 5, 0).is_err());
    assert!(c.set_issue_type("octo", "repo-1", 5, Some(" ")).is_err());
}

#[test]
fn the_inbox_is_read_and_its_threads_marked() {
    use serde_json::{Value, json};
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.max_page = 2;
        let thread = |id: u32| {
            json!({
                "id": id.to_string(), "unread": true, "reason": "mention",
                "updated_at": "2026-12-20T10:00:00Z",
                "subject": {"title": "T", "type": "Issue", "url": format!("https://api.github.com/repos/octo/app/issues/{id}")},
                "repository": {"full_name": "octo/app"},
            })
        };
        s.routes
            .insert("/notifications".into(), (1..=3).map(thread).collect());
        for (route, status) in [
            ("PATCH /notifications/threads/1", 205),
            ("DELETE /notifications/threads/2", 204),
            ("DELETE /notifications/threads/3/subscription", 204),
            ("PUT /notifications", 205),
            ("PUT /repos/octo/app/notifications", 202),
        ] {
            s.write_routes.insert(route.into(), (status, Value::Null));
        }
    });
    let c = &f.client;
    let inbox = c.notifications(false, true).unwrap();
    assert_eq!(inbox.len(), 3, "every page is read");
    assert_eq!(inbox[2].target(), Subjects::Issue(3));
    c.read_thread("1").unwrap();
    c.finish_thread("2").unwrap();
    c.unsubscribe_thread("3").unwrap();
    c.read_all_threads(None, inbox[0].at()).unwrap();
    c.read_all_threads(Some("octo/app"), inbox[0].at()).unwrap();
    assert!(c.read_all_threads(Some("octo"), 0).is_err());
    assert!(c.read_thread("1/subscription").is_err());
    let writes = gh.with(|s| s.writes.clone());
    assert_eq!(writes.len(), 5);
    assert_eq!(writes[4].2["last_read_at"], "2026-12-20T10:00:00Z");
}

#[test]
fn the_code_of_a_repository_is_browsed() {
    use serde_json::json;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (commit, blob) = ("a".repeat(40), "b".repeat(40));
    let repo = "/repos/octo/repo-1";
    gh.with(|s| {
        let mut route = |path: &str, value| s.routes.insert(format!("{repo}{path}"), value);
        route(
            "/branches",
            json!([{"name": "main", "commit": {"sha": commit}}, {"name": "odd", "commit": {"sha": "x"}}]),
        );
        route(
            &format!("/git/trees/{commit}"),
            json!({"truncated": true, "tree": [
                {"path": "src", "mode": "040000", "type": "tree", "sha": blob},
                {"path": "src/été.rs", "mode": "100644", "type": "blob", "sha": blob, "size": 3},
                {"path": "lib", "mode": "160000", "type": "commit", "sha": blob},
                {"path": "to", "mode": "120000", "type": "blob", "sha": blob, "size": 1},
                {"path": "../out", "mode": "100644", "type": "blob", "sha": blob},
            ]}),
        );
        route(&format!("/git/blobs/{blob}"), json!("fn"));
        route("/readme", json!({"path": "README.md", "content": "77u/IyBI\naQ==\n"}));
        route("/languages", json!({"C": 5, "Rust": 90}));
        route("/commits", json!([{"sha": commit, "commit": {"message": "One\n\nMore"}}]));
        s.graphql.push((
            "blame(path: $path)".into(),
            json!({"data": {"repository": {"object": {"blame": {"ranges": [
                {"startingLine": 3, "endingLine": 4, "commit": {"oid": "c", "messageHeadline": "Two", "author": {"name": "Ann", "user": null}}},
                {"startingLine": 1, "endingLine": 2, "commit": {"oid": "c", "messageHeadline": "One", "author": {"name": "O", "user": {"login": "octo"}}}},
            ]}}}}}),
        ));
    });
    let c = &f.client;
    let branches = c.branch_refs("octo", "repo-1", true).unwrap();
    assert_eq!(branches.len(), 1, "a branch without a commit is left out");
    let tree = c.file_tree("octo", "repo-1", &branches[0].sha).unwrap();
    assert!(tree.truncated);
    let kinds: Vec<EntryKind> = tree.entries.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            EntryKind::Folder,
            EntryKind::File,
            EntryKind::Submodule,
            EntryKind::Link
        ]
    );
    let (bytes, cut) = c.file_content("octo", "repo-1", &blob, 2).unwrap();
    assert_eq!((bytes.len(), cut), (2, true));
    let readme = c.readme("octo", "repo-1", &commit).unwrap().unwrap();
    assert_eq!(readme.text, "# Hi");
    assert!(c.readme("octo", "repo-2", &commit).unwrap().is_none());
    assert_eq!(c.languages("octo", "repo-1", true).unwrap()[0].0, "Rust");
    let log = c.commits("octo", "repo-1", &commit, Some("src/été.rs")).unwrap();
    assert_eq!(log[0].title(), "One");
    assert!(
        gh.paths()
            .iter()
            .any(|p| p.ends_with("&path=src%2F%C3%A9t%C3%A9.rs"))
    );
    let blame = c.blame("octo", "repo-1", &commit, "src/été.rs").unwrap();
    assert_eq!((blame[0].start, blame[0].author.as_str()), (1, "octo"));
    assert_eq!(blame[1].author, "Ann");
    assert!(c.blame("octo", "repo-1", "main", "a").is_err());
}

#[test]
fn a_repository_is_created_with_its_first_files_or_from_a_template() {
    let gh = github(1);
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.write_routes.insert(
            "POST /repos/octo/repo-1/generate".into(),
            (201, fake::repository(9, "acme", "made")),
        );
    });
    let mut new = NewRepository {
        name: "fresh".into(),
        private: true,
        license: "mit".into(),
        ..NewRepository::default()
    };
    f.client.create_repository(&new).unwrap();
    new.org = "acme".into();
    let made = f
        .client
        .create_from_template("octo", "repo-1", &new, true)
        .unwrap();
    assert_eq!(made.full_name, "acme/made");
    let writes = gh.with(|s| s.writes.clone());
    assert_eq!(writes[0].2["auto_init"], true);
    assert_eq!(writes[0].2["license_template"], "mit");
    assert!(writes[0].2.get("gitignore_template").is_none());
    assert_eq!(writes[1].2["owner"], "acme");
    assert_eq!(writes[1].2["include_all_branches"], true);
    new.license = "../x".into();
    new.org.clear();
    assert!(f.client.create_repository(&new).is_err());
}

#[test]
fn files_are_committed_on_a_branch_or_on_a_new_one() {
    use crate::{FileChange, FileCommit};
    use serde_json::json;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (parent, tree, blob, made) = ("a".repeat(40), "b".repeat(40), "c".repeat(40), "d".repeat(40));
    let git = "/repos/octo/repo-1/git";
    gh.with(|s| {
        s.routes.insert(
            format!("{git}/commits/{parent}"),
            json!({"sha": parent, "tree": {"sha": tree}}),
        );
        for path in ["blobs", "trees", "commits"] {
            s.write_routes
                .insert(format!("POST {git}/{path}"), (201, json!({"sha": made})));
        }
        s.write_routes.insert(
            format!("POST {git}/refs"),
            (201, json!({"ref": "refs/heads/fix/a"})),
        );
        s.write_routes.insert(
            format!("PATCH {git}/refs/heads/main"),
            (422, json!({"message": "Update is not a fast forward"})),
        );
    });
    let mut commit = FileCommit {
        branch: "main".into(),
        parent: parent.clone(),
        new_branch: Some("fix/a".into()),
        title: " Fix a ".into(),
        body: "Why".into(),
        changes: vec![
            FileChange::Write {
                path: "a.txt".into(),
                content: b"on: push".to_vec(),
                executable: false,
            },
            FileChange::Move {
                from: "run".into(),
                to: "bin/run".into(),
                blob: blob.clone(),
                executable: true,
            },
            FileChange::Delete { path: "old".into() },
        ],
    };
    let c = &f.client;
    assert_eq!(c.commit_files("octo", "repo-1", &commit).unwrap(), made);
    let writes = gh.with(|s| s.writes.clone());
    let sent = |end: &str| {
        writes
            .iter()
            .find(|(m, p, _)| m == "POST" && p.ends_with(end))
            .unwrap()
            .2
            .clone()
    };
    assert_eq!(sent("/blobs")["content"], "b246IHB1c2g=");
    assert_eq!(
        sent("/trees"),
        json!({"base_tree": tree, "tree": [
            {"path": "a.txt", "mode": "100644", "type": "blob", "sha": made},
            {"path": "run", "mode": "100755", "type": "blob", "sha": null},
            {"path": "bin/run", "mode": "100755", "type": "blob", "sha": blob},
            {"path": "old", "mode": "100644", "type": "blob", "sha": null},
        ]})
    );
    assert_eq!(
        sent("/commits"),
        json!({"message": "Fix a\n\nWhy", "tree": made, "parents": [parent]})
    );
    assert_eq!(sent("/refs"), json!({"ref": "refs/heads/fix/a", "sha": made}));

    // Someone pushed meanwhile: nothing is overwritten.
    commit.new_branch = None;
    let err = c.commit_files("octo", "repo-1", &commit).unwrap_err();
    assert_eq!(err.code(), ErrorCode::Conflict);

    // Refused before anything is sent.
    let before = gh.with(|s| s.writes.len());
    commit.changes = vec![FileChange::Delete { path: "../x".into() }];
    assert!(c.commit_files("octo", "repo-1", &commit).is_err());
    commit.changes.clear();
    assert!(c.commit_files("octo", "repo-1", &commit).is_err());
    assert_eq!(gh.with(|s| s.writes.len()), before);
}

#[test]
fn the_pull_requests_of_the_account_are_searched() {
    use crate::Concern;
    use serde_json::json;
    let gh = FakeGitHub::start(State::default());
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    gh.with(|s| {
        s.routes.insert(
            "/search/issues".into(),
            json!({"total_count": 1, "items": [{
                "number": 7, "title": "Zoom", "state": "open", "draft": true, "user": {"login": "ann"},
                "updated_at": "2026-12-20T10:00:00Z", "html_url": "https://github.com/octo/app/pull/7",
                "repository_url": "https://api.github.com/repos/octo/app", "pull_request": {},
            }]}),
        );
    });
    for concern in Concern::ALL {
        let list = f.client.my_pulls(Priority::Page, concern, false).unwrap();
        assert_eq!((list[0].number, list[0].repository()), (7, "octo/app"));
        assert_eq!(list[0].status(), PullStatus::Draft);
    }
    // Each one is a search of its own, then kept.
    f.client.my_pulls(Priority::Page, Concern::Review, false).unwrap();
    let asked: Vec<String> = gh
        .paths()
        .into_iter()
        .filter(|p| p.starts_with("/search"))
        .collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked[0].contains("review-requested%3A%40me"), "{asked:?}");
    // The palette and the Search page read them again without asking.
    let before = gh.paths().len();
    let kept = f.client.cached_subjects().unwrap();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        (kept[0].number, kept[0].repository.as_str(), kept[0].pull),
        (7, "octo/app", true)
    );
    assert_eq!(gh.paths().len(), before);
}

#[test]
fn the_history_is_read_by_pages_and_two_branches_are_compared() {
    use serde_json::json;
    let gh = github(1);
    let base = "/repos/octo/repo-1";
    let sha = "a".repeat(40);
    let commit = json!({
        "sha": sha, "author": {"login": "octo"},
        "commit": {"message": "Fix it\n\nBecause.", "verification": {"verified": true, "reason": "valid"},
            "author": {"name": "Octo", "date": "2026-12-01T10:00:00Z"}},
    });
    let file = json!({"filename": "a.rs", "status": "modified", "additions": 2, "deletions": 1, "patch": "@@ -1 +1,2 @@\n-a\n+b\n+c"});
    let mut detail = commit.clone();
    detail["stats"] = json!({"additions": 2, "deletions": 1, "total": 3});
    detail["files"] = json!([file]);
    gh.with(|s| {
        s.routes.insert(format!("{base}/commits"), json!([commit]));
        s.routes.insert(format!("{base}/commits/{sha}"), detail);
        s.routes.insert(
            format!("{base}/compare/main...feat%2Fa"),
            json!({"status": "diverged", "ahead_by": 1, "behind_by": 2, "commits": [commit], "files": [file]}),
        );
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let page = c.branch_commits("octo", "repo-1", "main", 1, false).unwrap();
    assert!(!page.more && page.commits[0].commit.verification.verified);
    let read = c.commit_with_files("octo", "repo-1", &sha).unwrap();
    assert_eq!((read.commit.title(), read.stats.additions), ("Fix it", 2));
    assert_eq!(read.files[0].filename, "a.rs");
    let range = c.compare_refs("octo", "repo-1", "main", "feat/a").unwrap();
    assert_eq!((range.ahead_by, range.behind_by, range.files.len()), (1, 2, 1));
    // Nothing that is not a name reaches the address.
    for bad in ["", "a..b", "-x", "a b"] {
        assert!(
            c.branch_commits("octo", "repo-1", bad, 1, false).is_err(),
            "{bad}"
        );
        assert!(c.compare_refs("octo", "repo-1", "main", bad).is_err(), "{bad}");
    }
    assert!(c.commit_with_files("octo", "repo-1", "main").is_err());
}

#[test]
fn labels_and_milestones_are_created_changed_and_deleted() {
    use crate::{LabelDraft, MilestoneDraft};
    use serde_json::json;
    let gh = github(1);
    let base = "/repos/octo/repo-1";
    gh.with(|s| {
        for route in [
            "POST labels",
            "PATCH labels/help%20wanted",
            "DELETE labels/help%20wanted",
            "POST milestones",
            "PATCH milestones/3",
            "DELETE milestones/3",
        ] {
            let (method, path) = route.split_once(' ').unwrap();
            s.write_routes
                .insert(format!("{method} {base}/{path}"), (200, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let label = LabelDraft {
        name: " bug ".into(),
        color: "d73a4a".into(),
        description: "Broken".into(),
    };
    c.create_label("octo", "repo-1", &label).unwrap();
    c.edit_label("octo", "repo-1", "help wanted", &label).unwrap();
    c.delete_label("octo", "repo-1", "help wanted").unwrap();
    let milestone = MilestoneDraft {
        title: "v1".into(),
        due: Some(20_088),
        ..MilestoneDraft::default()
    };
    c.save_milestone("octo", "repo-1", None, &milestone).unwrap();
    c.save_milestone("octo", "repo-1", Some(3), &milestone).unwrap();
    c.set_milestone_open("octo", "repo-1", 3, false).unwrap();
    c.delete_milestone("octo", "repo-1", 3).unwrap();
    assert_eq!(gh.with(|s| s.writes.len()), 7);
    // Nothing is sent for what GitHub would refuse.
    let red = LabelDraft {
        color: "red".into(),
        ..label
    };
    assert!(c.create_label("octo", "repo-1", &red).is_err());
    assert!(c.delete_label("octo", "repo-1", "..").is_err());
    assert!(c.delete_milestone("octo", "repo-1", 0).is_err());
    assert_eq!(gh.with(|s| s.writes.len()), 7);
}

#[test]
fn reviewers_are_suggested_and_the_owners_of_the_code_known() {
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.graphql.push((
            "suggestedReviewers".into(),
            json!({"data": {"repository": {
                "pullRequest": {"suggestedReviewers": [{"reviewer": {"login": "zoe"}}]},
                "a": null, "b": {"text": "* @octo\n*.md @ada"}, "c": {"text": "* @nobody"},
            }}}),
        ));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let hints = f.client.review_hints("octo", "repo-1", 2, "main").unwrap();
    assert_eq!(hints.suggested, ["zoe"]);
    // The first file found is the one GitHub uses.
    let owners = hints.owners.unwrap();
    assert_eq!(owners.of_all(["a.rs", "b.md"]), ["octo", "ada"]);
    assert!(f.client.review_hints("octo", "repo-1", 2, "a..b").is_err());
}

#[test]
fn reactions_and_references_are_read_and_a_reaction_is_sent() {
    use crate::Reaction;
    use serde_json::json;
    let group = |mine: bool, count: u64| json!([{"content": "HEART", "viewerHasReacted": mine, "reactors": {"totalCount": count}}]);
    let gh = github(1);
    gh.with(|s| {
        // The second page of comments, asked with the cursor.
        s.graphql.push((
            "\"after\":\"next\"".into(),
            json!({"data": {"repository": {"target": {"id": "I_1", "comments": {
                "pageInfo": {"hasNextPage": false, "endCursor": null},
                "nodes": [{"id": "C_2", "databaseId": 12, "reactionGroups": group(true, 1)}],
            }}}}}),
        ));
        s.graphql.push((
            "issueOrPullRequest".into(),
            json!({"data": {"repository": {"target": {
                "id": "I_1", "reactionGroups": group(false, 3),
                "comments": {
                    "pageInfo": {"hasNextPage": true, "endCursor": "next"},
                    "nodes": [{"id": "C_1", "databaseId": 11, "reactionGroups": group(false, 0)}],
                },
                "timelineItems": {"nodes": [
                    {"createdAt": "2026-12-01T10:00:00Z", "willCloseTarget": true, "actor": {"login": "ada"},
                     "source": {"__typename": "PullRequest", "number": 9, "title": "Zoom", "url": "https://github.com/octo/repo-1/pull/9",
                                "repository": {"nameWithOwner": "octo/repo-1"}}},
                    {"createdAt": "2026-12-01T10:00:00Z", "willCloseTarget": false, "actor": null, "source": {}},
                ]},
            }}}}),
        ));
        s.graphql.push(("addReaction".into(), json!({"data": {}})));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let mut echoes = f.client.echoes("octo", "repo-1", 7).unwrap();
    assert_eq!(echoes.description.counts[0].count, 3);
    assert_eq!(echoes.comments[&11].counts, []);
    assert!(echoes.comments[&12].mine(Reaction::Heart));
    assert_eq!(echoes.references.len(), 1);
    assert!(echoes.references[0].closes && echoes.references[0].pull);
    assert_eq!(echoes.of_mut("C_1").unwrap().subject, "C_1");
    assert!(echoes.of_mut("").is_none());
    f.client.react("C_1", Reaction::Up, true).unwrap();
    assert!(f.client.react("", Reaction::Up, true).is_err());
    assert!(f.client.echoes("octo", "repo-1", 0).is_err());
}

#[test]
fn a_repository_is_administered() {
    use crate::{RepoOption, RepoSettings};
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        for (route, status) in [
            ("PATCH /repos/octo/repo-1", 200),
            ("PUT /repos/octo/repo-1/topics", 200),
            ("POST /repos/octo/repo-1/transfer", 202),
            ("DELETE /repos/octo/repo-1", 204),
        ] {
            s.write_routes.insert(route.into(), (status, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let was = RepoSettings {
        name: "repo-1".into(),
        visibility: "private".into(),
        default_branch: "main".into(),
        options: vec![RepoOption::Merge],
        ..RepoSettings::default()
    };
    let mut now = was.clone();
    f.client.edit_repository("octo", "repo-1", &was, &now).unwrap();
    now.topics = vec!["rust".into()];
    now.name = "renamed".into();
    f.client.edit_repository("octo", "repo-1", &was, &now).unwrap();
    f.client.archive_repository("octo", "repo-1", true).unwrap();
    f.client.transfer_repository("octo", "repo-1", "ada").unwrap();
    assert!(f.client.transfer_repository("octo", "repo-1", "Octo").is_err());
    assert!(f.client.transfer_repository("octo", "repo-1", "a/b").is_err());
    f.client.delete_repository("octo", "repo-1").unwrap();
    // Nothing for the settings left as they were.
    let bodies = gh.with(|s| s.writes.iter().map(|w| w.2.clone()).collect::<Vec<_>>());
    assert_eq!(
        bodies[..4],
        [
            json!({"names": ["rust"]}),
            json!({"name": "renamed"}),
            json!({"archived": true}),
            json!({"new_owner": "ada"}),
        ]
    );
}

#[test]
fn stars_and_notifications_follow_the_account() {
    use crate::Watch;
    use serde_json::json;
    let gh = github(1);
    let repo = |id: &str, name: &str| json!({"id": id, "nameWithOwner": name, "stargazerCount": 4, "url": "https://github.com/a/b", "isArchived": false});
    gh.with(|s| {
        s.graphql.push((
            "viewerSubscription".into(),
            json!({"data": {"repository": {"id": "R_1", "viewerHasStarred": true, "viewerSubscription": "IGNORED"}}}),
        ));
        s.graphql.push((
            "\"after\":\"next\"".into(),
            json!({"data": {"viewer": {"starredRepositories": {
                "pageInfo": {"hasNextPage": false, "endCursor": null}, "nodes": [repo("R_2", "c/d")]}}}}),
        ));
        s.graphql.push((
            "starredRepositories".into(),
            json!({"data": {"viewer": {"starredRepositories": {
                "pageInfo": {"hasNextPage": true, "endCursor": "next"}, "nodes": [repo("R_1", "a/b")]}}}}),
        ));
        s.graphql.push((
            "lists(first".into(),
            json!({"data": {"viewer": {"lists": {"nodes": [
                {"id": "L_1", "name": "Tools", "items": {"nodes": [{"id": "R_2"}, {}]}}]}}}}),
        ));
        for change in ["addStar", "removeStar", "updateSubscription", "updateUserListsForItem"] {
            s.graphql.push((change.into(), json!({"data": {}})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let attention = f.client.attention("octo", "repo-1").unwrap();
    assert!(attention.starred);
    assert_eq!(attention.watch, Some(Watch::Ignored));
    let stars = f.client.stars().unwrap();
    let lists: Vec<_> = stars.repositories.iter().map(|r| r.lists.len()).collect();
    assert_eq!(lists, [0, 1]);
    assert_eq!(stars.lists[0].name, "Tools");
    f.client.star("R_1", false).unwrap();
    f.client.star("R_1", true).unwrap();
    f.client.watch("R_1", Watch::All).unwrap();
    f.client.set_star_lists("R_1", &["L_1".into()]).unwrap();
    assert!(f.client.star("", true).is_err());
    assert!(f.client.watch("", Watch::All).is_err());
}

#[test]
fn who_has_access_is_read_and_changed() {
    use crate::Role;
    use serde_json::json;
    let gh = github(1);
    let at = |rest: &str| format!("/repos/octo/repo-1{rest}");
    gh.with(|s| {
        s.routes.extend([
            (
                at("/collaborators"),
                json!([{"login": "octo", "role_name": "admin"}, {"login": "bob", "role_name": "write"}]),
            ),
            (
                at("/invitations"),
                json!([{"id": 5, "invitee": {"login": "zoe"}, "permissions": "read",
                "created_at": "2026-12-01T10:00:00Z", "expired": false}]),
            ),
            (
                at("/teams"),
                json!([{"slug": "core", "name": "Core", "permission": "push"}]),
            ),
            (
                "/orgs/octo/teams".into(),
                json!([{"slug": "core", "name": "Core"}, {"slug": "docs", "name": "Docs"}]),
            ),
        ]);
        for route in [
            "PUT /repos/octo/repo-1/collaborators/ada",
            "DELETE /repos/octo/repo-1/collaborators/bob",
            "PATCH /repos/octo/repo-1/invitations/5",
            "DELETE /repos/octo/repo-1/invitations/5",
            "PUT /orgs/octo/teams/docs/repos/octo/repo-1",
            "DELETE /orgs/octo/teams/core/repos/octo/repo-1",
        ] {
            s.write_routes.insert(route.into(), (200, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (c, owner, name) = (&f.client, "octo", "repo-1");
    assert_eq!(c.members(owner, name).unwrap()[1].role, "write");
    let invited = c.invitations(owner, name).unwrap();
    assert_eq!((invited[0].login.as_str(), invited[0].at > 0), ("zoe", true));
    assert_eq!(c.repository_teams(owner, name).unwrap()[0].id, "core");
    assert_eq!(c.organization_teams(owner).unwrap().len(), 2);
    c.set_member(owner, name, "ada", None).unwrap();
    c.set_member(owner, name, "ada", Some(Role::Read)).unwrap();
    c.remove_member(owner, name, "bob").unwrap();
    c.set_invitation(owner, name, 5, Some(Role::Triage)).unwrap();
    c.set_invitation(owner, name, 5, None).unwrap();
    c.set_team(owner, name, "docs", Some(Role::Write)).unwrap();
    c.set_team(owner, name, "core", None).unwrap();
    assert!(c.set_member(owner, name, "a/b", None).is_err());
    assert!(c.set_invitation(owner, name, 0, None).is_err());
    let bodies = gh.with(|s| s.writes.iter().map(|w| w.2.clone()).collect::<Vec<_>>());
    assert_eq!(bodies[1], json!({"permission": "pull"}));
    assert_eq!(bodies[3], json!({"permissions": "triage"}));
    assert_eq!(bodies[5], json!({"permission": "push"}));
}

#[test]
fn branches_are_protected() {
    use crate::{Rule, RulesetDraft};
    use serde_json::json;
    let gh = github(1);
    let at = |rest: &str| format!("/repos/octo/repo-1{rest}");
    gh.with(|s| {
        s.routes.extend([
            (at("/rulesets"), json!([{"id": 7}, {"id": 8}])),
            (
                at("/rulesets/7"),
                json!({"id": 7, "name": "main", "target": "branch", "source_type": "Repository",
                    "enforcement": "active", "rules": [{"type": "deletion"}]}),
            ),
            (
                at("/rulesets/8"),
                json!({"id": 8, "name": "all", "target": "branch", "source_type": "Organization", "rules": []}),
            ),
            (at("/branches"), json!([{"name": "main"}, {"name": "by-ruleset"}])),
            (at("/branches/main/protection"), json!({"required_signatures": {"enabled": true}})),
        ]);
        for route in ["POST /rulesets", "PUT /rulesets/7", "DELETE /rulesets/7", "DELETE /branches/main/protection"] {
            let (method, path) = route.split_once(' ').unwrap();
            s.write_routes
                .insert(format!("{method} {}", at(path)), (200, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (c, owner, name) = (&f.client, "octo", "repo-1");
    let rulesets = c.rulesets(owner, name).unwrap();
    assert_eq!(rulesets[0].draft.rules, [Rule::Deletion]);
    assert!(rulesets[1].inherited);
    let branches = c.protected_branches(owner, name).unwrap();
    assert_eq!(branches.len(), 1);
    assert!(branches[0].rules.contains(&Rule::Signatures));
    let draft = RulesetDraft {
        name: "new".into(),
        ..RulesetDraft::default()
    };
    c.save_ruleset(owner, name, None, &draft).unwrap();
    c.save_ruleset(owner, name, Some(&rulesets[0]), &draft).unwrap();
    // That of the organization is changed there.
    assert!(c.save_ruleset(owner, name, Some(&rulesets[1]), &draft).is_err());
    c.delete_ruleset(owner, name, 7).unwrap();
    c.unprotect_branch(owner, name, "main").unwrap();
    assert!(c.unprotect_branch(owner, name, "a..b").is_err());
    let sent = gh.with(|s| s.writes[0].2.clone());
    assert_eq!(sent["enforcement"], "disabled");
}

#[test]
fn webhooks_keys_and_the_site_are_managed() {
    use crate::{PagesDraft, PagesSource, WebhookDraft};
    use serde_json::json;
    let gh = github(1);
    let at = |rest: &str| format!("/repos/octo/repo-1{rest}");
    gh.with(|s| {
        s.routes.extend([
            (
                at("/hooks"),
                json!([{"id": 3, "active": true, "events": ["push"], "last_response": {"code": 502},
                    "config": {"url": "https://ci.test/hook", "secret": "********"}}]),
            ),
            (
                at("/keys"),
                json!([{"id": 4, "title": "server", "read_only": true, "created_at": "2026-12-01T10:00:00Z"}]),
            ),
            (
                at("/pages"),
                json!({"html_url": "https://octo.github.io/repo-1/", "status": "errored", "cname": null,
                    "https_enforced": true, "build_type": "legacy", "source": {"branch": "main", "path": "/docs"}}),
            ),
            (
                at("/pages/builds/latest"),
                json!({"status": "errored", "error": {"message": "Page build failed."}}),
            ),
        ]);
        for route in [
            "POST /hooks",
            "PATCH /hooks/3/config",
            "PATCH /hooks/3",
            "POST /hooks/3/pings",
            "DELETE /hooks/3",
            "POST /keys",
            "DELETE /keys/4",
            "POST /pages",
            "PUT /pages",
            "DELETE /pages",
        ] {
            let (method, path) = route.split_once(' ').unwrap();
            s.write_routes
                .insert(format!("{method} {}", at(path)), (200, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (c, owner, name) = (&f.client, "octo", "repo-1");
    let hooks = c.webhooks(owner, name).unwrap();
    assert!(hooks[0].signed && hooks[0].last == Some(502));
    let mut hook = WebhookDraft {
        url: "https://ci.test/hook".into(),
        active: false,
        events: vec!["push".into()],
        secret: "s3".into(),
    };
    c.save_webhook(owner, name, None, &hook).unwrap();
    hook.secret.clear();
    c.save_webhook(owner, name, Some(3), &hook).unwrap();
    c.ping_webhook(owner, name, 3).unwrap();
    c.delete_webhook(owner, name, 3).unwrap();
    assert!(c.deploy_keys(owner, name).unwrap()[0].read_only);
    let key = format!("ssh-ed25519 {}", "A".repeat(68));
    c.add_deploy_key(owner, name, "server", &key, true).unwrap();
    assert!(c.add_deploy_key(owner, name, "server", "private", true).is_err());
    c.delete_deploy_key(owner, name, 4).unwrap();
    let pages = c.pages(owner, name).unwrap().unwrap();
    assert_eq!(pages.error, "Page build failed.");
    let draft = PagesDraft {
        source: PagesSource::Workflow,
        domain: "docs.example.com".into(),
        https: true,
    };
    c.save_pages(owner, name, Some(&pages), &draft).unwrap();
    c.save_pages(owner, name, None, &draft).unwrap();
    c.delete_pages(owner, name).unwrap();
    let bodies = gh.with(|s| s.writes.iter().map(|w| w.2.clone()).collect::<Vec<_>>());
    assert_eq!(bodies[0]["config"]["secret"], "s3");
    // Not named: the secret there is stays.
    assert_eq!(
        bodies[1],
        json!({"url": "https://ci.test/hook", "content_type": "json"})
    );
    let site = bodies.iter().find(|b| b["cname"] == "docs.example.com").unwrap();
    assert_eq!(
        *site,
        json!({"build_type": "workflow", "cname": "docs.example.com"})
    );
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one repository, its answers and what is sent"
)]
fn secrets_are_sealed_and_the_rest_is_managed() {
    use crate::{DeployFrom, Environment, Place, Variable};
    use nexora_secrets::Secret;
    use serde_json::json;
    let gh = github(1);
    let at = |rest: &str| format!("/repos/octo/repo-1{rest}");
    let public = wire::to_base64(&[9; 32]);
    gh.with(|s| {
        s.routes.extend([
            (
                at("/actions/secrets"),
                json!({"secrets": [{"name": "TOKEN", "updated_at": "2026-12-01T10:00:00Z"}]}),
            ),
            (
                at("/actions/secrets/public-key"),
                json!({"key_id": "k1", "key": public.clone()}),
            ),
            (
                "/orgs/octo/actions/secrets/public-key".into(),
                json!({"key_id": "k2", "key": public}),
            ),
            (
                "/orgs/octo/actions/secrets/SHARED".into(),
                json!({"name": "SHARED", "visibility": "all"}),
            ),
            (
                at("/environments/pre%20prod/variables"),
                json!({"variables": [{"name": "URL", "value": "x"}]}),
            ),
            (
                at("/actions/caches"),
                json!({"actions_caches": [{"id": 9, "key": "cargo", "ref": "refs/heads/main"}]}),
            ),
            (
                at("/actions/runs/7/artifacts"),
                json!({"artifacts": [{"id": 5, "name": "setup", "size_in_bytes": 12}]}),
            ),
            ("/users/ada".into(), json!({"login": "ada", "id": 42})),
        ]);
        for route in [
            "PUT /repos/octo/repo-1/actions/secrets/TOKEN",
            "PUT /orgs/octo/actions/secrets/SHARED",
            "PUT /orgs/octo/actions/secrets/NEW",
            "PATCH /repos/octo/repo-1/actions/variables/URL",
            "DELETE /repos/octo/repo-1/actions/secrets/TOKEN",
            "PUT /repos/octo/repo-1/environments/production",
            "DELETE /repos/octo/repo-1/actions/caches/9",
            "DELETE /repos/octo/repo-1/actions/artifacts/5",
        ] {
            s.write_routes.insert(route.into(), (200, json!({})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let (c, owner, name) = (&f.client, "octo", "repo-1");
    let here = Place::Repository;
    assert_eq!(c.action_secrets(owner, name, &here).unwrap()[0].name, "TOKEN");
    let value = Secret::new("typed value");
    c.set_action_secret(owner, name, &here, "TOKEN", &value).unwrap();
    c.set_action_secret(owner, name, &Place::Organization, "SHARED", &value)
        .unwrap();
    c.set_action_secret(owner, name, &Place::Organization, "NEW", &value)
        .unwrap();
    assert!(
        c.set_action_secret(owner, name, &here, "GITHUB_X", &value)
            .is_err()
    );
    let staging = Place::Environment("pre prod".into());
    let mut url = c.action_variables(owner, name, &staging).unwrap().remove(0);
    assert_eq!(
        url,
        Variable {
            name: "URL".into(),
            value: "x".into()
        }
    );
    url.value = "y".into();
    c.set_action_variable(owner, name, &here, Some("URL"), &url)
        .unwrap();
    c.delete_action_setting(owner, name, &here, "TOKEN", true)
        .unwrap();
    let env = Environment {
        name: "production".into(),
        wait: 5,
        from: DeployFrom::Protected,
        ..Environment::default()
    };
    c.save_environment(owner, name, &env, &["ada".into()]).unwrap();
    assert_eq!(c.caches(owner, name).unwrap()[0].branch(), "main");
    c.delete_cache(owner, name, 9).unwrap();
    assert_eq!(c.artifacts(owner, name, 7, false).unwrap()[0].size, 12);
    c.delete_artifact(owner, name, 5).unwrap();
    let writes = gh.with(|s| s.writes.clone());
    assert!(!format!("{writes:?}").contains("typed value"));
    assert_eq!(writes[0].2["key_id"], "k1");
    // Who may use it does not change; a new one is for this repository alone.
    assert_eq!(writes[1].2["visibility"], "all");
    assert_eq!(writes[2].2["visibility"], "selected");
    let env = writes.iter().find(|w| w.1.ends_with("production")).unwrap();
    assert_eq!(
        env.2,
        json!({"wait_timer": 5, "prevent_self_review": false, "reviewers": [{"type": "User", "id": 42}],
            "deployment_branch_policy": {"protected_branches": true, "custom_branch_policies": false}})
    );
}

#[test]
fn gists_are_read_written_and_starred() {
    use crate::GistDraft;
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        let gist = json!({"id": "ab12", "description": "Notes", "public": false,
            "files": {"a.md": {"filename": "a.md", "content": "text", "size": 4}}});
        s.routes.insert("/gists".into(), json!([gist.clone()]));
        s.routes.insert("/gists/ab12".into(), gist.clone());
        for route in ["POST /gists", "PATCH /gists/ab12"] {
            s.write_routes.insert(route.into(), (200, gist.clone()));
        }
        for route in ["DELETE /gists/ab12", "PUT /gists/ab12/star"] {
            s.write_routes
                .insert(route.into(), (204, serde_json::Value::Null));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    assert_eq!(f.client.gists(false, false).unwrap()[0].title(), "Notes");
    let (gist, starred) = f.client.gist("ab12").unwrap();
    assert!(gist.whole() && !starred);
    let draft = GistDraft {
        description: "Other".into(),
        public: true,
        files: vec![(Some("a.md".into()), "b.md".into(), "new".into())],
    };
    f.client.save_gist(Some(&gist), &draft).unwrap();
    f.client.save_gist(None, &draft).unwrap();
    f.client.star_gist("ab12", true).unwrap();
    f.client.delete_gist("ab12").unwrap();
    let writes = gh.with(|s| s.writes.clone());
    assert_eq!(writes[0].2["files"]["a.md"]["filename"], "b.md");
    assert_eq!(writes[1].2["public"], true);
    assert_eq!(writes.len(), 4);
}

#[test]
fn the_account_and_its_keys_are_managed() {
    use crate::{KeyUse, Status};
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.routes.insert(
            "/user/gpg_keys".into(),
            json!([{"id": 3, "name": "", "key_id": "ABCD", "emails": [{"email": "a@example.com"}],
                "expires_at": null}]),
        );
        s.graphql.push((
            "viewer { status".into(),
            json!({"data": {"viewer": {"status": {"message": "Away", "emoji": ":palm_tree:",
                "indicatesLimitedAvailability": true}}}}),
        ));
        s.graphql.push((
            "changeUserStatus".into(),
            json!({"data": {"changeUserStatus": {"clientMutationId": null}}}),
        ));
        for route in ["POST /user/keys", "POST /user/emails"] {
            s.write_routes.insert(route.into(), (201, json!([])));
        }
        for route in ["DELETE /user/emails", "DELETE /user/ssh_signing_keys/7"] {
            s.write_routes
                .insert(route.into(), (204, serde_json::Value::Null));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    assert_eq!(f.client.gpg_keys().unwrap()[0].emails, ["a@example.com"]);
    let status = f.client.status().unwrap();
    assert!(status.busy && status.message == "Away");
    f.client.set_status(&Status::default()).unwrap();
    let key = format!("ssh-ed25519 {}", "A".repeat(68));
    assert!(f.client.add_ssh_key(KeyUse::SignIn, "", &key).is_err());
    f.client.add_ssh_key(KeyUse::SignIn, "Laptop", &key).unwrap();
    f.client.delete_ssh_key(KeyUse::Signing, 7).unwrap();
    f.client.add_email("b@example.com").unwrap();
    f.client.delete_email("b@example.com").unwrap();
    let writes = gh.with(|s| s.writes.clone());
    let sent = writes.iter().filter(|w| w.1 == "/user/emails").count();
    assert_eq!(sent, 2);
    assert!(
        writes
            .iter()
            .any(|w| w.1 == "/user/keys" && w.2["title"] == "Laptop")
    );
}

#[test]
fn github_is_searched_and_an_organization_managed() {
    use crate::{Hit, SearchKind};
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.routes.insert(
            "/search/repositories".into(),
            json!({"total_count": 120, "items": [{"full_name": "ana/tool", "stargazers_count": 4}]}),
        );
        s.routes.insert(
            "/users/ana".into(),
            json!({"id": 9, "login": "ana", "type": "User"}),
        );
        s.routes.insert(
            "/user/memberships/orgs".into(),
            json!([{"state": "pending", "role": "member", "organization": {"login": "acme"}}]),
        );
        s.write_routes
            .insert("POST /orgs/acme/invitations".into(), (201, json!({})));
        s.write_routes
            .insert("PATCH /user/memberships/orgs/acme".into(), (200, json!({})));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let hits = f.client.search(SearchKind::Repositories, "tool").unwrap();
    assert_eq!(hits.total, 120);
    assert!(matches!(&hits.items[0], Hit::Repository(r) if r.full_name == "ana/tool"));
    assert!(f.client.search(SearchKind::Code, "  ").is_err());
    assert!(f.client.memberships().unwrap()[0].pending);
    f.client.join_organization("acme").unwrap();
    f.client.invite_to_org("acme", "ana", false).unwrap();
    assert!(f.client.invite_to_org("acme", "nobody", false).is_err());
    let writes = gh.with(|s| s.writes.clone());
    assert_eq!(writes[1].2["invitee_id"], 9);
    assert_eq!(writes.len(), 2);
}

#[test]
fn alerts_statistics_and_packages_are_read() {
    use crate::AlertKind;
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        let base = "/repos/octo/repo-1";
        s.routes.insert(
            format!("{base}/secret-scanning/alerts"),
            json!([{"number": 5, "secret_type_display_name": "API key", "secret": "hidden-value"}]),
        );
        s.routes
            .insert(format!("{base}/stats/participation"), json!({"all": [1, 0, 4]}));
        s.routes.insert(
            format!("{base}/traffic/views"),
            json!({"count": 9, "uniques": 2, "views": []}),
        );
        s.routes.insert("/users/octo/packages".into(), json!([]));
        s.write_routes.insert(
            format!("PATCH {base}/secret-scanning/alerts/5"),
            (200, json!({"secret": "hidden-value"})),
        );
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let alerts = c.alerts("octo", "repo-1", AlertKind::Secret).unwrap();
    assert_eq!(alerts[0].number, 5);
    let off = c.alerts("octo", "repo-1", AlertKind::Code).unwrap_err();
    assert!(hidden(&off));
    c.close_alert("octo", "repo-1", AlertKind::Secret, 5, "revoked")
        .unwrap();
    assert!(
        c.close_alert("octo", "repo-1", AlertKind::Secret, 5, "tolerable")
            .is_err()
    );
    assert_eq!(gh.with(|s| s.writes[0].2["resolution"].clone()), "revoked");
    assert_eq!(c.weekly_commits("octo", "repo-1").unwrap(), Some(vec![1, 0, 4]));
    assert_eq!(c.traffic_views("octo", "repo-1").unwrap().unique, 2);
    assert_eq!(c.packages("octo", "repo-1", false).unwrap(), []);
}

#[test]
fn discussions_are_read_and_written() {
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.graphql.push((
            "hasDiscussionsEnabled".into(),
            json!({"data": {"repository": {"id": "R1", "hasDiscussionsEnabled": true,
                "discussionCategories": {"nodes": [{"id": "C1", "name": "Q&A", "isAnswerable": true}]},
                "discussions": {"nodes": [{"number": 3, "title": "How?", "author": null,
                    "category": {"id": "C1", "name": "Q&A"}, "isAnswered": true,
                    "comments": {"totalCount": 2}}]}}}}),
        ));
        s.graphql.push((
            "discussion(number".into(),
            json!({"data": {"repository": {"discussion": {"id": "D3", "number": 3, "title": "How?",
                "body": "Like this?", "comments": {"nodes": [{"id": "M1", "body": "Yes",
                    "isAnswer": true, "replies": {"nodes": [{"id": "M2", "body": "Thanks"}]}}]}}}}}),
        ));
        s.graphql.push((
            "createDiscussion".into(),
            json!({"data": {"createDiscussion": {"discussion": {"number": 4}}}}),
        ));
        s.graphql
            .push(("addDiscussionComment".into(), json!({"data": {}})));
        s.graphql
            .push(("unmarkDiscussionCommentAsAnswer".into(), json!({"data": {}})));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let found = c.discussions("octo", "repo-1", None).unwrap();
    assert!(found.enabled && found.categories[0].answerable && found.list[0].answered);
    assert_eq!(found.list[0].author, "");
    let thread = c.discussion("octo", "repo-1", 3).unwrap();
    assert_eq!(thread.said.id, "D3");
    assert_eq!(thread.comments[0].replies[0].body, "Thanks");
    assert_eq!(c.create_discussion("R1", "C1", "New", "Text").unwrap(), 4);
    assert!(c.create_discussion("R1", "C1", " ", "Text").is_err());
    c.comment_discussion("D3", Some("M1"), "Welcome").unwrap();
    assert!(c.comment_discussion("D3", None, "  ").is_err());
    c.mark_answer("M1", false).unwrap();
}

#[test]
fn a_board_is_read_and_changed() {
    use crate::{CardKind, CardValue};
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.graphql.push(("node(id".into(), json!({"data": {"node": {"id": "B1", "title": "Roadmap", "url": "https://github.com/users/octo/projects/1",
            "viewerCanUpdate": true,
            "fields": {"nodes": [
                {"id": "T", "name": "Title", "dataType": "TITLE"},
                {"id": "S", "name": "Status", "dataType": "SINGLE_SELECT", "options": [
                    {"id": "todo", "name": "Todo", "color": "GREEN"},
                    {"id": "doing", "name": "In progress", "color": "YELLOW"},
                    {"id": "done", "name": "Done", "color": "PURPLE"}]},
                {"id": "E", "name": "Estimate", "dataType": "NUMBER"},
                {"id": "D", "name": "Target", "dataType": "DATE"}]},
            "items": {"pageInfo": {"hasNextPage": false}, "nodes": [
                {"id": "I1", "content": {"__typename": "Issue", "number": 7, "title": "The window forgets its size",
                    "state": "OPEN", "url": "https://github.com/octo/demo/issues/7", "repository": {"nameWithOwner": "octo/demo"}},
                 "fieldValues": {"nodes": [{}, {"optionId": "todo", "field": {"id": "S"}},
                    {"number": 3.0, "field": {"id": "E"}}, {"date": "2027-01-15", "field": {"id": "D"}}]}},
                {"id": "I2", "content": {"__typename": "PullRequest", "number": 9, "title": "Faster start",
                    "state": "MERGED", "url": "https://github.com/octo/demo/pull/9", "repository": {"nameWithOwner": "octo/demo"}},
                 "fieldValues": {"nodes": [{"optionId": "done", "field": {"id": "S"}}]}},
                {"id": "I3", "content": {"__typename": "DraftIssue", "title": "Write the guide"},
                 "fieldValues": {"nodes": []}},
                {"id": "I4", "isArchived": true, "content": {"__typename": "DraftIssue", "title": "Old"}}]}}}})));
        s.graphql.push((
            "issueOrPullRequest".into(),
            json!({"data": {"repository": {"issueOrPullRequest": {"id": "N7"}}}}),
        ));
        for mutation in [
            "updateProjectV2ItemFieldValue",
            "clearProjectV2ItemFieldValue",
            "addProjectV2ItemById",
            "addProjectV2DraftIssue",
            "deleteProjectV2Item",
        ] {
            s.graphql.push((mutation.into(), json!({"data": {}})));
        }
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let c = &f.client;
    let board = c.board("B1").unwrap();
    assert_eq!(board.fields.len(), 3);
    assert_eq!(board.cards.len(), 3);
    assert_eq!(board.cards[0].values["E"], CardValue::Number(3.0));
    assert_eq!(board.cards[1].kind, CardKind::Pull);
    assert!(board.cards[1].closed);
    let done = CardValue::Choice("done".into());
    c.set_card_value("B1", "I1", "S", Some(&done)).unwrap();
    c.set_card_value("B1", "I1", "S", None).unwrap();
    let wrong = CardValue::Date("soon".into());
    assert!(c.set_card_value("B1", "I1", "D", Some(&wrong)).is_err());
    c.add_card("B1", "octo", "repo-1", 7).unwrap();
    c.add_draft("B1", "Later").unwrap();
    assert!(c.add_draft("B1", " ").is_err());
    c.remove_card("B1", "I3", false).unwrap();
    let sent = gh.with(|s| {
        s.writes
            .iter()
            .map(|w| w.2["variables"]["input"].clone())
            .collect::<Vec<_>>()
    });
    assert!(sent.iter().any(|i| i["value"]["singleSelectOptionId"] == "done"));
    assert!(sent.iter().any(|i| i["contentId"] == "N7"));
}

#[test]
fn the_pull_requests_followed_are_read_at_once() {
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        let pull = |number: u64| {
            json!({"number": number, "title": "Faster start",
                "repository": {"nameWithOwner": "octo/repo-1"},
                "reviews": {"nodes": [{"id": "R1", "state": "APPROVED", "author": {"login": "ana"}}]},
                "comments": {"nodes": []},
                "commits": {"nodes": [{"commit": {"oid": "abc", "statusCheckRollup": {"state": "ERROR"}}}]}})
        };
        s.graphql.push((
            "statusCheckRollup".into(),
            json!({"data": {"own": {"nodes": [pull(1)]}, "assigned": {"nodes": [pull(1), {}]},
                "review": {"nodes": [pull(2)]}}}),
        ));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let list = f.client.watched_pulls().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list[0].own && !list[0].to_review && list[1].to_review);
    assert_eq!(list[0].checks, Some(CheckState::Failure));
    assert_eq!(list[0].review.as_ref().unwrap().author, "ana");
}

#[test]
fn several_repositories_are_read_in_one_request() {
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.graphql.push((
            "viewerPermission".into(),
            json!({"data": {"r0": {"nameWithOwner": "octo/renamed", "visibility": "PRIVATE",
                "isPrivate": true, "stargazerCount": 3, "viewerPermission": "WRITE",
                "issues": {"totalCount": 2}, "pullRequests": {"totalCount": 1},
                "defaultBranchRef": {"name": "main"}, "ref": {"target": {"oid": "abc"}}}, "r1": null},
                "errors": [{"type": "NOT_FOUND", "message": "gone"}]}),
        ));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();
    let ask = |name: &str| Asked {
        owner: "octo".into(),
        name: name.into(),
        branch: "main".into(),
    };
    let list = f
        .client
        .overview(Priority::Background, &[ask("old"), ask("gone")])
        .unwrap();
    assert_eq!(list.len(), 2);
    assert!(list[1].is_none());
    let seen = list[0].as_ref().unwrap();
    assert_eq!(seen.head.as_deref(), Some("abc"));
    assert_eq!(seen.repository.visibility(), "private");
    assert_eq!(seen.repository.open_issues, 3);
    assert!(seen.repository.permissions.push && !seen.repository.permissions.admin);
    let kept = f.db.read(|c| q::list_github_repository_cache(c).db()).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].renamed_to, "octo/renamed");
    assert!(
        f.client
            .overview(Priority::Background, &vec![ask("x"); MAX_OVERVIEW + 1])
            .is_err()
    );
}

#[test]
fn each_owner_is_read_with_its_account() {
    use serde_json::json;
    let gh = github(1);
    gh.with(|s| {
        s.others
            .insert("work-token".into(), json!({"id": 7, "login": "octo-work", "name": "Work"}));
        s.repos.push(fake::repository(9, "acme", "site"));
        s.repos.push(fake::repository(10, "octo-work", "notes"));
        s.graphql.push((
            "resolveReviewThread".into(),
            json!({"data": {"resolveReviewThread": {"thread": {"id": "T1"}}}}),
        ));
        s.graphql.push((
            "reviewThreads".into(),
            json!({"data": {"repository": {"pullRequest": {"id": "PR_acme", "reviewThreads": {"nodes": [{"id": "PRRT_acme"}]}}}}}),
        ));
    });
    let f = fixture(gh.url(), gh.url());
    let main = f.auth.login_with_token(fake::TOKEN).unwrap();
    let work = f.auth.login_with_token("work-token").unwrap();
    assert!(main.main && !work.main);
    let who = |f: &dyn Fn()| {
        gh.with(|s| s.asked.clear());
        f();
        gh.with(|s| s.asked.last().map_or_default(|(login, _)| login.clone()))
    };
    let read = |owner: &str, name: &str| {
        let (owner, name) = (owner.to_string(), name.to_string());
        who(&|| drop(f.client.repository(Priority::User, &owner, &name, true).unwrap()))
    };
    // An account reads its own repositories, the main one the others.
    assert_eq!(read("octo-work", "notes"), "octo-work");
    assert_eq!(read("acme", "site"), "octo");
    f.auth.choose("Acme", Some(&work.id)).unwrap();
    assert_eq!(read("acme", "site"), "octo-work");
    // Something named by its identifier is changed by the account that read it.
    f.client.review_state("acme", "site", 1).unwrap();
    assert_eq!(
        who(&|| f.client.set_thread_resolved("PRRT_acme", true).unwrap()),
        "octo-work"
    );
    f.auth.choose("acme/site", Some(&main.id)).unwrap();
    assert_eq!(read("acme", "site"), "octo");
    f.auth.choose("acme/site", None).unwrap();
    assert!(f.auth.choose("a/b/c", None).is_err());
    assert_eq!(
        f.auth.choose("acme", Some("99")).unwrap_err().code(),
        ErrorCode::NotFound
    );
    // The main account leaves: the other one takes its place.
    f.auth.remove(&main.id).unwrap();
    let left = f.auth.accounts().unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].main && left[0].login == "octo-work");
    assert_eq!(read("octo", "repo-1"), "octo-work");
    assert!(f.store.get("github:42").is_err());
    f.auth.remove(&work.id).unwrap();
    assert!(!f.auth.connected());
}

#[test]
fn what_was_read_is_given_again_without_asking() {
    use serde_json::json;

    let gh = github(2);
    gh.with(|s| {
        s.graphql.push((
            "hasDiscussionsEnabled".into(),
            json!({"data": {"repository": {"id": "R1", "hasDiscussionsEnabled": true}}}),
        ));
    });
    let f = fixture(gh.url(), gh.url());
    f.auth.login_with_token(fake::TOKEN).unwrap();

    // Never read: it says so, and nothing is sent.
    let sent = gh.paths().len();
    let (kept, seen) = f.client.kept();
    assert!(kept.user_repositories(true).is_err());
    assert!(!seen.is_whole());
    assert_eq!(gh.paths().len(), sent);

    f.client.user_repositories(true).unwrap();
    let asked = f.client.discussions("octo", "repo-1", None).unwrap();
    let (sent, writes) = (gh.paths().len(), gh.with(|s| s.writes.len()));

    // GitHub changed and cannot be reached: the last answer is still there.
    gh.with(|s| s.repos.clear());
    gh.fail("/", Failure::Status(503), None);
    let (kept, seen) = f.client.kept();
    assert_eq!(kept.user_repositories(true).unwrap().len(), 2);
    assert!(seen.is_whole() && seen.is_fresh());
    // An answer to GraphQL is always asked again after.
    assert_eq!(kept.discussions("octo", "repo-1", None).unwrap(), asked);
    assert!(seen.is_whole() && !seen.is_fresh());
    // Another category is another answer, and nothing can be written.
    assert!(kept.discussions("octo", "repo-1", Some("C1")).is_err());
    assert!(kept.create_discussion("R1", "C1", "New", "Text").is_err());
    assert_eq!(gh.paths().len(), sent);
    assert_eq!(gh.with(|s| s.writes.len()), writes);

    // Forgotten with the rest of the repository, and with the account.
    f.db.write(|tx| q::clear_github_cache_of(tx, "octo/repo-1").db())
        .unwrap();
    assert!(f.client.kept().0.discussions("octo", "repo-1", None).is_err());
    f.auth.logout().unwrap();
    assert!(f.client.kept().0.user_repositories(true).is_err());
}
