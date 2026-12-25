//! What is published about a package: its newest version and the known
//! vulnerabilities of the one used. Asked to <https://deps.dev>, a public
//! service of Google that answers for npm, crates.io, Go, `PyPI` and Maven
//! without any account.
//!
//! HTTPS only (plain HTTP to `localhost` for tests), no redirect, bounded
//! answers. Only names and versions of packages leave the computer; the
//! caller asks the user first.

use std::cmp::Ordering;
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use serde::Deserialize;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Address of the service.
pub const SERVER: &str = "https://api.deps.dev";
/// Where an advisory is read in a browser, before its identifier.
const ADVISORIES: &str = "https://osv.dev/vulnerability/";
/// Bytes of answer read at most: some packages have thousands of versions.
const MAX_ANSWER: u64 = 32 << 20;
const TIMEOUT: Duration = Duration::from_secs(20);
/// Characters of a name or a version at most.
const MAX_NAME: usize = 256;
/// Characters of a title kept.
const MAX_TITLE: usize = 200;

/// Where packages are published.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum System {
    /// npm.
    Npm,
    /// crates.io.
    Cargo,
    /// The modules of Go.
    Go,
    /// The Python package index.
    PyPi,
    /// Maven Central.
    Maven,
}

impl System {
    const fn id(self) -> &'static str {
        match self {
            System::Npm => "NPM",
            System::Cargo => "CARGO",
            System::Go => "GO",
            System::PyPi => "PYPI",
            System::Maven => "MAVEN",
        }
    }
}

/// A known vulnerability.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advisory {
    /// `GHSA-…`, `RUSTSEC-…`.
    pub id: String,
    /// What it is about.
    pub title: String,
    /// The same vulnerability elsewhere (`CVE-…`).
    pub aliases: Vec<String>,
    /// CVSS 3 score, 0 to 10; 0 when it has none.
    pub score: f64,
}

impl Advisory {
    /// The page that describes it.
    #[must_use]
    pub fn url(&self) -> String {
        format!("{ADVISORIES}{}", self.id)
    }

    /// Whether `other` is the same vulnerability under another name.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.id == other.id
            || self.aliases.contains(&other.id)
            || other.aliases.contains(&self.id)
            || self.aliases.iter().any(|a| other.aliases.contains(a))
    }
}

fn unavailable(cause: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::RegistryUnavailable).with_cause(cause.to_string())
}

/// `text` as one segment of an address.
fn segment(text: &str) -> Result<String, AppError> {
    let refused = text.is_empty()
        || text.chars().count() > MAX_NAME
        || text.chars().any(|c| c.is_control() || c.is_whitespace())
        || text.chars().all(|c| c == '.');
    if refused {
        return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "package"));
    }
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push('%');
            for half in [b >> 4, b & 15] {
                out.push(
                    char::from_digit(u32::from(half), 16)
                        .unwrap_or('0')
                        .to_ascii_uppercase(),
                );
            }
        }
    }
    Ok(out)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PackageAnswer {
    versions: Vec<VersionAnswer>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct VersionAnswer {
    version_key: VersionKey,
    is_default: bool,
    advisory_keys: Vec<AdvisoryKey>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VersionKey {
    version: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AdvisoryKey {
    id: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AdvisoryAnswer {
    title: String,
    aliases: Vec<String>,
    cvss3_score: f64,
}

/// An identifier of the service: letters, digits, `-`.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Asks the service.
pub struct Client {
    endpoint: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// The service at `server` ([`SERVER`] but in tests, on `127.0.0.1`).
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for an address that is not HTTPS.
    pub fn new(server: &str) -> Result<Self, AppError> {
        if !server.starts_with("https://") && !server.starts_with("http://127.0.0.1:") {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "url"));
        }
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_recv_body(Some(TIMEOUT))
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(concat!("NEXORA/", env!("CARGO_PKG_VERSION")))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into();
        Ok(Self {
            endpoint: format!("{}/v3", server.trim_end_matches('/')),
            agent,
        })
    }

    /// The answer at `path`; `None` when the service does not know it.
    fn get<T: for<'a> Deserialize<'a>>(&self, path: &str) -> Result<Option<T>, AppError> {
        let mut response = self
            .agent
            .get(format!("{}/{path}", self.endpoint))
            .call()
            .map_err(unavailable)?;
        match response.status().as_u16() {
            200 => {}
            404 => return Ok(None),
            status => return Err(unavailable(format!("status {status}"))),
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER)
            .read_to_vec()
            .map_err(unavailable)?;
        serde_json::from_slice(&bytes).map(Some).map_err(unavailable)
    }

    /// The newest stable version of a package; `None` when it is not known.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (not a name), `REGISTRY_UNAVAILABLE`.
    pub fn latest(&self, system: System, name: &str) -> Result<Option<String>, AppError> {
        let path = format!("systems/{}/packages/{}", system.id(), segment(name)?);
        let answer: Option<PackageAnswer> = self.get(&path)?;
        Ok(answer.and_then(|a| {
            a.versions
                .into_iter()
                .find(|v| v.is_default)
                .map(|v| v.version_key.version)
                .filter(|v| !v.is_empty())
        }))
    }

    /// The identifiers of the vulnerabilities known in a version; none when
    /// the version is not known.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (not a name), `REGISTRY_UNAVAILABLE`.
    pub fn advisories(&self, system: System, name: &str, version: &str) -> Result<Vec<String>, AppError> {
        let path = format!(
            "systems/{}/packages/{}/versions/{}",
            system.id(),
            segment(name)?,
            segment(version)?
        );
        let answer: Option<VersionAnswer> = self.get(&path)?;
        Ok(answer
            .map_or_else(Vec::new, |a| a.advisory_keys)
            .into_iter()
            .map(|k| k.id)
            .filter(|id| valid_id(id))
            .collect())
    }

    /// What is known of a vulnerability.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (not an identifier), `REGISTRY_UNAVAILABLE`.
    pub fn advisory(&self, id: &str) -> Result<Advisory, AppError> {
        if !valid_id(id) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "advisory"));
        }
        let answer: AdvisoryAnswer = self.get(&format!("advisories/{id}"))?.unwrap_or_default();
        Ok(Advisory {
            id: id.to_string(),
            title: answer
                .title
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TITLE)
                .collect(),
            aliases: answer.aliases,
            score: answer.cvss3_score.clamp(0.0, 10.0),
        })
    }
}

/// The numbers of a version, and whether it is a preview (`2.0.0-rc.1`).
fn numbers(version: &str) -> (Vec<u64>, bool) {
    let version = version.trim().trim_start_matches(['v', 'V', '=']);
    let version = version.split('+').next().unwrap_or_default();
    let end = version
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(version.len());
    let numbers = version[..end]
        .split('.')
        .filter(|n| !n.is_empty())
        .map(|n| n.parse().unwrap_or(u64::MAX))
        .collect();
    (numbers, end < version.len())
}

/// Whether `latest` comes after `current`. Works for the versions of every
/// system: numbers first, then a preview comes before the version itself.
#[must_use]
pub fn is_newer(latest: &str, current: &str) -> bool {
    let ((a, preview_a), (b, preview_b)) = (numbers(latest), numbers(current));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let at = |list: &[u64], i: usize| list.get(i).copied().unwrap_or(0);
    let order = (0..a.len().max(b.len()))
        .map(|i| at(&a, i).cmp(&at(&b, i)))
        .find(|o| *o != Ordering::Equal)
        .unwrap_or(Ordering::Equal);
    match order {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => preview_b && !preview_a,
    }
}

#[cfg(test)]
mod tests;
