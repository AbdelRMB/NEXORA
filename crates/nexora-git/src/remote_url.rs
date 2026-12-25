//! Git remote URLs, parsed without any network access: the hosting
//! service, the owner and the name of the repository, and the URL without
//! credentials.

use std::fmt;
use std::net::IpAddr;

/// The hosting service of a remote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Provider {
    /// github.com, or GitHub Enterprise (see [`Remote::enterprise`]).
    GitHub,
    /// gitlab.com.
    GitLab,
    /// bitbucket.org.
    Bitbucket,
    /// Azure DevOps.
    Azure,
    /// Self-hosted or unknown forge.
    #[default]
    Other,
    /// A path on this machine.
    Local,
}

impl Provider {
    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Provider::GitHub => "github",
            Provider::GitLab => "gitlab",
            Provider::Bitbucket => "bitbucket",
            Provider::Azure => "azure",
            Provider::Other => "other",
            Provider::Local => "local",
        }
    }
}

/// A parsed remote URL.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remote {
    /// Hosting service.
    pub provider: Provider,
    /// Another GitHub Enterprise host (`*.ghe.com`) than the one in use:
    /// recognised only.
    pub enterprise: bool,
    /// Lower case, without port (`github.com`).
    pub host: String,
    /// As written; `group/subgroup` on GitLab.
    pub owner: String,
    /// Without `.git`.
    pub name: String,
    /// The URL without any password or token. SSH user names (`git@`) are
    /// kept: they are not secrets.
    pub sanitized: String,
}

impl Remote {
    /// Identifies the repository whatever the URL form: `host/owner/name`
    /// in lower case; empty when the owner or the name is unknown.
    #[must_use]
    pub fn key(&self) -> String {
        if self.owner.is_empty() || self.name.is_empty() {
            return String::new();
        }
        format!("{}/{}/{}", self.host, self.owner, self.name).to_lowercase()
    }

    /// Whether the remote is a repository on github.com, or on the server in
    /// use.
    #[must_use]
    pub fn is_github(&self) -> bool {
        self.provider == Provider::GitHub
            && !self.enterprise
            && !self.owner.is_empty()
            && !self.name.is_empty()
    }
}

/// A string that is not a remote URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidUrl;

impl fmt::Display for InvalidUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid remote URL")
    }
}

impl std::error::Error for InvalidUrl {}

const MAX_LENGTH: usize = 2048;

/// Parses a remote URL in any form Git accepts: scheme URLs (https, http,
/// git, ssh, git+ssh), scp-like `user@host:path` and local paths.
///
/// # Errors
///
/// [`InvalidUrl`] for anything else.
pub fn parse(raw: &str) -> Result<Remote, InvalidUrl> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_LENGTH || raw.chars().any(|c| c < ' ' || c == '\x7f') {
        return Err(InvalidUrl);
    }
    if is_local(raw) {
        return Ok(Remote {
            provider: Provider::Local,
            sanitized: raw.to_string(),
            ..Remote::default()
        });
    }
    if let Some((scheme, _)) = raw.split_once("://")
        && !scheme.contains(['/', '@', ':'])
    {
        return parse_url(raw);
    }
    parse_scp(raw)
}

/// Paths: `/srv/repo`, `./repo`, `C:\repo`, `C:/repo`, `\\server\share`,
/// `file://…`, and anything without a colon.
fn is_local(raw: &str) -> bool {
    if raw.to_lowercase().starts_with("file://") || raw.starts_with(['/', '.', '\\', '~']) {
        return true;
    }
    let b = raw.as_bytes();
    if b.len() >= 2
        && b[1] == b':'
        && b[0].is_ascii_alphabetic()
        && (b.len() == 2 || b[2] == b'\\' || b[2] == b'/')
    {
        return true;
    }
    // "host:path" is not local.
    !raw.contains(':')
}

fn parse_url(raw: &str) -> Result<Remote, InvalidUrl> {
    let (scheme, rest) = raw.split_once("://").ok_or(InvalidUrl)?;
    let scheme_lower = scheme.to_lowercase();
    if !matches!(
        scheme_lower.as_str(),
        "https" | "http" | "git" | "ssh" | "git+ssh" | "ssh+git" | "ftp" | "ftps"
    ) {
        return Err(InvalidUrl);
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (user, host_port) = match authority.rfind('@') {
        Some(at) => (Some(&authority[..at]), &authority[at + 1..]),
        None => (None, authority),
    };
    let host = split_host(host_port)?;
    let host_lower = host.to_lowercase();
    if !valid_host(&host_lower) {
        return Err(InvalidUrl);
    }
    // HTTP credentials ("https://token@host") are never kept. The user of an
    // SSH URL is not a secret, its password would be.
    let kept_user = match user {
        Some(_) if scheme_lower.starts_with("http") || scheme_lower.starts_with("ftp") => None,
        Some(u) => Some(u.split(':').next().unwrap_or_default()),
        None => None,
    };
    let path = tail.split(['?', '#']).next().unwrap_or_default();
    let mut remote = classify(&host_lower, path);
    remote.sanitized = match kept_user {
        Some(u) => format!("{scheme}://{u}@{host_port}{tail}"),
        None => format!("{scheme}://{host_port}{tail}"),
    };
    Ok(remote)
}

/// The host of `host[:port]` or `[ipv6][:port]`; the port must be digits.
fn split_host(host_port: &str) -> Result<&str, InvalidUrl> {
    if let Some(rest) = host_port.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or(InvalidUrl)?;
        return match after.strip_prefix(':') {
            Some(port) if !port.chars().all(|c| c.is_ascii_digit()) => Err(InvalidUrl),
            None if !after.is_empty() => Err(InvalidUrl),
            _ => Ok(host),
        };
    }
    match host_port.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => Ok(host),
        Some(_) => Err(InvalidUrl),
        None => Ok(host_port),
    }
}

/// `[user@]host:path`.
fn parse_scp(raw: &str) -> Result<Remote, InvalidUrl> {
    let (host_part, path) = raw.split_once(':').ok_or(InvalidUrl)?;
    if path.is_empty() {
        return Err(InvalidUrl);
    }
    let host_part = match host_part.rfind('@') {
        Some(at) => {
            // Never keep a password.
            if host_part[..at].contains(':') {
                return Err(InvalidUrl);
            }
            &host_part[at + 1..]
        }
        None => host_part,
    };
    let host = host_part.trim_matches(['[', ']']).to_lowercase();
    if !valid_host(&host) || host_part.contains('/') {
        return Err(InvalidUrl);
    }
    let mut remote = classify(&host, path);
    remote.sanitized = raw.to_string();
    Ok(remote)
}

fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && label
                .chars()
                .all(|c| c == '-' || c == '_' || c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

/// The provider, owner and name from the host and the path.
fn classify(host: &str, path: &str) -> Remote {
    let mut segments = split_path(path);
    let mut r = Remote {
        provider: Provider::Other,
        host: host.to_string(),
        ..Remote::default()
    };
    let server = nexora_core::github_host::current();
    match host {
        h if !server.is_public() && server.is(h) => {
            r.provider = Provider::GitHub;
            r.host = server.name().to_string();
            if let [owner, name] = segments.as_slice() {
                r.owner.clone_from(owner);
                r.name.clone_from(name);
            }
            return r;
        }
        "github.com" | "www.github.com" | "ssh.github.com" => {
            r.provider = Provider::GitHub;
            r.host = "github.com".to_string();
            if let [owner, name] = segments.as_slice() {
                r.owner.clone_from(owner);
                r.name.clone_from(name);
            }
            return r;
        }
        h if h.ends_with(".ghe.com") => {
            r.provider = Provider::GitHub;
            r.enterprise = true;
            if let [owner, name] = segments.as_slice() {
                r.owner.clone_from(owner);
                r.name.clone_from(name);
            }
            return r;
        }
        "gitlab.com" | "www.gitlab.com" | "altssh.gitlab.com" => {
            r.provider = Provider::GitLab;
            r.host = "gitlab.com".to_string();
        }
        "bitbucket.org" | "www.bitbucket.org" | "altssh.bitbucket.org" => {
            r.provider = Provider::Bitbucket;
            r.host = "bitbucket.org".to_string();
        }
        h if h == "dev.azure.com"
            || h == "ssh.dev.azure.com"
            || h == "vs-ssh.visualstudio.com"
            || h.ends_with(".visualstudio.com") =>
        {
            r.provider = Provider::Azure;
            segments = azure_segments(segments);
        }
        _ => {}
    }
    if let Some((name, owner)) = segments.split_last()
        && !owner.is_empty()
    {
        r.owner = owner.join("/");
        r.name.clone_from(name);
    }
    r
}

fn split_path(path: &str) -> Vec<String> {
    let mut segments: Vec<String> = path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if let Some(last) = segments.last_mut() {
        let trimmed = last.strip_suffix(".git").unwrap_or(last).to_string();
        if trimmed.is_empty() {
            return Vec::new();
        }
        *last = trimmed;
    }
    segments
}

/// Removes the `_git` and `v3` markers of Azure DevOps URLs:
/// `dev.azure.com/org/project/_git/repo`,
/// `ssh.dev.azure.com:v3/org/project/repo`.
fn azure_segments(segments: Vec<String>) -> Vec<String> {
    segments
        .into_iter()
        .enumerate()
        .filter(|(i, s)| s != "_git" && !(*i == 0 && s == "v3"))
        .map(|(_, s)| s)
        .collect()
}
