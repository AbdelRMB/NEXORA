use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;

use super::*;

/// Answers one request with `status` and `body`; gives its address and the
/// line of the request.
fn serve_once(status: u16, body: &'static str) -> (Client, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = Client::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut first = String::new();
        reader.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
        }
        write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        first
    });
    (client, handle)
}

#[test]
fn the_default_version_is_the_latest() {
    let (client, asked) = serve_once(
        200,
        r#"{"versions":[{"versionKey":{"version":"8.0.0-beta"}},{"versionKey":{"version":"7.28.0"},"isDefault":true}]}"#,
    );
    let latest = client.latest(System::Npm, "@babel/traverse").unwrap();
    assert_eq!(latest.as_deref(), Some("7.28.0"));
    assert!(
        asked
            .join()
            .unwrap()
            .starts_with("GET /v3/systems/NPM/packages/%40babel%2Ftraverse HTTP")
    );
}

#[test]
fn a_package_nobody_published_is_not_an_error() {
    let (client, _asked) = serve_once(404, "{}");
    assert_eq!(client.latest(System::Cargo, "mine").unwrap(), None);
    let (client, _asked) = serve_once(500, "");
    let e = client.latest(System::Cargo, "mine").unwrap_err();
    assert_eq!(e.code(), ErrorCode::RegistryUnavailable);
}

#[test]
fn vulnerabilities_are_read() {
    let (client, asked) = serve_once(200, r#"{"advisoryKeys":[{"id":"GHSA-1"},{"id":"../../evil"}]}"#);
    let found = client.advisories(System::Go, "a.b/c", "v1.2.0").unwrap();
    assert_eq!(found, ["GHSA-1"]);
    assert!(asked.join().unwrap().contains("/a.b%2Fc/versions/v1.2.0 "));
    let (client, _asked) = serve_once(
        200,
        r#"{"title":"Bad\nthing","aliases":["CVE-1"],"cvss3Score":7.2}"#,
    );
    let advisory = client.advisory("GHSA-1").unwrap();
    assert_eq!((advisory.title.as_str(), advisory.score), ("Badthing", 7.2));
    assert_eq!(advisory.url(), "https://osv.dev/vulnerability/GHSA-1");
    let other = Advisory {
        id: "RUSTSEC-1".into(),
        aliases: vec!["CVE-1".into()],
        ..Advisory::default()
    };
    assert!(advisory.same(&other) && other.same(&advisory));
    assert!(client.advisory("a/b").is_err());
}

#[test]
fn only_names_are_sent() {
    for bad in ["", ".", "..", "a b", "a\nb"] {
        assert_eq!(
            segment(bad).unwrap_err().code(),
            ErrorCode::InvalidArgument,
            "{bad:?}"
        );
    }
    assert_eq!(segment("org.a:b").unwrap(), "org.a%3Ab");
    assert!(Client::new("http://example.com").is_err());
    assert!(Client::new("http://127.0.0.1.example.com:80").is_err());
}

#[test]
fn versions_are_compared_by_their_numbers() {
    for (latest, current) in [
        ("1.10.0", "1.9.9"),
        ("v2.0.0", "v0.0.0-20210101"),
        ("2.0", "2.0.0-rc.1"),
        ("33.0.0-jre", "32.1"),
    ] {
        assert!(is_newer(latest, current), "{latest} > {current}");
        assert!(!is_newer(current, latest), "{current} < {latest}");
    }
    assert!(!is_newer("1.2", "1.2.0"));
    assert!(!is_newer("1.2.3+build", "1.2.3"));
    assert!(!is_newer("", "1"));
}

#[test]
#[ignore = "asks deps.dev: cargo test -p nexora-registry -- --ignored"]
fn the_real_service_answers() {
    let client = Client::new(SERVER).unwrap();
    for (system, name, version) in [
        (System::Npm, "lodash", "4.17.15"),
        (System::Cargo, "time", "0.1.42"),
        (System::Go, "github.com/gin-gonic/gin", "v1.7.0"),
        (System::PyPi, "requests", "2.19.0"),
        (System::Maven, "org.apache.logging.log4j:log4j-core", "2.14.0"),
    ] {
        let latest = client.latest(system, name).unwrap().unwrap();
        assert!(is_newer(&latest, version), "{name} {latest}");
        let known = client.advisories(system, name, version).unwrap();
        let first = client.advisory(&known[0]).unwrap();
        assert!(!first.title.is_empty(), "{name} {}", first.id);
    }
}
