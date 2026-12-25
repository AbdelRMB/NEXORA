//! Tests of the wikis, with the installed git.

use std::path::Path;

use nexora_core::ErrorCode;

use crate::testgit::{Repo, never, real_git};
use crate::{WikiEdit, WikiOutcome, WikiPage, wiki_page_named, wiki_url};

fn edit(before: Option<(&str, &str)>, title: &str, text: &str) -> WikiEdit {
    WikiEdit {
        before: before.map(|(p, t)| (p.to_string(), t.to_string())),
        title: title.to_string(),
        text: text.to_string(),
        message: "Change".to_string(),
    }
}

#[test]
fn the_wiki_is_next_to_its_repository() {
    for (url, wiki) in [
        ("https://github.com/o/r.git", "https://github.com/o/r.wiki.git"),
        ("https://github.com/o/r/", "https://github.com/o/r.wiki.git"),
        ("git@github.com:o/r.git", "git@github.com:o/r.wiki.git"),
    ] {
        assert_eq!(wiki_url(url), wiki);
    }
}

#[test]
fn a_link_finds_its_page_however_it_is_written() {
    let page = |path: &str, title: &str| WikiPage {
        path: path.into(),
        title: title.into(),
        markdown: true,
    };
    let pages = [
        page("Home.md", "Home"),
        page("docs/First-Steps.md", "First Steps"),
    ];
    for target in [
        "First Steps",
        "first-steps",
        "First-Steps.md",
        "docs/First-Steps#install",
    ] {
        assert_eq!(wiki_page_named(&pages, target), Some(&pages[1]), "{target}");
    }
    assert_eq!(wiki_page_named(&pages, "Other"), None);
}

/// The wiki of GitHub (a bare repository), and what someone else writes in.
fn remote() -> (tempfile::TempDir, String, Repo) {
    let temp = tempfile::tempdir().unwrap();
    let bare = temp.path().join("demo.wiki.git").display().to_string();
    let other = Repo::new();
    other.commit(
        "pages",
        &[
            ("Home.md", "# Hello\n"),
            ("_Sidebar.md", "links\n"),
            ("docs/Install-it.rst", "Install\n"),
            ("image.png", "x"),
        ],
    );
    other.git(&["clone", "-q", "--bare", &other.dir, &bare]);
    other.git(&["remote", "add", "origin", &bare]);
    other.git(&["fetch", "-q", "origin"]);
    other.git(&["branch", "-q", "--set-upstream-to=origin/main"]);
    (temp, bare, other)
}

#[test]
fn a_page_is_read_written_renamed_and_deleted() {
    let Some(git) = real_git() else { return };
    let (temp, bare, other) = remote();
    let root = temp.path().join("wikis");
    let open = || {
        git.open_wiki_checked(&bare, &root, ("o", "demo"), &never())
            .unwrap()
    };
    let (path, _) = open();
    let dir = path.display().to_string();
    let titles = || {
        git.wiki_pages(&path)
            .into_iter()
            .map(|p| p.title)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(), ["Home", "Install it", "_Sidebar"]);
    assert_eq!(git.wiki_text(&dir, "Home.md").unwrap().text, "# Hello\n");
    assert!(git.wiki_text(&dir, "../../demo.wiki.git/HEAD").is_err());

    let save = |e: &WikiEdit| git.save_wiki_page(&dir, e, &never());
    let new = save(&edit(None, "First steps", "One\n")).unwrap();
    assert_eq!(new, WikiOutcome::Done("First-steps.md".into()));
    other.git(&["pull", "-q"]);
    assert!(Path::new(&other.dir).join("First-steps.md").is_file());

    // The title of another page, however it is written.
    let taken = save(&edit(None, "first-Steps", "Two\n")).unwrap_err();
    assert_eq!(taken.code(), ErrorCode::Conflict);
    for bad in ["", "a/b", "..", ".git", "a:b"] {
        let e = save(&edit(None, bad, "x")).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidArgument, "{bad}");
    }

    // Renamed, its folder and its language kept.
    let moved = save(&edit(
        Some(("docs/Install-it.rst", "Install\n")),
        "Setup",
        "Set up\n",
    ))
    .unwrap();
    assert_eq!(moved, WikiOutcome::Done("docs/Setup.rst".into()));
    // The same text again is not an error.
    let again = save(&edit(Some(("docs/Setup.rst", "Set up\n")), "Setup", "Set up\n")).unwrap();
    assert_eq!(again, WikiOutcome::Done("docs/Setup.rst".into()));

    // Someone else changed the page meanwhile.
    other.git(&["pull", "-q"]);
    other.commit("theirs", &[("Home.md", "Theirs\n")]);
    other.git(&["push", "-q", "origin", "main"]);
    let mine = save(&edit(Some(("Home.md", "# Hello\n")), "Home", "Mine\n")).unwrap();
    assert_eq!(mine, WikiOutcome::Changed(Some("Theirs\n".into())));

    let gone = git.delete_wiki_page(&dir, ("First-steps.md", "One\n"), "Delete", &never());
    assert_eq!(gone.unwrap(), WikiOutcome::Done("First-steps.md".into()));
    assert_eq!(titles(), ["Home", "Setup", "_Sidebar"]);
    let again = git.delete_wiki_page(&dir, ("First-steps.md", "One\n"), "Delete", &never());
    assert_eq!(again.unwrap(), WikiOutcome::Changed(None));
}

#[test]
fn a_change_that_cannot_be_sent_leaves_no_trace() {
    let Some(git) = real_git() else { return };
    let (temp, bare, _other) = remote();
    let root = temp.path().join("wikis");
    let (path, _) = git
        .open_wiki_checked(&bare, &root, ("o", "demo"), &never())
        .unwrap();
    let dir = path.display().to_string();
    // GitHub refuses the push.
    let hook = Path::new(&bare).join("hooks/pre-receive");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    let e = git.save_wiki_page(&dir, &edit(None, "New", "x\n"), &never());
    assert!(e.is_err());
    assert_eq!(git.wiki_pages(&path).len(), 3);

    // Unreachable: the copy is still read, with the reason.
    std::fs::rename(&bare, temp.path().join("away")).unwrap();
    let (_, stale) = git
        .open_wiki_checked(&bare, &root, ("o", "demo"), &never())
        .unwrap();
    assert!(stale.is_some());
    assert!(
        git.open_wiki_checked(&bare, &root, ("o", "never"), &never())
            .is_err()
    );
}
