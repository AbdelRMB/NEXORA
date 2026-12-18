//! Tests of the configuration and remote URL parsers.

use proptest::prelude::*;

use crate::config::{self, Head};
use crate::remote_url::{self, Provider};

const SAMPLE: &str = "\u{feff}# comment\n\
[core]\n\
\trepositoryformatversion = 0\n\
\tbare = false ; trailing comment\n\
\tFileMode\n\
[remote \"origin\"]\n\
\turl = git@github.com:Owner/Repo.git\n\
\tfetch = +refs/heads/*:refs/remotes/origin/*\n\
[Remote \"Up Stream\"]\n\
\turl = \"https://example.com/a b\"   # quoted with a space\n\
[branch \"main\"]\n\
\tremote = origin\n\
\tmerge = refs/heads/main\n\
[url \"https://github.com/\"]\n\
\tinsteadOf = gh:\n\
[remote \"short\"]\n\
\turl = gh:owner/short\n\
[remote \"empty\"]\n\
\tfetch = x\n\
[alias]\n\
\tlg = log \\\n  --oneline\n\
\tq = \"a\\\"b\\\\c\\td\"\n\
[section.Sub]\n\
\tkey = old style\n";

#[test]
fn a_configuration_is_parsed_like_git() {
    let c = config::parse(SAMPLE.as_bytes()).unwrap();
    for (section, sub, key, want) in [
        ("core", "", "bare", "false"),
        ("CORE", "", "filemode", "true"),
        ("remote", "Up Stream", "url", "https://example.com/a b"),
        ("alias", "", "lg", "log   --oneline"),
        ("alias", "", "q", "a\"b\\c\td"),
        ("section", "sub", "key", "old style"),
    ] {
        assert_eq!(c.get(section, sub, key), Some(want), "{section}.{sub}.{key}");
    }
    assert!(!c.is_bare());
    assert!(!c.has_includes());
    let remotes = c.remotes();
    let names: Vec<_> = remotes.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["origin", "Up Stream", "short"]);
    assert_eq!(remotes[2].urls, ["https://github.com/owner/short"]);
    let branches = c.branches();
    assert_eq!(branches.len(), 1);
    assert_eq!(
        (branches[0].remote.as_str(), branches[0].merge.as_str()),
        ("origin", "refs/heads/main")
    );
}

#[test]
fn the_longest_rewrite_wins_and_push_rewrites_use_the_original_url() {
    let c = config::parse(
        b"[url \"https://a/\"]\n\tinsteadOf = x:\n[url \"https://b/\"]\n\tinsteadOf = x:long/\n\
[url \"ssh://push/\"]\n\tpushInsteadOf = https://a/\n[remote \"o\"]\n\turl = x:long/repo\n\turl = x:other\n",
    )
    .unwrap();
    let r = &c.remotes()[0];
    assert_eq!(r.urls, ["https://b/repo", "https://a/other"]);
    assert_eq!(r.push_urls.len(), 0);
}

#[test]
fn includes_and_bare_are_reported() {
    let c = config::parse(b"[core]\nbare = yes\n[includeIf \"gitdir:~/work/\"]\npath = ~/.work\n").unwrap();
    assert!(c.is_bare());
    assert!(c.has_includes());
}

#[test]
fn invalid_configurations_are_refused() {
    for src in [
        "key = value\n",
        "[core\n",
        "[remote \"o]\n",
        "[core]\nkey = \"open\n",
        "[core]\nkey = bad\\q\n",
        "[core]\n9key = 1\n",
        "[core]\nkey value\n",
        "[]\n",
        "[core]\n@\n",
    ] {
        assert!(config::parse(src.as_bytes()).is_err(), "{src:?}");
    }
}

#[test]
fn head_is_a_branch_or_a_commit() {
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let branch = |b: &str, r: &str| Head {
        branch: b.into(),
        reference: r.into(),
        ..Head::default()
    };
    assert_eq!(
        config::parse_head(b"ref: refs/heads/main\n"),
        Some(branch("main", "refs/heads/main"))
    );
    assert_eq!(
        config::parse_head(b"ref: refs/heads/feat/x"),
        Some(branch("feat/x", "refs/heads/feat/x"))
    );
    assert_eq!(
        config::parse_head(b"ref: refs/remotes/o/x"),
        Some(branch("", "refs/remotes/o/x"))
    );
    assert_eq!(
        config::parse_head(format!("{sha}\n").as_bytes()),
        Some(Head {
            commit: sha.into(),
            detached: true,
            ..Head::default()
        })
    );
    assert_eq!(config::parse_head(b"ref:"), None);
    assert_eq!(config::parse_head(b"garbage"), None);
    assert_eq!(config::parse_head(&sha.as_bytes()[..39]), None);
    assert_eq!(
        config::parse_git_file(b"gitdir: ../.git/modules/lib\n").as_deref(),
        Some("../.git/modules/lib")
    );
    assert_eq!(config::parse_git_file(b"nope"), None);
}

#[test]
#[allow(clippy::too_many_lines, reason = "one row per URL form")]
fn remote_urls_of_every_form_are_recognised() {
    use Provider::{Azure, Bitbucket, GitHub, GitLab, Local, Other};
    let with_password = format!("https://user{}pass@github.com/owner/repo", ':');
    // (input, provider, key, sanitized (empty: the input trimmed), on github.com)
    let cases: &[(&str, Provider, &str, &str, bool)] = &[
        (
            "https://github.com/Owner/Repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://github.com/owner/repo/",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://github.com/owner/repo.git/",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://www.github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://GitHub.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "http://github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "git://github.com/owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://user@github.com/owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "https://github.com/owner/repo.git",
            true,
        ),
        (
            "https://token123@github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "https://github.com/owner/repo",
            true,
        ),
        (
            &with_password,
            GitHub,
            "github.com/owner/repo",
            "https://github.com/owner/repo",
            true,
        ),
        (
            "https://github.com:443/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "git@github.com:owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "git@github.com:owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "anyone@github.com:owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "github.com:owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "ssh://git@github.com/owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "ssh://git@ssh.github.com:443/owner/repo.git",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "ssh://git:secret@github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "ssh://git@github.com/owner/repo",
            true,
        ),
        (
            "git+ssh://git@github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "ssh+git://git@github.com/owner/repo",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "  https://github.com/owner/repo  ",
            GitHub,
            "github.com/owner/repo",
            "",
            true,
        ),
        (
            "https://github.com/owner/repo.name.git",
            GitHub,
            "github.com/owner/repo.name",
            "",
            true,
        ),
        ("https://github.com/owner/repo/tree/main", GitHub, "", "", false),
        ("https://github.com/owner", GitHub, "", "", false),
        (
            "https://acme.ghe.com/team/app.git",
            GitHub,
            "acme.ghe.com/team/app",
            "",
            false,
        ),
        (
            "git@acme.ghe.com:team/app.git",
            GitHub,
            "acme.ghe.com/team/app",
            "",
            false,
        ),
        (
            "https://gitlab.com/group/sub/project.git",
            GitLab,
            "gitlab.com/group/sub/project",
            "",
            false,
        ),
        (
            "git@gitlab.com:group/project.git",
            GitLab,
            "gitlab.com/group/project",
            "",
            false,
        ),
        (
            "https://bitbucket.org/team/repo.git",
            Bitbucket,
            "bitbucket.org/team/repo",
            "",
            false,
        ),
        (
            "git@bitbucket.org:team/repo.git",
            Bitbucket,
            "bitbucket.org/team/repo",
            "",
            false,
        ),
        (
            "https://dev.azure.com/org/project/_git/repo",
            Azure,
            "dev.azure.com/org/project/repo",
            "",
            false,
        ),
        (
            "https://org@dev.azure.com/org/project/_git/repo",
            Azure,
            "dev.azure.com/org/project/repo",
            "https://dev.azure.com/org/project/_git/repo",
            false,
        ),
        (
            "git@ssh.dev.azure.com:v3/org/project/repo",
            Azure,
            "ssh.dev.azure.com/org/project/repo",
            "",
            false,
        ),
        (
            "https://org.visualstudio.com/project/_git/repo",
            Azure,
            "org.visualstudio.com/project/repo",
            "",
            false,
        ),
        (
            "https://git.example.com/team/repo.git",
            Other,
            "git.example.com/team/repo",
            "",
            false,
        ),
        (
            "ssh://git@192.168.1.10:2222/srv/repo.git",
            Other,
            "192.168.1.10/srv/repo",
            "",
            false,
        ),
        ("git@internal-host:repo.git", Other, "", "", false),
        ("/srv/git/repo.git", Local, "", "", false),
        ("../other", Local, "", "", false),
        ("C:\\repos\\app", Local, "", "", false),
        ("C:/repos/app", Local, "", "", false),
        ("\\\\server\\share\\repo", Local, "", "", false),
        ("file:///srv/repo", Local, "", "", false),
        ("repo", Local, "", "", false),
    ];
    for (input, provider, key, sanitized, github) in cases {
        let r = remote_url::parse(input).unwrap_or_else(|_| panic!("{input} refused"));
        assert_eq!(
            (r.provider, r.key().as_str(), r.is_github()),
            (*provider, *key, *github),
            "{input}"
        );
        let want = if sanitized.is_empty() {
            input.trim()
        } else {
            sanitized
        };
        assert_eq!(r.sanitized, want, "{input}");
    }
    let named = remote_url::parse("git@github.com:SomeOwner/SomeRepo.git").unwrap();
    assert_eq!(
        (named.owner.as_str(), named.name.as_str()),
        ("SomeOwner", "SomeRepo")
    );
    assert_eq!(named.key(), "github.com/someowner/somerepo");
}

#[test]
fn invalid_remote_urls_are_refused() {
    let long = format!("https://{}/x", "a".repeat(3000));
    for input in [
        "",
        "   ",
        "https://",
        "https:///owner/repo",
        "javascript://github.com/x",
        "https://github.com/owner/repo\0",
        "https://exa mple.com/repo",
        "git@:repo",
        "git@host:",
        "host/x:repo",
        "git@bad_host!:repo",
        long.as_str(),
    ] {
        assert!(remote_url::parse(input).is_err(), "{input:?}");
    }
}

proptest! {
    #[test]
    fn parsed_configurations_have_sections_and_keys(data in proptest::collection::vec(any::<u8>(), 0..400)) {
        if let Ok(c) = config::parse(&data) {
            for e in &c.entries {
                prop_assert!(!e.section.is_empty() && !e.key.is_empty());
            }
            let _ = c.remotes();
            let _ = c.branches();
        }
    }

    #[test]
    fn fuzz_any_remote_address_is_parsed_or_refused(raw in proptest::prop_oneof![
        any::<String>(),
        "(https?://|ssh://|git@|file://)?[a-z0-9@:._-]{0,20}(/[ -~]{0,20}){0,3}",
    ]) {
        if let Ok(r) = remote_url::parse(&raw) {
            prop_assert!(!r.is_github() || (!r.owner.is_empty() && !r.name.is_empty()));
        }
    }

    #[test]
    fn http_credentials_never_survive(user in "[a-z0-9_]{1,12}", pass in "[a-z0-9_]{0,12}", path in "[a-z/]{0,20}") {
        let raw = format!("https://{user}{sep}{pass}@github.com/{path}", sep = ':');
        if let Ok(r) = remote_url::parse(&raw) {
            prop_assert!(!r.sanitized.contains('@'));
            prop_assert!(!r.is_github() || (!r.owner.contains('/') && !r.name.is_empty()));
        }
    }
}
