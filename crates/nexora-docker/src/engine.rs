//! Asking the engine. It listens to a pipe of this computer, which waits as
//! long as it likes: each question has its own thread and its own time.

use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::http::{Reply, exchange};
use crate::model::{Action, Container, Image, RawContainer, RawImage};

/// The pipes of Docker Engine and of Docker Desktop.
const PIPES: &[&str] = &[r"\\.\pipe\docker_engine", r"\\.\pipe\dockerDesktopLinuxEngine"];
/// How long a question may take.
const PATIENCE: Duration = Duration::from_secs(15);
/// How long an action may take: the engine leaves ten seconds to a container.
const LONG_PATIENCE: Duration = Duration::from_secs(60);
/// Questions left without an answer at most, before no more are asked.
const MAX_WAITING: usize = 6;
/// Bytes of a list at most.
const MAX_LIST: usize = 16 * 1024 * 1024;
/// Bytes of logs at most.
const MAX_LOGS: usize = 2 * 1024 * 1024;
/// Lines of logs asked for.
const LOG_LINES: usize = 1000;

/// Where the engine listens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// The pipes of Docker on Windows.
    #[default]
    Pipe,
    /// A port of this computer, for the tests.
    Local(u16),
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

impl Place {
    fn open(&self) -> io::Result<Box<dyn Stream>> {
        match self {
            Place::Local(port) => {
                let address = (std::net::Ipv4Addr::LOCALHOST, *port);
                Ok(Box::new(std::net::TcpStream::connect(address)?))
            }
            Place::Pipe => {
                let mut last = io::ErrorKind::NotFound.into();
                for pipe in PIPES {
                    match open_pipe(pipe) {
                        Ok(stream) => return Ok(Box::new(stream)),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => last = e,
                    }
                }
                Err(last)
            }
        }
    }
}

#[cfg(windows)]
fn open_pipe(pipe: &str) -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    /// `SECURITY_IDENTIFICATION`: whoever listens may know who asks, and
    /// cannot act in their name.
    const IDENTIFICATION: u32 = 0x0001_0000;
    /// `ERROR_PIPE_BUSY`: every place is taken for a moment.
    const BUSY: i32 = 231;
    let mut tries = 0;
    loop {
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(IDENTIFICATION)
            .open(pipe);
        match opened {
            Err(e) if e.raw_os_error() == Some(BUSY) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

#[cfg(not(windows))]
fn open_pipe(_: &str) -> io::Result<std::fs::File> {
    Err(io::ErrorKind::NotFound.into())
}

/// The Docker engine of this computer.
#[derive(Clone, Debug, Default)]
pub struct Docker {
    place: Place,
    waiting: Arc<AtomicUsize>,
}

/// An id of the engine: `sha256:` and hexadecimal digits.
fn id(id: &str) -> Result<&str, AppError> {
    let digits = id.strip_prefix("sha256:").unwrap_or(id);
    let valid = (12..=64).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    if valid {
        Ok(id)
    } else {
        Err(AppError::new(ErrorCode::InvalidArgument).param("field", "id"))
    }
}

fn unavailable(e: &io::Error) -> AppError {
    let code = if e.kind() == io::ErrorKind::PermissionDenied {
        ErrorCode::DockerForbidden
    } else {
        ErrorCode::DockerUnavailable
    };
    AppError::new(code).with_cause(e.kind().to_string())
}

/// The engine's own explanation of a refusal.
fn refused(reply: &Reply) -> AppError {
    #[derive(Deserialize)]
    struct Said {
        message: String,
    }
    let said: Option<Said> = serde_json::from_slice(&reply.body).ok();
    let message: String = said
        .map_or_default(|s| s.message)
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect();
    match reply.status {
        404 => AppError::new(ErrorCode::NotFound),
        _ => AppError::new(ErrorCode::DockerRefused).param("message", message),
    }
}

impl Docker {
    /// The engine that listens at `place`.
    #[must_use]
    pub fn new(place: Place) -> Self {
        Self {
            place,
            waiting: Arc::default(),
        }
    }

    fn ask(
        &self,
        method: &'static str,
        path: String,
        limit: usize,
        patience: Duration,
    ) -> Result<Reply, AppError> {
        if self.waiting.fetch_add(1, Ordering::AcqRel) >= MAX_WAITING {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            return Err(AppError::new(ErrorCode::DockerUnavailable).with_cause("no answer"));
        }
        let (place, waiting) = (self.place.clone(), self.waiting.clone());
        let (tell, told) = mpsc::channel();
        let started = std::thread::Builder::new().name("docker".into()).spawn(move || {
            let answer = place
                .open()
                .and_then(|mut stream| exchange(&mut stream, method, &path, limit));
            waiting.fetch_sub(1, Ordering::AcqRel);
            // Nobody listens after the time given.
            let _ = tell.send(answer);
        });
        if let Err(e) = started {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            return Err(AppError::internal(e));
        }
        let reply = told
            .recv_timeout(patience)
            .map_err(|_| AppError::new(ErrorCode::DockerUnavailable).with_cause("timeout"))?
            .map_err(|e| unavailable(&e))?;
        // 304: already started, or already ended.
        if matches!(reply.status, 200..=299 | 304) {
            Ok(reply)
        } else {
            Err(refused(&reply))
        }
    }

    fn read<T: DeserializeOwned>(&self, path: &str) -> Result<T, AppError> {
        let reply = self.ask("GET", path.to_string(), MAX_LIST, PATIENCE)?;
        serde_json::from_slice(&reply.body)
            .map_err(|e| AppError::new(ErrorCode::DockerUnavailable).with_cause(e))
    }

    /// The version of the engine.
    ///
    /// # Errors
    ///
    /// `DOCKER_UNAVAILABLE` (not installed, or not started), `DOCKER_*`.
    pub fn version(&self) -> Result<String, AppError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Version {
            version: String,
        }
        self.read::<Version>("/version").map(|v| v.version)
    }

    /// Every container, those that ended too, by Compose project then name.
    ///
    /// # Errors
    ///
    /// `DOCKER_*`.
    pub fn containers(&self) -> Result<Vec<Container>, AppError> {
        let raw: Vec<RawContainer> = self.read("/containers/json?all=1")?;
        let mut list: Vec<Container> = raw.into_iter().map(Container::from).collect();
        list.sort_by(|a, b| (&a.group, &a.name).cmp(&(&b.group, &b.name)));
        Ok(list)
    }

    /// The images, by name; those without one last.
    ///
    /// # Errors
    ///
    /// `DOCKER_*`.
    pub fn images(&self) -> Result<Vec<Image>, AppError> {
        let raw: Vec<RawImage> = self.read("/images/json")?;
        let mut list: Vec<Image> = raw.into_iter().map(Image::from).collect();
        list.sort_by(|a, b| {
            (a.names.is_empty(), &a.names, &a.id).cmp(&(b.names.is_empty(), &b.names, &b.id))
        });
        Ok(list)
    }

    /// The last lines a container wrote.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `DOCKER_*`.
    pub fn logs(&self, container: &str) -> Result<String, AppError> {
        let path = format!(
            "/containers/{}/logs?stdout=1&stderr=1&tail={LOG_LINES}",
            id(container)?
        );
        let reply = self.ask("GET", path, MAX_LOGS, PATIENCE)?;
        Ok(crate::logs::text(&reply.body))
    }

    /// Does `action` on a container.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT`, `NOT_FOUND`, `DOCKER_REFUSED` (`message`),
    /// `DOCKER_*`.
    pub fn act(&self, container: &str, action: Action) -> Result<(), AppError> {
        let container = id(container)?;
        let (method, path) = match action {
            Action::Start => ("POST", format!("/containers/{container}/start")),
            Action::Stop => ("POST", format!("/containers/{container}/stop")),
            Action::Restart => ("POST", format!("/containers/{container}/restart")),
            Action::Remove => ("DELETE", format!("/containers/{container}")),
        };
        self.ask(method, path, MAX_LOGS, LONG_PATIENCE).map(drop)
    }

    /// Removes an image no container uses.
    ///
    /// # Errors
    ///
    /// Those of [`Docker::act`].
    pub fn remove_image(&self, image: &str) -> Result<(), AppError> {
        let path = format!("/images/{}", id(image)?);
        self.ask("DELETE", path, MAX_LOGS, LONG_PATIENCE).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    use super::*;
    use crate::model::{Port, State};

    const ONE: &str = "0123456789abcdef";

    /// An engine that gives these answers, one a question, and what it was
    /// asked.
    fn engine(answers: Vec<(u16, &'static str)>) -> (Docker, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                asked.push(lines.next().unwrap().unwrap());
                while !lines.next().unwrap().unwrap().is_empty() {}
                let length = body.len();
                write!(
                    stream,
                    "HTTP/1.1 {status} x\r\nContent-Length: {length}\r\n\r\n{body}"
                )
                .unwrap();
            }
            asked
        });
        (Docker::new(Place::Local(port)), asked)
    }

    #[test]
    fn containers_are_read_with_their_project() {
        let body = r#"[
            {"Id":"b","Names":["/web"],"Image":"nginx","State":"running","Status":"Up 2 hours",
             "Ports":[{"IP":"0.0.0.0","PrivatePort":80,"PublicPort":8080,"Type":"tcp"},
                      {"IP":"::","PrivatePort":80,"PublicPort":8080,"Type":"tcp"},
                      {"PrivatePort":443,"Type":"tcp"}],
             "Labels":{"com.docker.compose.project":"shop","com.docker.compose.project.working_dir":"C:\\shop"}},
            {"Id":"0123456789abcdef","Names":[],"Image":"busybox","State":"exited","Status":"Exited (0)",
             "Ports":null,"Labels":null}]"#;
        let (docker, asked) = engine(vec![(200, body)]);
        let list = docker.containers().unwrap();
        assert_eq!(asked.join().unwrap(), ["GET /containers/json?all=1 HTTP/1.1"]);
        assert_eq!(
            (list[0].name.as_str(), list[0].state),
            ("0123456789ab", State::Stopped)
        );
        let web = &list[1];
        assert_eq!((web.name.as_str(), web.state), ("web", State::Running));
        assert_eq!((web.group.as_str(), web.folder.as_str()), ("shop", "C:\\shop"));
        let port = Port {
            public: 8080,
            private: 80,
            kind: "tcp".into(),
        };
        assert_eq!(web.ports, [port]);
    }

    #[test]
    fn images_without_a_name_come_last() {
        let body = r#"[{"Id":"sha256:a","RepoTags":["<none>:<none>"],"Size":5,"Created":1},
            {"Id":"sha256:b","RepoTags":["nginx:latest"],"Size":7,"Created":2}]"#;
        let (docker, _asked) = engine(vec![(200, body)]);
        let list = docker.images().unwrap();
        assert_eq!(list[0].names, ["nginx:latest"]);
        assert!(list[1].names.is_empty() && list[1].size == 5);
    }

    #[test]
    fn an_action_is_asked_and_its_refusal_explained() {
        let refusal = r#"{"message":"container is running:\nstop it"}"#;
        let (docker, asked) = engine(vec![(304, ""), (409, refusal), (404, "{}"), (204, "")]);
        docker.act(ONE, Action::Start).unwrap();
        let e = docker.act(ONE, Action::Remove).unwrap_err();
        assert_eq!(e.code(), ErrorCode::DockerRefused);
        assert!(format!("{:?}", e.params()).contains("container is running:stop it"));
        assert_eq!(docker.logs(ONE).unwrap_err().code(), ErrorCode::NotFound);
        docker.act(ONE, Action::Stop).unwrap();
        let asked = asked.join().unwrap();
        assert_eq!(asked[0], format!("POST /containers/{ONE}/start HTTP/1.1"));
        assert_eq!(asked[1], format!("DELETE /containers/{ONE} HTTP/1.1"));
    }

    #[test]
    fn an_id_never_changes_the_question() {
        let docker = Docker::new(Place::Local(1));
        for wrong in [
            "",
            "abc",
            "../../images",
            "0123456789abcdef?force=1",
            "0123456789ab\r\nX: y",
        ] {
            let e = docker.act(wrong, Action::Remove).unwrap_err();
            assert_eq!(e.code(), ErrorCode::InvalidArgument, "{wrong:?}");
            assert!(docker.remove_image(wrong).is_err() && docker.logs(wrong).is_err());
        }
    }

    #[test]
    fn an_engine_that_is_not_there_is_said() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let e = Docker::new(Place::Local(port)).version().unwrap_err();
        assert_eq!(e.code(), ErrorCode::DockerUnavailable);
    }

    #[test]
    fn an_engine_that_never_answers_is_not_asked_without_end() {
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let docker = Docker::new(Place::Local(silent.local_addr().unwrap().port()));
        for _ in 0..MAX_WAITING {
            let asked = docker.ask("GET", "/version".into(), 10, Duration::from_millis(5));
            assert_eq!(asked.unwrap_err().code(), ErrorCode::DockerUnavailable);
        }
        let before = std::time::Instant::now();
        assert!(docker.version().is_err());
        assert!(before.elapsed() < Duration::from_secs(1));
    }
}
