//! Tests of the catalogue on a migrated database.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use nexora_core::{ErrorCode, FakeClock};
use nexora_db::Db;

use crate::model::{Filter, GitState, Source, Status};
use crate::repository::{ActivityKind, Metadata, NewProject, Repository};

struct Fixture {
    repo: Repository,
    db: Arc<Db>,
    clock: Arc<FakeClock>,
    dir: tempfile::TempDir,
}

fn open() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    let clock = Arc::new(FakeClock::new(
        SystemTime::UNIX_EPOCH + Duration::from_hours(500_000),
    ));
    let repo = Repository::new(db.clone(), clock.clone());
    Fixture { repo, db, clock, dir }
}

impl Fixture {
    /// A project in a new folder named `name`.
    fn add(&self, name: &str) -> String {
        let path = self.dir.path().join("src").join(name);
        std::fs::create_dir_all(&path).unwrap();
        self.repo
            .create(&NewProject {
                path: path.display().to_string(),
                name: String::new(),
                source: Source::Discovered,
                is_git: false,
            })
            .unwrap()
            .id
    }

    fn sql(&self, query: &str, params: &[&dyn rusqlite::ToSql]) {
        self.db
            .write(|tx| tx.execute(query, params).map_err(nexora_db::err))
            .unwrap();
    }

    fn ids(&self, filter: Filter) -> Vec<String> {
        let mut names: Vec<String> = self
            .repo
            .list(filter)
            .unwrap()
            .items
            .into_iter()
            .map(|p| p.name)
            .collect();
        names.sort();
        names
    }
}

#[test]
fn a_folder_is_added_once_and_read_back() {
    let f = open();
    let id = f.add("alpha");
    let project = f.repo.get(&id).unwrap();
    assert_eq!(project.name, "alpha");
    assert_eq!(project.title(), "alpha");
    assert_eq!(project.status, Status::Active);
    assert_eq!(project.source, Source::Discovered);
    assert!(project.git.is_none());
    let again = f.repo.create(&NewProject {
        path: project.path.clone(),
        name: "other".into(),
        source: Source::Manual,
        is_git: false,
    });
    assert_eq!(again.unwrap_err().code(), ErrorCode::Conflict);
    let missing = f.repo.create(&NewProject {
        path: f.dir.path().join("nothing").display().to_string(),
        name: String::new(),
        source: Source::Manual,
        is_git: false,
    });
    assert_eq!(missing.unwrap_err().code(), ErrorCode::PathNotFound);
    assert_eq!(f.repo.get("unknown").unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn lists_filter_by_text_status_favorite_and_tag() {
    let f = open();
    let alpha = f.add("alpha");
    let beta = f.add("beta");
    let gamma = f.add("gamma");
    let delta = f.add("delta");
    f.repo.set_favorite(&beta, true).unwrap();
    f.repo.set_status(&gamma, Status::Archived).unwrap();
    f.sql("UPDATE projects SET status = 'missing' WHERE id = ?", &[&delta]);
    let work = f.repo.create_tag("Work", "#AABBCC").unwrap();
    f.repo
        .tag_projects(std::slice::from_ref(&alpha), &work.id, true)
        .unwrap();

    // Favorites first, then by name; archived projects are not listed.
    let page = f.repo.list(Filter::default()).unwrap();
    let names: Vec<_> = page.items.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["beta", "alpha", "delta"]);
    assert_eq!(page.total, 3);
    assert_eq!(
        f.ids(Filter {
            text: "ALP".into(),
            ..Filter::default()
        }),
        ["alpha"]
    );
    assert_eq!(
        f.ids(Filter {
            text: "work".into(),
            ..Filter::default()
        }),
        ["alpha"]
    );
    assert_eq!(
        f.ids(Filter {
            favorites_only: true,
            ..Filter::default()
        }),
        ["beta"]
    );
    assert_eq!(
        f.ids(Filter {
            tags: vec![work.id.clone()],
            ..Filter::default()
        }),
        ["alpha"]
    );
    assert_eq!(
        f.ids(Filter {
            statuses: vec![Status::Archived],
            ..Filter::default()
        }),
        ["gamma"]
    );
    assert_eq!(
        f.ids(Filter {
            all_statuses: true,
            ..Filter::default()
        })
        .len(),
        4
    );
    let tagged = f.repo.get(&alpha).unwrap();
    assert_eq!(tagged.tags[0].name, "Work");
    assert_eq!(tagged.tags[0].color, "#aabbcc");
}

#[test]
fn lists_filter_on_the_git_state_and_github() {
    let f = open();
    let clean = f.add("clean");
    let dirty = f.add("dirty");
    let ahead = f.add("ahead");
    f.add("plain");
    for (id, staged, ahead_by) in [(&clean, 0, 0), (&dirty, 2, 0), (&ahead, 0, 3)] {
        let repo_id = format!("r-{id}");
        f.sql(
            "INSERT INTO git_repositories (id, project_id, kind, git_dir, ahead, behind, staged_count, \
             status_checked_at, head_branch) VALUES (?1, ?2, 'repository', '.git', ?3, 0, ?4, 1, 'main')",
            &[&repo_id, id, &ahead_by, &staged],
        );
    }
    let remote_repo = format!("r-{ahead}");
    f.sql(
        "INSERT INTO git_remotes (id, repository_id, name, fetch_url, provider, host, owner, repo_name, \
         repo_key, is_primary) VALUES ('m1', ?1, 'origin', 'https://github.com/o/ahead.git', 'github', \
         'github.com', 'o', 'ahead', 'github.com/o/ahead', 1)",
        &[&remote_repo],
    );
    let only = |states: Vec<GitState>| {
        f.ids(Filter {
            git_states: states,
            ..Filter::default()
        })
    };
    assert_eq!(only(vec![GitState::Modified]), ["dirty"]);
    assert_eq!(only(vec![GitState::Ahead]), ["ahead"]);
    assert_eq!(only(vec![GitState::Clean]), ["ahead", "clean"]);
    assert_eq!(
        f.ids(Filter {
            github: Some(true),
            ..Filter::default()
        }),
        ["ahead"]
    );
    assert_eq!(
        f.ids(Filter {
            github: Some(false),
            ..Filter::default()
        })
        .len(),
        3
    );
    let project = f.repo.get(&ahead).unwrap();
    let git = project.git.unwrap();
    assert_eq!(
        (git.branch.as_str(), git.ahead, git.has_ahead_behind),
        ("main", 3, true)
    );
    let remote = project.remote.unwrap();
    assert!(remote.is_github());
    assert_eq!(remote.clones, 1);
}

#[test]
fn pages_count_every_match() {
    let f = open();
    for i in 0..5 {
        f.add(&format!("p{i}"));
    }
    let page = f
        .repo
        .list(Filter {
            limit: 2,
            offset: 2,
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.total, 5);
    assert!(page.has_more());
    let past = f
        .repo
        .list(Filter {
            limit: 2,
            offset: 10,
            ..Filter::default()
        })
        .unwrap();
    assert_eq!(past.items.len(), 0);
    assert_eq!(past.total, 5);
    let too_big = f.repo.list(Filter {
        limit: 5000,
        ..Filter::default()
    });
    assert_eq!(too_big.unwrap_err().code(), ErrorCode::InvalidArgument);
}

#[test]
fn metadata_is_validated_and_saved() {
    let f = open();
    let id = f.add("alpha");
    let metadata = Metadata {
        display_name: "  Alpha app ".into(),
        color: "#FF0000".into(),
        ..Metadata::default()
    };
    f.repo.update(&id, &metadata).unwrap();
    let project = f.repo.get(&id).unwrap();
    assert_eq!(project.title(), "Alpha app");
    assert_eq!(project.color, "#ff0000");
    let bad = Metadata {
        color: "red".into(),
        ..Metadata::default()
    };
    assert_eq!(
        f.repo.update(&id, &bad).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        f.repo.update("unknown", &Metadata::default()).unwrap_err().code(),
        ErrorCode::NotFound
    );
}

#[test]
fn only_the_user_statuses_can_be_set_and_removal_keeps_the_folder() {
    let f = open();
    let id = f.add("alpha");
    assert_eq!(
        f.repo.set_status(&id, Status::Missing).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    f.repo.set_status(&id, Status::Hidden).unwrap();
    assert_eq!(f.repo.get(&id).unwrap().status, Status::Hidden);
    let path = f.repo.get(&id).unwrap().path;
    f.repo.remove(&id).unwrap();
    assert_eq!(f.repo.get(&id).unwrap_err().code(), ErrorCode::NotFound);
    assert!(std::path::Path::new(&path).is_dir());
    assert_eq!(f.repo.remove(&id).unwrap_err().code(), ErrorCode::NotFound);
}

#[test]
fn tags_are_renamed_merged_and_counted() {
    let f = open();
    let a = f.add("a");
    let b = f.add("b");
    let work = f.repo.create_tag("  work   stuff ", "").unwrap();
    assert_eq!(work.name, "work stuff");
    assert_eq!(f.repo.create_tag("WORK STUFF", "").unwrap().id, work.id);
    let perso = f.repo.create_tag("perso", "#123456").unwrap();
    f.repo
        .tag_projects(&[a.clone(), b.clone()], &work.id, true)
        .unwrap();
    f.repo
        .tag_projects(std::slice::from_ref(&b), &perso.id, true)
        .unwrap();
    assert_eq!(
        f.repo.update_tag(&perso.id, "work stuff", "").unwrap_err().code(),
        ErrorCode::TagNameTaken
    );
    f.repo.update_tag(&perso.id, "home", "#654321").unwrap();
    f.repo.merge_tags(&perso.id, &work.id).unwrap();
    let tags = f.repo.list_tags().unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].projects, 2);
    f.repo.tag_projects(&[a], &work.id, false).unwrap();
    assert_eq!(f.repo.list_tags().unwrap()[0].projects, 1);
    assert_eq!(
        f.repo.tag_projects(&[], &work.id, true).unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    f.repo.delete_tag(&work.id).unwrap();
    assert_eq!(f.repo.list_tags().unwrap().len(), 0);
}

#[test]
fn activity_is_recorded_and_purged() {
    let f = open();
    let id = f.add("alpha");
    let params = BTreeMap::from([("editor".to_string(), "code".to_string())]);
    f.repo.mark_opened(&id).unwrap();
    f.repo
        .record_activity(&id, ActivityKind::Opened, &params)
        .unwrap();
    assert!(f.repo.get(&id).unwrap().last_opened_at > 0);
    f.clock.advance(Duration::from_secs(1));
    f.repo
        .record_activity(&id, ActivityKind::Terminal, &BTreeMap::new())
        .unwrap();
    let events = f.repo.list_activity(&id, 0).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "terminal");
    assert_eq!(events[1].params.get("editor").map(String::as_str), Some("code"));
    f.clock
        .advance(crate::repository::ACTIVITY_RETENTION + Duration::from_secs(1));
    assert_eq!(f.repo.purge_activity().unwrap(), 2);
    assert_eq!(f.repo.list_activity(&id, 10).unwrap().len(), 0);
}
