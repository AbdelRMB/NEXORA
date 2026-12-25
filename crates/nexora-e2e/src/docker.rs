//! A Docker engine of a few containers, on a port of this computer.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

/// The simulated engine; it lives as long as the test.
#[derive(Clone, Debug)]
pub struct FakeDocker {
    port: u16,
    containers: Arc<Mutex<Vec<Value>>>,
}

fn container(id: &str, name: &str, image: &str, group: Option<&str>, running: bool) -> Value {
    json!({
        "Id": id.repeat(16),
        "Names": [format!("/{name}")],
        "Image": image,
        "State": if running { "running" } else { "exited" },
        "Status": if running { "Up 2 hours" } else { "Exited (0) 3 days ago" },
        "Ports": if running { json!([{"PrivatePort": 80, "PublicPort": 8080, "Type": "tcp"}]) } else { json!([]) },
        "Labels": group.map_or(json!({}), |folder| json!({
            "com.docker.compose.project": "shop",
            "com.docker.compose.project.working_dir": folder,
        })),
    })
}

impl FakeDocker {
    /// Three containers, two of them of a Compose project in `folder`.
    ///
    /// # Panics
    ///
    /// Without a free port.
    #[must_use]
    pub fn start(folder: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let fake = Self {
            port: listener.local_addr().unwrap().port(),
            containers: Arc::new(Mutex::new(vec![
                container("a1b2", "shop-web-1", "nginx:1.29", Some(folder), true),
                container("c3d4", "shop-db-1", "postgres:18", Some(folder), false),
                container("e5f6", "old-cache", "redis:8", None, false),
            ])),
        };
        let server = fake.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // A question cut short is one the application gave up.
                let _ = server.answer(stream);
            }
        });
        fake
    }

    /// Where it listens.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let mut lines = BufReader::new(stream.try_clone()?).lines();
        let first = lines.next().transpose()?.unwrap_or_default();
        for line in lines {
            if line?.is_empty() {
                break;
            }
        }
        let mut words = first.split(' ');
        let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        let (status, body) = self.reply(method, path);
        write!(
            stream,
            "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(&body)
    }

    fn reply(&self, method: &str, path: &str) -> (u16, Vec<u8>) {
        let mut list = self.containers.lock().unwrap_or_else(PoisonError::into_inner);
        let path = path.split('?').next().unwrap_or_default();
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let at = parts
            .get(1)
            .and_then(|id| list.iter().position(|c| c["Id"] == **id));
        match (method, parts.as_slice(), at) {
            ("GET", ["version"], _) => (200, br#"{"Version":"29.1.3"}"#.to_vec()),
            ("GET", ["containers", "json"], _) => (200, Value::Array(list.clone()).to_string().into_bytes()),
            ("GET", ["images", "json"], _) => (
                200,
                json!([
                    {"Id": "sha256:11aa22bb33cc44dd", "RepoTags": ["nginx:1.29"], "Size": 191_000_000, "Created": 1_760_000_000},
                    {"Id": "sha256:55ee66ff77aa88bb", "RepoTags": ["<none>:<none>"], "Size": 88_000_000, "Created": 1_750_000_000},
                ])
                .to_string()
                .into_bytes(),
            ),
            ("GET", ["containers", _, "logs"], Some(_)) => {
                let text = "\u{1b}[32mready\u{1b}[0m to accept connections\n";
                let mut out = vec![1, 0, 0, 0, 0, 0, 0, u8::try_from(text.len()).unwrap_or(u8::MAX)];
                out.extend(text.as_bytes());
                (200, out)
            }
            ("POST", ["containers", _, action], Some(at)) => {
                let runs = *action != "stop";
                list[at]["State"] = json!(if runs { "running" } else { "exited" });
                list[at]["Status"] = json!(if runs { "Up 1 second" } else { "Exited (0) 1 second ago" });
                (204, Vec::new())
            }
            ("DELETE", ["containers", _], Some(at)) => {
                list.remove(at);
                (204, Vec::new())
            }
            ("DELETE", ["images", _], _) => {
                (409, br#"{"message":"image is being used by stopped container c3d4c3d4"}"#.to_vec())
            }
            _ => (404, b"{}".to_vec()),
        }
    }
}
