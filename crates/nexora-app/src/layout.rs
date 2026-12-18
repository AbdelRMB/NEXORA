//! The layout of the main window, saved in `layout.json`: the order and
//! visibility of the sidebar entries, the size and state of the panels and
//! the last route. A missing or damaged file gives the default layout.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::nav::{Page, Route};

/// Width of the sidebar reduced to its icons.
pub const SIDEBAR_COLLAPSED: f32 = 48.0;

/// Bounds of a panel, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Size at the first start.
    pub default: f32,
    /// Smallest size when open.
    pub min: f32,
    /// Largest size.
    pub max: f32,
}

/// The sidebar.
pub const SIDEBAR: Bounds = Bounds {
    default: 208.0,
    min: 160.0,
    max: 360.0,
};
/// The bottom panel (terminals).
pub const BOTTOM: Bounds = Bounds {
    default: 260.0,
    min: 120.0,
    max: 640.0,
};
/// The details panel, on the right.
pub const RIGHT: Bounds = Bounds {
    default: 320.0,
    min: 240.0,
    max: 480.0,
};

/// Size and state of a panel.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// Size when open.
    pub size: f32,
    /// Closed (the sidebar keeps its icons).
    pub collapsed: bool,
}

impl Panel {
    fn clamped(self, bounds: Bounds) -> Self {
        let size = if self.size.is_finite() {
            self.size.clamp(bounds.min, bounds.max)
        } else {
            bounds.default
        };
        Self { size, ..self }
    }
}

/// The saved layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    /// Identifiers of the sidebar entries, in order.
    pub order: Vec<String>,
    /// Identifiers of the hidden entries.
    pub hidden: Vec<String>,
    /// The sidebar.
    pub sidebar: Panel,
    /// The bottom panel.
    pub bottom: Panel,
    /// The details panel.
    pub right: Panel,
    /// The route reopened at the next start.
    pub route: String,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: Page::ALL.iter().map(|p| p.id().to_string()).collect(),
            hidden: Vec::new(),
            sidebar: Panel {
                size: SIDEBAR.default,
                collapsed: false,
            },
            bottom: Panel {
                size: BOTTOM.default,
                collapsed: true,
            },
            right: Panel {
                size: RIGHT.default,
                collapsed: true,
            },
            route: Route::default().path(),
        }
    }
}

impl Layout {
    /// Reads the layout file; the default layout when it is missing or
    /// unreadable.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice::<Layout>(&data).ok())
            .unwrap_or_default()
            .normalized()
    }

    /// Writes the layout file atomically.
    ///
    /// # Errors
    ///
    /// I/O errors.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Keeps the known entries once each and appends the entries added by a
    /// newer version; never hides a locked entry; keeps the sizes in their
    /// bounds and the route valid.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        let mut order: Vec<String> = Vec::new();
        for id in self
            .order
            .iter()
            .map(String::as_str)
            .chain(Page::ALL.iter().map(|p| p.id()))
        {
            if Page::from_id(id).is_some() && !order.iter().any(|o| o == id) {
                order.push(id.to_string());
            }
        }
        self.order = order;
        let mut hidden: Vec<String> = Vec::new();
        for id in &self.hidden {
            if Page::from_id(id).is_some_and(|p| !p.locked()) && !hidden.contains(id) {
                hidden.push(id.clone());
            }
        }
        self.hidden = hidden;
        self.sidebar = self.sidebar.clamped(SIDEBAR);
        self.bottom = self.bottom.clamped(BOTTOM);
        self.right = self.right.clamped(RIGHT);
        if Route::parse(&self.route).is_none() {
            self.route = Route::default().path();
        }
        self
    }

    /// Every entry, in the order of the sidebar.
    #[must_use]
    pub fn entries(&self) -> Vec<Page> {
        self.order.iter().filter_map(|id| Page::from_id(id)).collect()
    }

    /// The entries shown in the sidebar, in order.
    #[must_use]
    pub fn visible(&self) -> Vec<Page> {
        self.entries()
            .into_iter()
            .filter(|p| !self.is_hidden(*p))
            .collect()
    }

    /// Whether `page` is hidden.
    #[must_use]
    pub fn is_hidden(&self, page: Page) -> bool {
        self.hidden.iter().any(|h| h == page.id())
    }

    /// Hides or shows an entry; a locked entry stays visible.
    pub fn set_hidden(&mut self, page: Page, hidden: bool) {
        if page.locked() {
            return;
        }
        self.hidden.retain(|h| h != page.id());
        if hidden {
            self.hidden.push(page.id().to_string());
        }
    }

    /// Moves an entry to the position of another.
    pub fn move_entry(&mut self, page: Page, to: Page) {
        let (Some(from), Some(target)) = (self.position(page), self.position(to)) else {
            return;
        };
        let id = self.order.remove(from);
        self.order.insert(target, id);
    }

    /// Moves an entry one step up (`-1`) or down (`1`).
    pub fn shift_entry(&mut self, page: Page, step: isize) {
        let Some(from) = self.position(page) else {
            return;
        };
        let Some(to) = from.checked_add_signed(step).filter(|t| *t < self.order.len()) else {
            return;
        };
        self.order.swap(from, to);
    }

    fn position(&self, page: Page) -> Option<usize> {
        self.order.iter().position(|id| id == page.id())
    }

    /// The default order with every entry shown.
    pub fn reset_sidebar(&mut self) {
        let defaults = Layout::default();
        self.order = defaults.order;
        self.hidden = defaults.hidden;
    }

    /// The route to reopen.
    #[must_use]
    pub fn route(&self) -> Route {
        Route::parse(&self.route).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_order_keeps_known_entries_and_gets_the_new_ones() {
        let layout = Layout {
            order: vec!["notes".into(), "gone".into(), "dashboard".into(), "notes".into()],
            hidden: vec!["settings".into(), "tasks".into(), "gone".into()],
            ..Layout::default()
        }
        .normalized();
        assert_eq!(layout.order.len(), Page::ALL.len());
        assert_eq!(&layout.order[..2], ["notes", "dashboard"]);
        assert_eq!(layout.hidden, ["tasks"], "settings can never be hidden");
        assert!(!layout.visible().contains(&Page::Tasks));
        assert!(layout.visible().contains(&Page::Settings));
    }

    #[test]
    fn entries_move_and_hide() {
        let mut layout = Layout::default();
        layout.move_entry(Page::Notes, Page::Dashboard);
        assert_eq!(layout.entries()[0], Page::Notes);
        layout.shift_entry(Page::Notes, 1);
        assert_eq!(layout.entries()[..2], [Page::Dashboard, Page::Notes]);
        layout.shift_entry(Page::Dashboard, -1);
        assert_eq!(
            layout.entries()[0],
            Page::Dashboard,
            "the first entry stays first"
        );
        layout.set_hidden(Page::Settings, true);
        layout.set_hidden(Page::Tasks, true);
        assert_eq!(layout.hidden, ["tasks"]);
        layout.reset_sidebar();
        assert_eq!(layout, Layout::default());
    }

    #[test]
    fn a_damaged_file_gives_the_default_layout_and_sizes_stay_in_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Layout::load(&path), Layout::default());
        std::fs::write(
            &path,
            br#"{"sidebar":{"size":9000,"collapsed":true},"route":"/nope"}"#,
        )
        .unwrap();
        let layout = Layout::load(&path);
        assert_eq!(layout.sidebar.size, SIDEBAR.max);
        assert!(layout.sidebar.collapsed);
        assert_eq!(layout.route(), Route::default());
        layout.save(&path).unwrap();
        assert_eq!(Layout::load(&path), layout);
    }

    proptest::proptest! {
        /// Any `layout.json` that reads gives a usable layout: every entry once,
        /// sizes within bounds, a valid route; normalising twice changes nothing.
        #[test]
        fn fuzz_any_layout_file_is_normalised(data in nexora_core::fuzz::inputs(
            nexora_core::fuzz::crate_corpus(env!("CARGO_MANIFEST_DIR"), "layout"),
            2048,
        )) {
            if let Ok(layout) = serde_json::from_slice::<Layout>(&data) {
                let layout = layout.normalized();
                proptest::prop_assert_eq!(layout.order.len(), Page::ALL.len());
                proptest::prop_assert!(Route::parse(&layout.route).is_some());
                for (panel, bounds) in [(layout.sidebar, SIDEBAR), (layout.bottom, BOTTOM), (layout.right, RIGHT)] {
                    proptest::prop_assert!((bounds.min..=bounds.max).contains(&panel.size), "{panel:?}");
                }
                proptest::prop_assert_eq!(layout.clone().normalized(), layout);
            }
        }
    }
}
