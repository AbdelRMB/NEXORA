//! Two copies of NEXORA that share a folder.

use std::path::Path;

use nexora_core::ErrorCode;
use nexora_notes::{Change, NewNote};
use nexora_platform::paths::AppPaths;
use nexora_settings::definitions;
use nexora_sync::Role;

use super::Shared;
use crate::startup::Services;

fn start(root: &Path) -> Services {
    let root = root.display().to_string();
    let getenv = |key: &str| (key == "NEXORA_DATA_DIR").then(|| root.clone());
    crate::startup::start(AppPaths::resolve(getenv).unwrap()).unwrap()
}

/// A repository of `owner/name` in `root`.
fn repository(root: &Path, owner: &str, name: &str) -> String {
    let dir = root.join(name);
    std::fs::create_dir_all(dir.join(".git").join("objects")).unwrap();
    std::fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
    let config = format!("[remote \"origin\"]\n\turl = https://github.com/{owner}/{name}.git\n");
    std::fs::write(dir.join(".git").join("config"), config).unwrap();
    dir.display().to_string()
}

fn sync(s: &Services) {
    s.sync.sync_all().unwrap();
    for (space, outcome) in s.sync.list().unwrap() {
        let outcome = outcome.unwrap();
        let done = outcome.as_ref().as_ref().unwrap();
        assert_eq!(done.refused, 0, "{}", space.name);
    }
}

struct Two {
    here: Services,
    there: Services,
    dir: tempfile::TempDir,
}

/// Two copies in the same space.
fn two(role: Role) -> Two {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("shared");
    std::fs::create_dir(&folder).unwrap();
    let folder = folder.display().to_string();
    let here = start(&dir.path().join("here"));
    let there = start(&dir.path().join("there"));
    let space = here.sync.join(role, "Shared", &folder, "").unwrap();
    let key = here.sync.key(&space.id).unwrap();
    there.sync.join(role, "Shared", &folder, key.reveal()).unwrap();
    Two { here, there, dir }
}

fn note(s: &Services, title: &str, project: Option<String>) -> String {
    s.notes
        .create(&NewNote {
            title: title.into(),
            body: "Text".into(),
            project_id: project,
            ..NewNote::default()
        })
        .unwrap()
}

#[test]
fn a_note_and_the_settings_follow_the_user() {
    let Two { here, there, dir } = two(Role::Mine);
    let theme = |s: &Services| s.settings.string(definitions::THEME);
    here.settings
        .set(&[
            (definitions::THEME, serde_json::json!("light")),
            (definitions::GIT_PATH, serde_json::json!("C:\\git.exe")),
        ])
        .unwrap();
    let path = repository(&dir.path().join("a"), "octo", "demo");
    let project = here.projects.add_folder(&path).unwrap();
    let id = note(&here, "Plan", Some(project.clone()));
    sync(&here);
    sync(&there);
    assert_eq!(theme(&there), "light");
    // A path stays on its computer.
    assert_eq!(there.settings.string(definitions::GIT_PATH), "");
    // The project is not there: the note waits for it, and says so to no one.
    assert_eq!(there.notes.get(&id).unwrap().project_id, None);
    sync(&there);
    sync(&here);
    assert_eq!(here.notes.get(&id).unwrap().project_id, Some(project));
    // It comes, under another folder name.
    let other = repository(&dir.path().join("b"), "Octo", "demo");
    let project = there.projects.add_folder(&other).unwrap();
    sync(&there);
    assert_eq!(there.notes.get(&id).unwrap().project_id, Some(project));

    // Out of its project there: out of it here.
    there
        .notes
        .update(std::slice::from_ref(&id), &[Change::Project(None)])
        .unwrap();
    there.settings.reset(&[definitions::THEME]).unwrap();
    sync(&there);
    sync(&here);
    assert_eq!(here.notes.get(&id).unwrap().project_id, None);
    assert_eq!(theme(&here), theme(&there));
}

#[test]
fn a_team_gets_what_is_shared_with_it_only() {
    let Two { here, there, .. } = two(Role::Team);
    let (shown, own) = (note(&here, "For all", None), note(&here, "Mine", None));
    let teams = here.sync.teams(Shared::Note, &shown).unwrap();
    assert!(!teams[0].1);
    here.sync
        .share(&teams[0].0.id, Shared::Note, &shown, true)
        .unwrap();
    assert!(here.sync.teams(Shared::Note, &shown).unwrap()[0].1);
    sync(&there);
    assert_eq!(there.notes.get(&shown).unwrap().body, "Text");
    assert_eq!(there.notes.get(&own).unwrap_err().code(), ErrorCode::NotFound);
    // Changed there, filed in their own way here.
    here.notes
        .update(std::slice::from_ref(&shown), &[Change::Favorite(true)])
        .unwrap();
    there.notes.save_over(&shown, "For all", "New").unwrap();
    sync(&there);
    sync(&here);
    let mine = here.notes.get(&shown).unwrap();
    assert_eq!((mine.body.as_str(), mine.favorite), ("New", true));
    assert!(!there.notes.get(&shown).unwrap().favorite);
    // No longer shared: each keeps theirs.
    here.sync
        .share(&teams[0].0.id, Shared::Note, &shown, false)
        .unwrap();
    sync(&there);
    assert!(!there.sync.teams(Shared::Note, &shown).unwrap()[0].1);
    assert_eq!(there.notes.get(&shown).unwrap().body, "New");
}

#[test]
fn a_workspace_keeps_the_projects_that_are_elsewhere() {
    let Two { here, there, dir } = two(Role::Team);
    let project = |s: &Services, root: &str, name: &str| {
        s.projects
            .add_folder(&repository(&dir.path().join(root), "octo", name))
            .unwrap()
    };
    let (one, two) = (project(&here, "a", "one"), project(&here, "a", "two"));
    let id = here.workspaces.create("Client").unwrap();
    here.workspaces
        .set_projects(&id, &[one.clone(), two.clone()], true)
        .unwrap();
    let team = here.sync.teams(Shared::Workspace, &id).unwrap().remove(0).0;
    here.sync.share(&team.id, Shared::Workspace, &id, true).unwrap();
    let there_one = project(&there, "b", "one");
    sync(&there);
    let got = there.workspaces.get(&id).unwrap();
    assert_eq!(
        (got.name.as_str(), &got.projects),
        ("Client", &vec![there_one.clone()])
    );
    sync(&here);
    assert_eq!(here.workspaces.get(&id).unwrap().projects.len(), 2);
    // Removed there while the other is still missing: only this one goes.
    there.workspaces.set_projects(&id, &[there_one], false).unwrap();
    sync(&there);
    sync(&here);
    assert_eq!(here.workspaces.get(&id).unwrap().projects, [two]);
    let there_two = project(&there, "b", "two");
    sync(&there);
    assert_eq!(there.workspaces.get(&id).unwrap().projects, [there_two]);
}
