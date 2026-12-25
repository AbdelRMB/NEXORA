//! Links that open a page of NEXORA from another program:
//! `nexora://projects/<id>/git`, `nexora://settings/general`.
//!
//! A link only shows a page: it never runs, changes nor reads anything
//! else. It comes from anywhere, so only the paths [`Route::parse`] knows
//! are followed.

use std::path::Path;

use crate::nav::Route;

/// The scheme the installer registers.
pub const SCHEME: &str = "nexora";
/// The argument before a link on the command line.
pub const OPEN: &str = "--open";
/// The only argument of the clean-up run by the uninstaller.
pub const ERASE: &str = "--uninstall-cleanup";
/// The page asked to the running application, in its data folder.
const REQUEST: &str = "open.request";
/// Longer links are not read.
const MAX_LINK: usize = 256;

/// What the command line asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Only start.
    Start,
    /// Start on this page, or show it in the running application.
    Open(Route),
    /// Delete the data of the user, then end.
    Erase,
}

impl Order {
    /// Reads the arguments, without the name of the program. After
    /// [`OPEN`], nothing is an option: a link that would hold a quote
    /// cannot add one.
    #[must_use]
    pub fn of(args: &[String]) -> Self {
        match args {
            [only] if only == ERASE => Order::Erase,
            [first, link, ..] if first == OPEN => parse(link).map_or(Order::Start, Order::Open),
            _ => Order::Start,
        }
    }
}

/// The page of a link; `None` for anything else.
#[must_use]
pub fn parse(link: &str) -> Option<Route> {
    if link.len() > MAX_LINK {
        return None;
    }
    let (scheme, path) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    Route::parse(&format!("/{}", path.trim_end_matches('/')))
}

/// The link to a page.
#[must_use]
pub fn of(route: Route) -> String {
    format!("{SCHEME}:/{}", route.path())
}

/// Leaves the page to show for the running application, woken up next.
pub fn leave(data: &Path, route: Route) {
    let written = std::fs::create_dir_all(data).and_then(|()| std::fs::write(data.join(REQUEST), of(route)));
    if let Err(e) = written {
        tracing::warn!(error = %e, "link not passed on");
    }
}

/// The page left by [`leave`], once.
#[must_use]
pub fn take(data: &Path) -> Option<Route> {
    let file = data.join(REQUEST);
    let link = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(file);
    parse(&link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{Page, ProjectTab};

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn a_link_shows_a_page() {
        let id = uuid::Uuid::from_u128(7);
        for route in [
            Route::of(Page::Tasks),
            Route::of(Page::Settings),
            Route::Repositories,
            Route::Project(id, ProjectTab::Overview),
            Route::Project(id, ProjectTab::Git),
        ] {
            assert_eq!(parse(&of(route)), Some(route), "{}", of(route));
        }
        // Browsers add a slash after what they take for a host.
        assert_eq!(parse("NEXORA://tasks/"), Some(Route::of(Page::Tasks)));
    }

    #[test]
    fn anything_else_is_ignored() {
        let long = format!("nexora://tasks/{}", "a".repeat(400));
        for link in [
            "",
            "tasks",
            "https://tasks",
            "nexora:tasks",
            "nexora://",
            "nexora://unknown",
            "nexora://projects/../settings",
            "nexora://projects/C:/Windows",
            "nexora://settings/general?run=1",
            &long,
        ] {
            assert_eq!(parse(link), None, "{link}");
        }
    }

    #[test]
    fn a_link_never_adds_an_order() {
        assert_eq!(Order::of(&[]), Order::Start);
        assert_eq!(Order::of(&args(&["--after-pid", "12"])), Order::Start);
        assert_eq!(
            Order::of(&args(&[OPEN, "nexora://tasks"])),
            Order::Open(Route::of(Page::Tasks))
        );
        // `nexora://x" --uninstall-cleanup "`, not escaped by its sender.
        for injected in [
            args(&[OPEN, "nexora://x", ERASE]),
            args(&[OPEN, ERASE]),
            args(&[ERASE, "x"]),
        ] {
            assert_eq!(Order::of(&injected), Order::Start, "{injected:?}");
        }
        assert_eq!(Order::of(&args(&[ERASE])), Order::Erase);
    }

    #[test]
    fn the_running_application_reads_the_page_once() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        assert_eq!(take(&data), None);
        leave(&data, Route::of(Page::Notes));
        assert_eq!(take(&data), Some(Route::of(Page::Notes)));
        assert_eq!(take(&data), None);
        std::fs::write(data.join(REQUEST), "nexora://../x").unwrap();
        assert_eq!(take(&data), None);
    }
}
