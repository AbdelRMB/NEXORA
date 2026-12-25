//! The GitHub server NEXORA works with: github.com, a company on
//! `ghe.com` (GitHub Enterprise Cloud with data residency) or a GitHub
//! Enterprise Server. One per copy of NEXORA, chosen before anything else
//! starts, and the same until it ends: a token never leaves for another
//! server.

use std::sync::OnceLock;

/// The public server.
const PUBLIC: &str = "github.com";
/// The domain of the companies on GitHub Enterprise Cloud.
const COMPANIES: &str = ".ghe.com";

/// A GitHub server, by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitHubHost {
    name: String,
}

impl Default for GitHubHost {
    fn default() -> Self {
        Self { name: PUBLIC.into() }
    }
}

static CURRENT: OnceLock<GitHubHost> = OnceLock::new();

/// Chooses the server, once, when the application starts; `false` when it
/// was already chosen or used.
pub fn choose(host: GitHubHost) -> bool {
    CURRENT.set(host).is_ok()
}

/// The server in use.
pub fn current() -> &'static GitHubHost {
    CURRENT.get_or_init(GitHubHost::default)
}

impl GitHubHost {
    /// The server `text` names: its name or its address, over HTTPS and
    /// without a port. An empty text is github.com.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_ascii_lowercase();
        let name = text.strip_prefix("https://").unwrap_or(&text);
        let name = name.strip_suffix('/').unwrap_or(name);
        if matches!(name, "" | PUBLIC | "www.github.com" | "api.github.com") {
            return Some(Self::default());
        }
        let label = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c == '-' || c.is_ascii_alphanumeric())
        };
        // `example.com` can be a server, `github` alone could be anything on
        // the network; other names of GitHub are not servers.
        let valid = name.len() <= 253
            && name.contains('.')
            && name.split('.').all(label)
            && !name.ends_with(".github.com");
        valid.then(|| Self { name: name.into() })
    }

    /// Whether it is github.com.
    #[must_use]
    pub fn is_public(&self) -> bool {
        self.name == PUBLIC
    }

    /// Its name, in lower case.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The address of its pages, without a final `/`.
    #[must_use]
    pub fn web(&self) -> String {
        format!("https://{}", self.name)
    }

    /// The address of a page, whose `path` has no first `/`.
    #[must_use]
    pub fn page(&self, path: &str) -> String {
        format!("https://{}/{path}", self.name)
    }

    /// What follows the server in the address of one of its pages.
    #[must_use]
    pub fn path_of<'a>(&self, page: &'a str) -> Option<&'a str> {
        page.strip_prefix("https://")?
            .strip_prefix(self.name.as_str())?
            .strip_prefix('/')
    }

    /// The address of its REST API.
    #[must_use]
    pub fn api(&self) -> String {
        if self.is_public() || self.name.ends_with(COMPANIES) {
            format!("https://api.{}", self.name)
        } else {
            format!("https://{}/api/v3", self.name)
        }
    }

    /// Whether `host` is this server, under any of the names Git uses.
    #[must_use]
    pub fn is(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        host == self.name
            || (self.is_public() || self.name.ends_with(COMPANIES))
                && ["www.", "ssh."]
                    .iter()
                    .any(|p| host.strip_prefix(p) == Some(self.name.as_str()))
    }

    /// Whether `host` is this server or one of its own names below it.
    #[must_use]
    pub fn owns(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        host == self.name
            || host
                .strip_suffix(self.name.as_str())
                .is_some_and(|h| h.ends_with('.'))
    }

    /// The domain of the private addresses it gives to its users.
    #[must_use]
    pub fn no_reply(&self) -> String {
        format!("users.noreply.{}", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_has_a_name_and_nothing_else() {
        for public in ["", " github.com ", "https://GitHub.com/", "www.github.com"] {
            assert!(GitHubHost::parse(public).unwrap().is_public(), "{public:?}");
        }
        let server = GitHubHost::parse("https://Git.Example.com/").unwrap();
        assert_eq!((server.name(), server.is_public()), ("git.example.com", false));
        for wrong in [
            "github",
            "http://git.example.com",
            "git.example.com:8443",
            "git.example.com/octo",
            "user@git.example.com",
            "git..example.com",
            "-git.example.com",
            "gist.github.com",
            "git.example.com\\x",
            "git example.com",
        ] {
            assert_eq!(GitHubHost::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn each_kind_of_server_has_its_addresses() {
        let of = |name| GitHubHost::parse(name).unwrap();
        assert_eq!(of("").api(), "https://api.github.com");
        assert_eq!(of("octo.ghe.com").api(), "https://api.octo.ghe.com");
        assert_eq!(of("git.example.com").api(), "https://git.example.com/api/v3");
        assert_eq!(of("git.example.com").page("a/b"), "https://git.example.com/a/b");
        assert_eq!(of("octo.ghe.com").no_reply(), "users.noreply.octo.ghe.com");
    }

    #[test]
    fn only_the_pages_and_names_of_the_server_are_its_own() {
        let server = GitHubHost::parse("git.example.com").unwrap();
        assert_eq!(server.path_of("https://git.example.com/a/b"), Some("a/b"));
        assert_eq!(server.path_of("https://git.example.com.evil.test/a"), None);
        assert_eq!(server.path_of("http://git.example.com/a"), None);
        assert!(server.is("GIT.example.com") && !server.is("ssh.git.example.com"));
        assert!(GitHubHost::default().is("ssh.github.com"));
        assert!(server.owns("pages.git.example.com"));
        assert!(!server.owns("evilgit.example.com") && !server.owns("example.com"));
    }
}
