//! The client and the account against the simulated GitHub.

use std::time::Duration;

use nexora_core::ErrorCode;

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
    assert_eq!(f.client.rate().remaining, i64::from(left));
    assert_eq!(f.client.rate().limit, 5000);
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
    assert_eq!(f.client.rate().remaining, 0);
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
