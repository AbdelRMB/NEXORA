//! Links to GitHub open in the browser only after a confirmation that
//! shows the address: content from GitHub never opens anything by itself.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use gpui::{App, Global};
use nexora_i18n::{Msg, msg};

/// An address to open and why it opens in the browser.
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub(crate) url: String,
    pub(crate) about: Msg,
}

/// The address waiting for the confirmation; the shell shows it. Read
/// through the cell: changing the global itself notifies its observers.
#[derive(Debug, Default)]
pub(crate) struct PendingLink(pub(crate) Rc<RefCell<Option<Link>>>);

impl PendingLink {
    /// Takes the address waiting, if any.
    pub(crate) fn take(cx: &App) -> Option<Link> {
        cx.try_global::<Self>().and_then(|p| p.0.borrow_mut().take())
    }
}

impl Global for PendingLink {}

/// Whether `url` is an https link to GitHub (`github.com`, the server in use,
/// or a subdomain), without credentials nor port.
pub(crate) fn is_github_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains(['@', ':', '\\']) {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    host == "github.com" || host.ends_with(".github.com") || nexora_core::github_host::current().owns(&host)
}

/// Whether `url` is an http or https address with a host, without
/// credentials nor anything a browser would read in another way.
pub(crate) fn is_web_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '"' | '<' | '>');
    url.len() <= 2048
        && !url.contains(odd)
        && !authority.contains('@')
        && !authority.is_empty()
        && !authority.starts_with([':', '.'])
}

/// `text` as a part of a URL path: everything but the unreserved
/// characters and `/` is escaped.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Asks before opening `url` in the browser; anything but a GitHub link is
/// ignored.
pub(crate) fn open(url: &str, cx: &mut App) {
    if is_github_url(url) {
        ask(url, msg!("github-external-description"), cx);
    } else {
        tracing::warn!("ignored a link that does not lead to GitHub");
    }
}

/// Asks before opening a web address chosen by the user (a shortcut).
pub(crate) fn open_web(url: &str, cx: &mut App) {
    if is_web_url(url) {
        ask(url, msg!("github-external-web"), cx);
    }
}

fn ask(url: &str, about: Msg, cx: &mut App) {
    let cell = cx
        .try_global::<PendingLink>()
        .map_or_else(Default::default, |p| p.0.clone());
    *cell.borrow_mut() = Some(Link {
        url: url.to_string(),
        about,
    });
    // Setting the global again notifies the shell, once.
    cx.set_global(PendingLink(cell));
}

#[cfg(test)]
mod tests {
    use super::{is_github_url, is_web_url};

    #[test]
    fn only_https_links_to_github_are_opened() {
        assert!(is_github_url("https://github.com/owner/repo"));
        assert!(is_github_url("https://GitHub.com/owner/repo?tab=1"));
        assert!(is_github_url("https://docs.github.com/en"));
        assert!(!is_github_url("http://github.com/owner/repo"));
        assert!(!is_github_url("https://github.com.evil.example/"));
        assert!(!is_github_url("https://evilgithub.com/"));
        assert!(!is_github_url("https://user:pass@github.com/"));
        assert!(!is_github_url("https://github.com:8443/"));
        assert!(!is_github_url("javascript:alert(1)"));
        assert!(!is_github_url("file:///C:/"));
    }

    #[test]
    fn a_shortcut_opens_web_addresses_only() {
        for url in [
            "https://example.com",
            "http://localhost:3000/a?b=1#c",
            "https://exemple.fr/é",
        ] {
            assert!(is_web_url(url), "{url}");
        }
        for url in [
            "",
            "example.com",
            "https://",
            "https:///path",
            "https://user:pass@example.com",
            "https://example.com/a b",
            "https://example.com\\@evil.example",
            "file:///C:/Windows",
            "javascript:alert(1)",
            "ms-settings:privacy",
        ] {
            assert!(!is_web_url(url), "{url}");
        }
    }

    proptest::proptest! {
        /// Whatever the address, an accepted one is https on github.com.
        #[test]
        fn fuzz_only_github_addresses_are_accepted(
            url in proptest::prop_oneof![
                proptest::prelude::any::<String>(),
                "(https?|HTTPS|javascript|file)://([a-z@:.\\\\]{0,12})?(github\\.com|GitHub\\.com|evil\\.example)(\\.[a-z]{1,5})?(:[0-9]{1,4})?(/[ -~]{0,20})?",
            ]
        ) {
            if is_github_url(&url) {
                let lower = url.to_ascii_lowercase();
                let rest = lower.strip_prefix("https://");
                proptest::prop_assert!(rest.is_some());
                let authority = rest.unwrap_or_default().split(['/', '?', '#']).next().unwrap_or_default();
                proptest::prop_assert!(authority == "github.com" || authority.ends_with(".github.com"));
            }
        }
    }
}
