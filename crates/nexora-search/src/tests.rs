//! Tests of the index on a migrated database.

use std::time::SystemTime;

use super::*;

fn open() -> (Index, Arc<Db>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open(&dir.path().join("nexora.db")).unwrap());
    nexora_db::migrate::migrate(&db, &dir.path().join("backups"), SystemTime::now()).unwrap();
    (Index::new(db.clone()), db, dir)
}

fn exec(db: &Db, sql: &str) {
    db.write(|tx| tx.execute_batch(sql).db()).unwrap();
}

#[test]
fn typed_words_become_prefixes() {
    assert_eq!(query("ré  union"), Some("\"ré\"* \"union\"*".to_string()));
    assert_eq!(query("NOT \"a\" OR"), Some("\"NOT\"* \"a\"* \"OR\"*".to_string()));
    assert_eq!(query(" -* "), None);
}

#[test]
fn writes_keep_the_index_in_step() {
    let (index, db, _dir) = open();
    exec(
        &db,
        "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at) VALUES ('p', 'Atlas', 'C:/a', 'c:/a', 'manual', 1, 1);
         INSERT INTO notes (id, project_id, title, title_key, body, created_at, updated_at) VALUES ('n', 'p', 'Réunion client', 'réunion client', 'Préparer le déploiement', 1, 1);
         INSERT INTO tasks (id, title, status, sort_key, created_at, updated_at) VALUES ('t', 'Corriger le bug', 'todo', 'a', 1, 1);",
    );
    let found = index.search("reunion", &[], 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].kind, found[0].id.as_str(), found[0].project.as_str()),
        (Kind::Note, "n", "p")
    );
    let found = index.search("deplo", &[Kind::Note], 10).unwrap();
    assert!(found[0].excerpt.contains("\u{2}déploiement\u{3}"), "{found:?}");
    assert_eq!(index.search("atl", &[Kind::Project], 10).unwrap()[0].id, "p");
    assert_eq!(index.search("atl", &[Kind::Task], 10).unwrap(), Vec::new());
    // A tag added, then renamed.
    exec(
        &db,
        "INSERT INTO tags (id, name) VALUES ('g', 'urgent'); INSERT INTO task_tags VALUES ('t', 'g');",
    );
    assert_eq!(index.search("urgent", &[], 10).unwrap()[0].id, "t");
    exec(&db, "UPDATE tags SET name = 'critique' WHERE id = 'g';");
    assert_eq!(index.search("urgent", &[], 10).unwrap(), Vec::new());
    assert_eq!(index.search("critique", &[], 10).unwrap()[0].id, "t");
    // In the trash, then deleted.
    exec(&db, "UPDATE notes SET deleted_at = 5 WHERE id = 'n';");
    assert_eq!(index.search("reunion", &[], 10).unwrap(), Vec::new());
    exec(&db, "DELETE FROM tasks WHERE id = 't';");
    assert_eq!(index.search("corriger", &[], 10).unwrap(), Vec::new());
}

#[test]
fn the_title_ranks_first_and_a_rebuild_keeps_everything() {
    let (index, db, _dir) = open();
    exec(
        &db,
        "INSERT INTO tasks (id, title, description, status, sort_key, created_at, updated_at) VALUES ('a', 'Autre', 'parle de cache', 'todo', 'a', 1, 1);
         INSERT INTO tasks (id, title, status, sort_key, created_at, updated_at) VALUES ('b', 'Cache des icônes', 'todo', 'b', 1, 1);",
    );
    let ids: Vec<_> = index
        .search("cache", &[], 10)
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect();
    assert_eq!(ids, ["b", "a"]);
    index.rebuild().unwrap();
    assert_eq!(index.search("icones", &[], 10).unwrap().len(), 1);
}

#[test]
fn a_page_is_limited_by_kind_project_and_date() {
    let (index, db, _dir) = open();
    exec(
        &db,
        "INSERT INTO projects (id, name, path, path_key, source, created_at, updated_at) VALUES ('p', 'Cache', 'C:/a', 'c:/a', 'manual', 1, 1);
         INSERT INTO tasks (id, project_id, title, status, sort_key, created_at, updated_at) VALUES ('old', 'p', 'Cache un', 'todo', 'a', 1, 10);
         INSERT INTO tasks (id, project_id, title, status, sort_key, created_at, updated_at) VALUES ('new', 'p', 'Cache deux', 'todo', 'b', 1, 90);
         INSERT INTO tasks (id, title, description, status, sort_key, created_at, updated_at) VALUES ('alone', 'Autre', 'du cache', 'todo', 'c', 1, 50);",
    );
    let page = |kind, project, since, limit| -> Vec<(String, i64)> {
        let filter = Filter {
            kind,
            project,
            since,
            limit,
        };
        let found = index.page("cache", &filter).unwrap();
        let mut ids: Vec<_> = found.into_iter().map(|(f, at)| (f.id, at)).collect();
        ids.sort();
        ids
    };
    let s = String::from;
    assert_eq!(
        page(Kind::Task, "", 0, 10),
        [(s("alone"), 50), (s("new"), 90), (s("old"), 10)]
    );
    assert_eq!(page(Kind::Task, "p", 50, 10), [(s("new"), 90)]);
    assert_eq!(page(Kind::Task, "", 0, 2).len(), 2);
    assert_eq!(page(Kind::Project, "", 0, 10), [(s("p"), 0)]);
    assert_eq!(page(Kind::Note, "", 0, 10), []);
    let none = Filter {
        kind: Kind::Task,
        project: "",
        since: 0,
        limit: 5,
    };
    assert_eq!(index.page("-", &none).unwrap(), []);
}
