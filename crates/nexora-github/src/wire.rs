//! HTTP plumbing: the agent, form and path encoding, headers.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use ureq::config::RedirectAuthHeaders;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// `User-Agent` of every request.
pub(crate) fn user_agent() -> String {
    format!("Nexora/{}", env!("CARGO_PKG_VERSION"))
}

/// An agent using Windows' TLS stack and certificate store: HTTP errors
/// are answers, not errors; the token follows redirects on the same host
/// only (a renamed repository answers `301`).
pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        // Connections kept open: a new one costs a whole TLS handshake.
        .max_idle_connections_per_host(crate::client::MAX_REQUESTS)
        .redirect_auth_headers(RedirectAuthHeaders::SameHost)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// An answer: status, headers (lower-case names) and body.
#[derive(Debug, Default)]
pub(crate) struct Reply {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }
}

fn headers(res: &ureq::http::Response<ureq::Body>) -> HashMap<String, String> {
    res.headers()
        .iter()
        .filter_map(|(k, v)| {
            v.to_str()
                .ok()
                .map(|v| (k.as_str().to_ascii_lowercase(), v.to_string()))
        })
        .collect()
}

/// Reads the start of an answer, at most `limit` bytes, and whether there
/// was more.
pub(crate) fn read_start(
    mut res: ureq::http::Response<ureq::Body>,
    limit: u64,
) -> Result<(Reply, bool), AppError> {
    let (status, headers) = (res.status().as_u16(), headers(&res));
    let mut body = Vec::new();
    res.body_mut()
        .as_reader()
        .take(limit + 1)
        .read_to_end(&mut body)
        .map_err(|e| AppError::new(ErrorCode::GitHubOffline).with_cause(e.kind().to_string()))?;
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let more = body.len() > limit;
    body.truncate(limit);
    let reply = Reply {
        status,
        headers,
        body,
    };
    Ok((reply, more))
}

/// Reads an answer, its body bounded to `limit` bytes.
pub(crate) fn read(mut res: ureq::http::Response<ureq::Body>, limit: u64) -> Result<Reply, AppError> {
    let (status, headers) = (res.status().as_u16(), headers(&res));
    let body = res
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => {
                AppError::new(ErrorCode::GitHubUnavailable).with_cause("body too large")
            }
            other => network(&other),
        })?;
    Ok(Reply {
        status,
        headers,
        body,
    })
}

/// A network error, keeping only its kind: URLs may carry data.
pub(crate) fn network(e: &ureq::Error) -> AppError {
    let kind = if matches!(e, ureq::Error::Timeout(_)) {
        "timeout"
    } else {
        "network error"
    };
    AppError::new(ErrorCode::GitHubOffline).with_cause(kind)
}

/// Encodes a value of a form (`application/x-www-form-urlencoded`).
pub(crate) fn form_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(char::from(b)),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Encodes a form.
pub(crate) fn form(values: &[(&str, &str)]) -> String {
    values
        .iter()
        .map(|(k, v)| format!("{}={}", form_value(k), form_value(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Encodes one segment of a path (`/` included).
pub(crate) fn path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(char::from(b)),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// The scopes of a token (`X-OAuth-Scopes`); `None` when not sent.
pub(crate) fn scopes(reply: &Reply) -> Option<Vec<String>> {
    let raw = reply.headers.get("x-oauth-scopes")?;
    Some(
        raw.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// Decodes standard base64, line breaks ignored; `None` when it is not.
pub(crate) fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count, mut padding) = (0u32, 0u8, false);
    for b in text.bytes().filter(|b| !b.is_ascii_whitespace()) {
        let value = match b {
            b'=' => {
                padding = true;
                continue;
            }
            _ if padding => return None,
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push(u8::try_from((bits >> count) & 0xff).unwrap_or_default());
        }
    }
    // A single character left says nothing.
    (count < 6).then_some(out)
}

/// Encodes in standard base64.
pub(crate) fn to_base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let at = |i: usize| u32::from(part.get(i).copied().unwrap_or_default());
        let bits = (at(0) << 16) | (at(1) << 8) | at(2);
        for i in 0..4 {
            if i <= part.len() {
                out.push(char::from(LETTERS[((bits >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{base64, to_base64};

    #[test]
    fn base64_is_encoded_as_it_is_decoded() {
        assert_eq!(to_base64(b"on: push"), "b246IHB1c2g=");
        for bytes in [b"".as_slice(), b"a", b"ab", b"abc", &[0xff, 0xfe, 0, 0x80]] {
            assert_eq!(base64(&to_base64(bytes)).unwrap(), bytes);
        }
    }

    #[test]
    fn base64_is_decoded_or_refused() {
        assert_eq!(base64("b246\nIHB1c2g=\n").unwrap(), b"on: push");
        assert_eq!(base64("/+8=").unwrap(), [0xff, 0xef]);
        assert_eq!(base64("").unwrap(), b"");
        for wrong in ["a", "a*b=", "aa=a"] {
            assert_eq!(base64(wrong), None, "{wrong}");
        }
    }
}
