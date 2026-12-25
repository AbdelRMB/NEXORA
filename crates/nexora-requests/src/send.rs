//! Sending a request, and what is answered. Nothing is written to the logs:
//! an address and a header can carry a secret.

use std::io::Read as _;
use std::time::{Duration, Instant};

use nexora_core::{AppError, ErrorCode};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Bytes of an answer read at most.
pub const MAX_ANSWER: usize = 5 * 1024 * 1024;
/// How long an answer is waited for.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A request ready to leave, its variables in place.
#[derive(Clone, PartialEq, Eq)]
pub struct Ready {
    /// Its method.
    pub method: String,
    /// Its address.
    pub url: String,
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// What is sent.
    pub body: String,
}

impl std::fmt::Debug for Ready {
    // Secrets are in place: only what says nothing of them.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ready")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

/// What a server answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// Its status.
    pub status: u16,
    /// What the status means, in English as in HTTP; empty when unknown.
    pub reason: &'static str,
    /// Its headers, in order.
    pub headers: Vec<(String, String)>,
    /// Its body, at most [`MAX_ANSWER`] bytes.
    pub body: Vec<u8>,
    /// The body was longer.
    pub cut: bool,
    /// Milliseconds until the end of the answer.
    pub millis: u64,
}

impl Answer {
    /// The value of a header.
    #[must_use]
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or("", |(_, v)| v)
    }

    /// The body as text; `None` when it is not one.
    #[must_use]
    pub fn text(&self) -> Option<String> {
        let whole = match std::str::from_utf8(&self.body) {
            Ok(text) => text,
            // Cut in the middle of a character.
            Err(e) if self.cut && e.error_len().is_none() => {
                std::str::from_utf8(&self.body[..e.valid_up_to()]).ok()?
            }
            Err(_) => return None,
        };
        (!whole.contains('\0')).then(|| whole.to_string())
    }

    /// Its text as it is shown, and its language: JSON is indented.
    #[must_use]
    pub fn pretty(&self) -> Option<(String, &'static str)> {
        let text = self.text()?;
        let kind = self.header("content-type").to_ascii_lowercase();
        let looks = text.trim_start().starts_with(['{', '[']);
        if (kind.contains("json") || looks)
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            && let Ok(pretty) = serde_json::to_string_pretty(&value)
        {
            return Some((pretty, "json"));
        }
        let language = match kind.as_str() {
            k if k.contains("html") => "html",
            k if k.contains("xml") => "xml",
            k if k.contains("css") => "css",
            k if k.contains("javascript") => "javascript",
            k if k.contains("yaml") => "yaml",
            _ => "text",
        };
        Some((text, language))
    }
}

/// What sends the requests.
#[derive(Clone, Debug)]
pub struct Sender {
    agent: ureq::Agent,
}

impl Default for Sender {
    fn default() -> Self {
        Self::new(TIMEOUT)
    }
}

impl Sender {
    /// Waits for an answer for `timeout` at most.
    #[must_use]
    pub fn new(timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            // A redirection is an answer to look at; following it would send
            // the headers, secrets included, where the user did not ask.
            .max_redirects(0)
            .max_redirects_will_error(false)
            // A body with GET or DELETE: some servers ask for it.
            .allow_non_standard_methods(true)
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        Self { agent }
    }

    /// Sends `ready` and reads the answer.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`url`, `headers`), `REQUEST_UNREACHABLE`,
    /// `REQUEST_CERTIFICATE`, `REQUEST_TIMEOUT`.
    pub fn send(&self, ready: &Ready) -> Result<Answer, AppError> {
        let invalid = |field: &str| AppError::new(ErrorCode::InvalidArgument).param("field", field);
        let scheme = ready.url.split_once("://").map_or("", |(s, _)| s);
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(invalid("url"));
        }
        let uri: ureq::http::Uri = ready.url.parse().map_err(|_| invalid("url"))?;
        let mut builder = ureq::http::Request::builder()
            .method(ready.method.as_str())
            .uri(uri);
        for (name, value) in &ready.headers {
            builder = builder.header(name, value);
        }
        let given = |name: &str| ready.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
        if !given("user-agent") {
            builder = builder.header("User-Agent", concat!("Nexora/", env!("CARGO_PKG_VERSION")));
        }
        let json = || serde_json::from_str::<serde_json::Value>(&ready.body).is_ok();
        if !ready.body.is_empty() && !given("content-type") {
            let kind = if json() {
                "application/json"
            } else {
                "text/plain; charset=utf-8"
            };
            builder = builder.header("Content-Type", kind);
        }
        let start = Instant::now();
        let response = if ready.body.is_empty() {
            let request = builder.body(()).map_err(|_| invalid("headers"))?;
            self.agent.run(request)
        } else {
            let request = builder
                .body(ready.body.as_bytes())
                .map_err(|_| invalid("headers"))?;
            self.agent.run(request)
        };
        read(response.map_err(|e| failed(&e))?, start)
    }
}

fn read(mut response: ureq::http::Response<ureq::Body>, start: Instant) -> Result<Answer, AppError> {
    let status = response.status();
    let headers = response
        .headers()
        .iter()
        .map(|(k, v)| {
            let value = String::from_utf8_lossy(v.as_bytes()).into_owned();
            (k.as_str().to_string(), value)
        })
        .collect();
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_ANSWER as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|e| {
            let code = match e.kind() {
                std::io::ErrorKind::TimedOut => ErrorCode::RequestTimeout,
                _ => ErrorCode::RequestUnreachable,
            };
            AppError::new(code).with_cause(e.kind().to_string())
        })?;
    let cut = body.len() > MAX_ANSWER;
    body.truncate(MAX_ANSWER);
    Ok(Answer {
        status: status.as_u16(),
        reason: status.canonical_reason().unwrap_or_default(),
        headers,
        body,
        cut,
        millis: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

/// Why nothing was answered; only the kind is kept.
fn failed(e: &ureq::Error) -> AppError {
    match e {
        ureq::Error::Timeout(_) => AppError::new(ErrorCode::RequestTimeout),
        ureq::Error::NativeTls(_) | ureq::Error::Tls(_) => AppError::new(ErrorCode::RequestCertificate),
        ureq::Error::BadUri(_) => AppError::new(ErrorCode::InvalidArgument).param("field", "url"),
        ureq::Error::Io(e) => {
            // A handshake refused comes as an input error.
            let tls = std::error::Error::source(e).is_some() || e.kind() == std::io::ErrorKind::InvalidData;
            let code = if tls {
                ErrorCode::RequestCertificate
            } else {
                ErrorCode::RequestUnreachable
            };
            AppError::new(code).with_cause(e.kind().to_string())
        }
        _ => AppError::new(ErrorCode::RequestUnreachable),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use super::*;

    /// A server that gives `answer` once, and what it was asked.
    fn server(answer: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let _ = stream.write_all(&answer);
            head + &String::from_utf8(body).unwrap()
        });
        (url, asked)
    }

    fn ready(method: &str, url: String, body: &str) -> Ready {
        Ready {
            method: method.into(),
            url,
            headers: vec![("X-One".into(), "1".into())],
            body: body.into(),
        }
    }

    #[test]
    fn a_request_is_sent_as_written_and_its_answer_read() {
        let answer =
            b"HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 7\r\n\r\n{\"a\":1}";
        let (url, asked) = server(answer.to_vec());
        let got = Sender::default()
            .send(&ready("POST", format!("{url}/things?x=1"), "{\"b\":2}"))
            .unwrap();
        assert_eq!((got.status, got.reason), (201, "Created"));
        assert_eq!(got.pretty().unwrap(), ("{\n  \"a\": 1\n}".to_string(), "json"));
        let asked = asked.join().unwrap().to_ascii_lowercase();
        assert!(asked.starts_with("post /things?x=1 http/1.1"));
        assert!(asked.contains("x-one: 1") && asked.contains("content-type: application/json"));
        assert!(asked.ends_with("{\"b\":2}"));
    }

    #[test]
    fn a_redirection_is_shown_and_not_followed() {
        let answer = b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n";
        let (url, asked) = server(answer.to_vec());
        let got = Sender::default().send(&ready("GET", url, "")).unwrap();
        assert_eq!((got.status, got.header("location")), (302, "http://127.0.0.1:1/"));
        asked.join().unwrap();
    }

    #[test]
    fn a_body_goes_with_any_method_and_a_long_answer_is_cut() {
        let mut answer =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MAX_ANSWER + 10).into_bytes();
        answer.extend(std::iter::repeat_n(b'a', MAX_ANSWER + 10));
        let (url, asked) = server(answer);
        let got = Sender::default().send(&ready("DELETE", url, "why")).unwrap();
        assert!(got.cut && got.body.len() == MAX_ANSWER);
        assert!(asked.join().unwrap().ends_with("why"));
    }

    #[test]
    fn what_cannot_be_sent_says_why() {
        let sender = Sender::new(Duration::from_millis(400));
        for url in ["ftp://example.com", "file:///C:/x", "/things", "http://a b/"] {
            let e = sender.send(&ready("GET", url.into(), "")).unwrap_err();
            assert_eq!(e.code(), ErrorCode::InvalidArgument, "{url}");
        }
        let mut split = ready("GET", "http://127.0.0.1:1/".into(), "");
        split.headers = vec![("X".into(), "a\r\nY: b".into())];
        assert_eq!(
            sender.send(&split).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        // Accepts and never answers.
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", silent.local_addr().unwrap());
        let e = sender.send(&ready("GET", url, "")).unwrap_err();
        assert_eq!(e.code(), ErrorCode::RequestTimeout);
    }

    #[test]
    fn a_text_is_told_from_bytes() {
        let of = |body: &[u8], cut| {
            Answer {
                body: body.to_vec(),
                cut,
                ..Answer::default()
            }
            .text()
        };
        assert_eq!(of("é".as_bytes(), false).as_deref(), Some("é"));
        assert_eq!(of(&"aé".as_bytes()[..2], true).as_deref(), Some("a"));
        assert_eq!(of(&"aé".as_bytes()[..2], false), None);
        assert_eq!(of(b"a\0b", false), None);
    }

    #[test]
    fn the_secrets_in_place_are_never_printed() {
        let mut r = ready("GET", "http://x/?key=hidden".into(), "hidden");
        r.headers = vec![("Authorization".into(), "hidden".into())];
        assert!(!format!("{r:?}").contains("hidden"));
    }
}
