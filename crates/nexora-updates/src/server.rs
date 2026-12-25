//! The update server: the manifest of a channel and the installers next
//! to it. HTTPS only (plain HTTP to `localhost` for tests), no redirect.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use nexora_core::{AppError, ErrorCode};
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::catalogue;
use crate::manifest::{self, Channel, Installer, MAX_MANIFEST};

/// Longest wait for an answer.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Read buffer of a download.
const CHUNK: usize = 64 * 1024;

fn unavailable(cause: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::UpdateUnavailable).with_cause(cause.to_string())
}

fn invalid(reason: &str) -> AppError {
    AppError::new(ErrorCode::UpdateInvalid).param("reason", reason)
}

/// Whether `url` may be an update server: `https://host…`, or
/// `http://localhost`, `http://127.0.0.1`, `http://[::1]` (tests).
#[must_use]
pub fn valid_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("https://") {
        return rest.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && !rest.contains('@');
    }
    let Some(rest) = lower.strip_prefix("http://") else {
        return false;
    };
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        rest.strip_prefix(host)
            .is_some_and(|after| after.is_empty() || after.starts_with(':') || after.starts_with('/'))
    })
}

/// A download in progress: bytes received and total.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64);

/// The update server of the build.
pub struct Server {
    base: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Server {
    /// The server at `url`.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` for an address that is not HTTPS.
    pub fn new(url: &str) -> Result<Self, AppError> {
        if !valid_url(url) {
            return Err(AppError::new(ErrorCode::InvalidArgument).param("field", "url"));
        }
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(TIMEOUT))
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
            base: url.trim().trim_end_matches('/').to_string(),
            agent,
        })
    }

    fn url(&self, file: &str) -> String {
        format!("{}/{file}", self.base)
    }

    /// The manifest of `channel`, unchecked (see [`manifest::open`]);
    /// `None` when the server has none (`404`: nothing published on this
    /// channel yet, such as the stable one before the first release).
    ///
    /// # Errors
    ///
    /// `UPDATE_UNAVAILABLE` (network, server error), `UPDATE_INVALID`
    /// (too large).
    pub fn manifest(&self, channel: Channel) -> Result<Option<Vec<u8>>, AppError> {
        self.small(channel.manifest_file(), MAX_MANIFEST)
    }

    /// The catalogue of extensions, unchecked (see [`catalogue::open`]);
    /// `None` when the server has none.
    ///
    /// # Errors
    ///
    /// As [`Server::manifest`].
    pub fn catalogue(&self) -> Result<Option<Vec<u8>>, AppError> {
        self.small(catalogue::FILE, catalogue::MAX_CATALOGUE)
    }

    /// The catalogue of the extensions accepted on the site, as
    /// [`Server::catalogue`].
    ///
    /// # Errors
    ///
    /// As [`Server::manifest`].
    pub fn community(&self) -> Result<Option<Vec<u8>>, AppError> {
        self.small(catalogue::COMMUNITY_FILE, catalogue::MAX_CATALOGUE)
    }

    /// The file of an extension, once its size and fingerprint match.
    ///
    /// # Errors
    ///
    /// `UPDATE_UNAVAILABLE`, `UPDATE_INVALID`.
    pub fn extension(&self, file: &Installer) -> Result<Vec<u8>, AppError> {
        if !manifest::plain_name(&file.file, ".dwx") || file.size > catalogue::MAX_EXTENSION {
            return Err(invalid("file"));
        }
        let bytes = self
            .small(&file.file, file.size)?
            .ok_or_else(|| unavailable("status 404"))?;
        if bytes.len() as u64 != file.size || hex::encode(Sha256::digest(&bytes)) != file.sha256 {
            return Err(invalid("sha256"));
        }
        Ok(bytes)
    }

    /// A file of `max` bytes at most, in memory; `None`: not there.
    fn small(&self, file: &str, max: u64) -> Result<Option<Vec<u8>>, AppError> {
        let mut response = self
            .agent
            .get(&self.url(file))
            .header("Cache-Control", "no-cache")
            .call()
            .map_err(unavailable)?;
        if response.status() == 404 {
            return Ok(None);
        }
        if response.status() != 200 {
            return Err(unavailable(format!("status {}", response.status())));
        }
        response
            .body_mut()
            .with_config()
            .limit(max)
            .read_to_vec()
            .map(Some)
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => invalid("size"),
                e => unavailable(e),
            })
    }

    /// Downloads `installer` into `dir` and returns its path once its size
    /// and fingerprint match. A partial download (`<file>.part`) resumes;
    /// a finished one is reused. `cancelled` is polled between chunks.
    ///
    /// # Errors
    ///
    /// `UPDATE_UNAVAILABLE`, `UPDATE_INVALID` (the file is deleted),
    /// `CANCELLED`, `INTERNAL` (disk).
    pub fn download(
        &self,
        installer: &Installer,
        dir: &Path,
        progress: Progress<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<PathBuf, AppError> {
        if !manifest::valid_file_name(&installer.file) {
            return Err(invalid("file"));
        }
        fs::create_dir_all(dir).map_err(io)?;
        let done = dir.join(&installer.file);
        if done.is_file() && matches(&done, installer)? {
            progress(installer.size, installer.size);
            return Ok(done);
        }
        let part = dir.join(format!("{}.part", installer.file));
        let mut have = fs::metadata(&part).map_or(0, |m| m.len());
        if have > installer.size {
            fs::remove_file(&part).map_err(io)?;
            have = 0;
        }
        if have < installer.size {
            self.fetch(installer, &part, have, progress, cancelled)?;
        }
        if !matches(&part, installer)? {
            let _ = fs::remove_file(&part);
            return Err(invalid("sha256"));
        }
        fs::rename(&part, &done).map_err(io)?;
        Ok(done)
    }

    fn fetch(
        &self,
        installer: &Installer,
        part: &Path,
        have: u64,
        progress: Progress<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), AppError> {
        let mut request = self.agent.get(&self.url(&installer.file));
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let mut response = request.call().map_err(unavailable)?;
        let (mut file, mut received) = match response.status().as_u16() {
            206 if have > 0 => (OpenOptions::new().append(true).open(part).map_err(io)?, have),
            200 => (File::create(part).map_err(io)?, 0),
            status => return Err(unavailable(format!("status {status}"))),
        };
        let mut reader = response
            .body_mut()
            .with_config()
            .limit(installer.size - received + 1)
            .reader();
        let mut buffer = vec![0; CHUNK];
        loop {
            if cancelled() {
                return Err(AppError::new(ErrorCode::Cancelled));
            }
            let n = reader.read(&mut buffer).map_err(unavailable)?;
            if n == 0 {
                break;
            }
            received += n as u64;
            if received > installer.size {
                drop(file);
                let _ = fs::remove_file(part);
                return Err(invalid("size"));
            }
            file.write_all(&buffer[..n]).map_err(io)?;
            progress(received, installer.size);
        }
        file.sync_all().map_err(io)?;
        if received < installer.size {
            return Err(unavailable("download interrupted"));
        }
        Ok(())
    }
}

fn io(e: std::io::Error) -> AppError {
    AppError::internal(e)
}

/// Whether the file at `path` has the size and fingerprint of `installer`.
///
/// # Errors
///
/// `INTERNAL` (disk).
pub fn matches(path: &Path, installer: &Installer) -> Result<bool, AppError> {
    if fs::metadata(path).map_err(io)?.len() != installer.size {
        return Ok(false);
    }
    Ok(sha256_file(path)? == installer.sha256)
}

/// SHA-256 of a file, in lower-case hexadecimal.
///
/// # Errors
///
/// `INTERNAL` (disk).
pub fn sha256_file(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path).map_err(io)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        let n = file.read(&mut buffer).map_err(io)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
