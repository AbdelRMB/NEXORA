//! Links to GitHub open in the browser only after a confirmation that
//! shows the address: content from GitHub never opens anything by itself.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use gpui::{App, Global};

/// The address waiting for the confirmation; the shell shows it. Read
/// through the cell: changing the global itself notifies its observers.
#[derive(Debug, Default)]
pub(crate) struct PendingLink(pub(crate) Rc<RefCell<Option<String>>>);

impl PendingLink {
    /// Takes the address waiting, if any.
    pub(crate) fn take(cx: &App) -> Option<String> {
        cx.try_global::<Self>().and_then(|p| p.0.borrow_mut().take())
    }
}

impl Global for PendingLink {}

/// Whether `url` is an https link to GitHub (`github.com` or a subdomain),
/// without credentials nor port.
pub(crate) fn is_github_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains(['@', ':', '\\']) {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    host == "github.com" || host.ends_with(".github.com")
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
        let cell = cx
            .try_global::<PendingLink>()
            .map_or_else(Default::default, |p| p.0.clone());
        *cell.borrow_mut() = Some(url.to_string());
        // Setting the global again notifies the shell, once.
        cx.set_global(PendingLink(cell));
    } else {
        tracing::warn!("ignored a link that does not lead to GitHub");
    }
}

#[cfg(test)]
mod tests {
    use super::is_github_url;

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
