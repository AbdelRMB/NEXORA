//! A GitLab server of one repository, `group/app`, on a port of this
//! computer.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

/// The simulated server; it lives as long as the test.
#[derive(Debug)]
pub struct FakeForge {
    url: String,
}

/// The identifier of the application it knows.
pub const APP: &str = "nexora-app";

fn user(name: &str) -> Value {
    json!({ "username": name })
}

fn reply(path: &str, query: &str, form: &str, polls: &AtomicU32, base: &str) -> (u16, Value) {
    let known = form.contains(&format!("client_id={APP}"));
    let body = match path {
        "/oauth/authorize_device" if known => json!({
            "device_code": "device", "user_code": "K3XW-9PLM", "verification_uri": format!("{base}/oauth/device"),
            "expires_in": 300, "interval": 1,
        }),
        "/oauth/authorize_device" => return (401, json!({"error": "invalid_client"})),
        // Approved a few seconds after the code is shown.
        "/oauth/token" if polls.fetch_add(1, Ordering::Relaxed) < 3 => {
            return (400, json!({"error": "authorization_pending"}));
        }
        "/oauth/token" => json!({"access_token": "a", "refresh_token": "r", "expires_in": 7200}),
        "/api/gitlab/user" => user("ann"),
        "/api/gitlab/projects/group%2Fapp" => json!({
            "description": "The shop of the team", "default_branch": "main", "visibility": "private",
        }),
        "/api/gitlab/projects/group%2Fapp/merge_requests" => {
            let mut list = vec![
                json!({"iid": 12, "title": "Load the cart twice as fast", "state": "opened", "author": user("ann"),
                    "description": "The cart was read **three times**.\n\n- one query\n- a cache of a minute",
                    "source_branch": "faster-cart", "target_branch": "main", "updated_at": "2026-12-20T10:00:00Z", "user_notes_count": 2}),
                json!({"iid": 11, "title": "Try another theme", "state": "opened", "draft": true, "author": user("bob"),
                    "source_branch": "theme", "target_branch": "main", "updated_at": "2026-12-18T10:00:00Z"}),
            ];
            if query.contains("state=all") {
                list.push(
                    json!({"iid": 9, "title": "Fix the total", "state": "merged", "author": user("ann"),
                    "source_branch": "total", "target_branch": "main", "updated_at": "2026-12-10T10:00:00Z"}),
                );
            }
            Value::Array(list)
        }
        "/api/gitlab/projects/group%2Fapp/merge_requests/12/notes" => json!([
            {"author": user("bob"), "body": "Measured on my side: `120 ms`.", "created_at": "2026-12-20T11:00:00Z"},
            {"author": user("ann"), "body": "approved", "created_at": "2026-12-20T11:05:00Z", "system": true},
        ]),
        "/api/gitlab/projects/group%2Fapp/issues" => json!([
            {"iid": 4, "title": "The total is wrong with two currencies", "state": "opened", "author": user("bob"),
                "labels": ["bug", "cart"], "updated_at": "2026-12-19T10:00:00Z", "user_notes_count": 1},
        ]),
        "/api/gitlab/projects/group%2Fapp/pipelines" => json!([
            {"id": 903, "status": "running", "ref": "faster-cart", "sha": "8f14e45fceea167a", "created_at": "2026-12-20T10:01:00Z"},
            {"id": 902, "status": "failed", "ref": "theme", "sha": "c9f0f895fb98ab91", "created_at": "2026-12-18T10:01:00Z"},
            {"id": 901, "status": "success", "ref": "main", "sha": "45c48cce2e2d7fbd", "created_at": "2026-12-10T10:01:00Z"},
        ]),
        _ => return (404, json!({})),
    };
    (200, body)
}

fn answer(mut stream: TcpStream, polls: &AtomicU32, base: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let Some((name, value)) = line.split_once(':') else {
            break;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut form = vec![0; length];
    reader.read_exact(&mut form)?;
    let address = first.split(' ').nth(1).unwrap_or_default();
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let (status, body) = reply(path, query, &String::from_utf8_lossy(&form), polls, base);
    let body = body.to_string();
    write!(
        stream,
        "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

impl FakeForge {
    /// Starts it.
    ///
    /// # Panics
    ///
    /// Without a free port.
    #[must_use]
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let base = url.clone();
        std::thread::spawn(move || {
            let polls = AtomicU32::new(0);
            for stream in listener.incoming().flatten() {
                // A question cut short is one the application gave up.
                let _ = answer(stream, &polls, &base);
            }
        });
        Self { url }
    }

    /// Its address.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }
}
