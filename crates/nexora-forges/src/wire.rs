//! HTTP: the agent, and what is refused.

use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::de::DeserializeOwned;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Bytes of an answer read at most.
const MAX_ANSWER: u64 = 16 << 20;
const TIMEOUT: Duration = Duration::from_secs(30);

/// Follows no redirect: a token never leaves for another server.
pub(crate) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent(format!("Nexora/{}", env!("CARGO_PKG_VERSION")))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

pub(crate) fn unavailable(cause: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::ForgeUnavailable).with_cause(cause.to_string())
}

/// `text` as one part of an address.
pub(crate) fn segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            for c in ['%', hex(b >> 4), hex(b & 15)] {
                out.push(c);
            }
        }
    }
    out
}

fn hex(half: u8) -> char {
    char::from_digit(u32::from(half), 16).map_or('0', |c| c.to_ascii_uppercase())
}

/// Reads an answer of the API.
pub(crate) fn read<T: DeserializeOwned>(
    result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, AppError> {
    let mut response = result.map_err(unavailable)?;
    match response.status().as_u16() {
        200 | 201 => {}
        401 => return Err(AppError::new(ErrorCode::ForgeExpired)),
        403 => return Err(AppError::new(ErrorCode::ForgeForbidden)),
        // A repository that is not seen does not exist, for the forge.
        404 | 410 => return Err(AppError::new(ErrorCode::ForgeNotFound)),
        429 => return Err(AppError::new(ErrorCode::ForgeLimited)),
        status => return Err(unavailable(format!("status {status}"))),
    }
    json(&mut response)
}

/// The JSON of an answer, whatever its status.
pub(crate) fn json<T: DeserializeOwned>(
    response: &mut ureq::http::Response<ureq::Body>,
) -> Result<T, AppError> {
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER)
        .read_to_vec()
        .map_err(unavailable)?;
    serde_json::from_slice(&bytes).map_err(unavailable)
}
