//! The remotes when NEXORA works with the server of a company: apart, since
//! the server is chosen once for the whole process.

#![allow(clippy::unwrap_used, reason = "test")]

use nexora_core::github_host::{GitHubHost, choose, current};
use nexora_git::is_mine;
use nexora_git::remote_url::{Provider, parse};

#[test]
fn the_server_of_a_company_is_github_and_github_com_stays_recognised() {
    assert!(choose(GitHubHost::parse("git.example.com").unwrap()));
    assert!(!choose(GitHubHost::default()), "once");
    assert_eq!(current().name(), "git.example.com");
    for url in [
        "https://git.example.com/octo/app.git",
        "git@git.example.com:octo/app.git",
        "ssh://git@git.example.com/octo/app",
    ] {
        let remote = parse(url).unwrap();
        assert!(remote.is_github(), "{url}");
        assert_eq!(remote.key(), "git.example.com/octo/app");
    }
    assert_eq!(parse("https://github.com/o/r").unwrap().key(), "github.com/o/r");
    let other = parse("https://other.example.com/octo/app").unwrap();
    assert_eq!(other.provider, Provider::Other);

    let mine = |email: &str| is_mine(email, &[], &["octo".into()]);
    assert!(mine("7+octo@users.noreply.git.example.com"));
    assert!(mine("octo@users.noreply.github.com"));
    assert!(!mine("octo@users.noreply.other.example.com"));
}
