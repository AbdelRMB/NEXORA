//! Against real servers, one started by hand for each kind, with the user
//! `nexora` (password `secret`) who owns an empty database `shop`:
//! `NEXORA_TEST_POSTGRES=5433 NEXORA_TEST_MYSQL=3307 cargo test -p
//! nexora-databases --test servers -- --ignored`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failure stops it"
)]

use std::time::{Duration, Instant};

use nexora_core::ErrorCode;
use nexora_databases::{Draft, Kind, MAX_ROWS, run, tables};
use nexora_secrets::Secret;

fn draft(kind: Kind, variable: &str) -> Draft {
    Draft {
        name: "Test".into(),
        kind,
        host: "127.0.0.1".into(),
        port: std::env::var(variable)
            .expect("the port of a server")
            .parse()
            .unwrap(),
        database: "shop".into(),
        user: "nexora".into(),
        tls: false,
        writable: true,
    }
}

fn a_database_is_used(mut d: Draft, binary: &str, endless: &str, sleep: &str) {
    let password = Secret::new("secret");
    let ask = |d: &Draft, sql: &str| run(d, &password, sql);
    let code = |d: &Draft, sql: &str| ask(d, sql).unwrap_err().code();
    let _ = ask(&d, "DROP VIEW named");
    let _ = ask(&d, "DROP TABLE users");
    ask(
        &d,
        &format!("CREATE TABLE users (id INTEGER PRIMARY KEY, name VARCHAR(20), born DATE, photo {binary})"),
    )
    .unwrap();
    let added = ask(
        &d,
        "INSERT INTO users (id, name, born) VALUES (1, 'Zoé', '2001-02-03'), (2, NULL, NULL)",
    );
    assert_eq!(added.unwrap().changed, 2);
    ask(&d, "CREATE VIEW named AS SELECT name FROM users").unwrap();

    d.writable = false;
    let list = tables(&d, &password).unwrap();
    let names: Vec<_> = list.iter().map(|t| (t.name.as_str(), t.view)).collect();
    assert_eq!(names, [("named", true), ("users", false)]);
    let users = &list[1];
    assert!(users.columns[0].key && !users.columns[1].key);
    assert_eq!(users.columns.len(), 4);
    let rows = ask(&d, &users.select(d.kind)).unwrap();
    assert_eq!(rows.columns, ["id", "name", "born", "photo"]);
    let one = ["1", "Zoé", "2001-02-03"].map(|v| Some(v.to_string()));
    assert_eq!(rows.rows[0][..3], one);
    assert_eq!(rows.rows[1][1..], [None, None, None]);

    // Only reads, one statement at a time.
    assert_eq!(code(&d, "DELETE FROM users"), ErrorCode::DatabaseReadOnly);
    assert_eq!(code(&d, "DROP TABLE users"), ErrorCode::DatabaseReadOnly);
    assert_eq!(code(&d, "COMMIT; DELETE FROM users"), ErrorCode::DatabaseRefused);
    let undone = "SET SESSION TRANSACTION READ WRITE; DELETE FROM users";
    assert_eq!(code(&d, undone), ErrorCode::DatabaseRefused);
    assert_eq!(code(&d, "SELEC 1"), ErrorCode::DatabaseRefused);
    assert_eq!(ask(&d, "SELECT * FROM users").unwrap().rows.len(), 2);

    let before = Instant::now();
    let long = ask(&d, endless).unwrap();
    assert!(long.more && long.rows.len() == MAX_ROWS);
    assert!(before.elapsed() < Duration::from_secs(20));
    assert_eq!(code(&d, sleep), ErrorCode::Timeout);

    let wrong = run(&d, &Secret::new("no"), "SELECT 1").unwrap_err();
    assert_eq!(wrong.code(), ErrorCode::DatabasePassword);
    let none = run(&d, &Secret::new(""), "SELECT 1").unwrap_err();
    assert_eq!(none.code(), ErrorCode::DatabasePassword);
    // These servers have no certificate.
    d.tls = true;
    assert_eq!(code(&d, "SELECT 1"), ErrorCode::DatabaseUnavailable);
    d.tls = false;
    d.port = 1;
    assert_eq!(code(&d, "SELECT 1"), ErrorCode::DatabaseUnavailable);
}

#[test]
#[ignore = "needs a server"]
fn postgres_is_used() {
    a_database_is_used(
        draft(Kind::Postgres, "NEXORA_TEST_POSTGRES"),
        "BYTEA",
        "SELECT * FROM generate_series(1, 100000000)",
        "SELECT pg_sleep(40)",
    );
}

#[test]
#[ignore = "needs a server"]
fn mysql_is_used() {
    a_database_is_used(
        draft(Kind::MySql, "NEXORA_TEST_MYSQL"),
        "BLOB",
        "WITH RECURSIVE n AS (SELECT 1 AS i UNION ALL SELECT i + 1 FROM n WHERE i < 1000000) SELECT i FROM n",
        "SELECT SLEEP(40)",
    );
}
