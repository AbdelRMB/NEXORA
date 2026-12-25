//! Size and position of the main window, saved in `window.json`,
//! and kept visible when a screen has been
//! disconnected.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Smallest size of the main window.
pub const MIN_SIZE: (i32, i32) = (1024, 640);
/// Size of the main window at the first start.
pub const DEFAULT_SIZE: (i32, i32) = (1280, 800);

/// Part of the window, in pixels, that must stay on a screen for a saved
/// position to be reused.
const MIN_VISIBLE: i32 = 100;

/// A rectangle in screen coordinates (logical pixels).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Left.
    pub x: i32,
    /// Top.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// The saved state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    /// Bounds of the window when it is not maximised.
    pub bounds: Rect,
    /// Maximised.
    pub maximised: bool,
}

/// Reads the state file; `None` when no usable state exists (missing,
/// damaged or empty: a bad file never blocks the start).
#[must_use]
pub fn load(path: &Path) -> Option<WindowState> {
    let data = std::fs::read(path).ok()?;
    let state: WindowState = serde_json::from_slice(&data).ok()?;
    (state.bounds.width > 0 && state.bounds.height > 0).then_some(state)
}

/// Writes the state file atomically.
///
/// # Errors
///
/// I/O errors.
pub fn save(path: &Path, state: &WindowState) -> std::io::Result<()> {
    let data = serde_json::to_vec_pretty(state)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn overlap(start: i32, length: i32, other_start: i32, other_length: i32) -> i32 {
    ((start + length).min(other_start + other_length) - start.max(other_start)).max(0)
}

/// Adapts saved bounds to the current screens (their work areas).
///
/// The size is clamped between the minimum and the largest screen. If less
/// than 100 pixels of the window would stay visible in each direction on
/// every screen (a screen was disconnected…), the window is centred on the
/// primary screen. `None` without screens.
#[must_use]
pub fn fit(saved: Rect, screens: &[Rect], primary: usize, min: (i32, i32)) -> Option<Rect> {
    let p = *screens.get(primary)?;
    let max_w = screens.iter().map(|s| s.width).max().unwrap_or(0).max(min.0);
    let max_h = screens.iter().map(|s| s.height).max().unwrap_or(0).max(min.1);
    let mut fitted = saved;
    fitted.width = saved.width.clamp(min.0, max_w);
    fitted.height = saved.height.clamp(min.1, max_h);
    let visible = |s: &Rect| {
        overlap(fitted.x, fitted.width, s.x, s.width) >= MIN_VISIBLE.min(fitted.width)
            && overlap(fitted.y, fitted.height, s.y, s.height) >= MIN_VISIBLE.min(fitted.height)
    };
    if screens.iter().any(visible) {
        return Some(fitted);
    }
    fitted.width = fitted.width.min(p.width);
    fitted.height = fitted.height.min(p.height);
    fitted.x = p.x + (p.width - fitted.width) / 2;
    fitted.y = p.y + (p.height - fitted.height) / 2;
    Some(fitted)
}

/// A close check: `true` when closing now would interrupt something.
type Check = Box<dyn Fn(&gpui::App) -> bool>;

/// Decides whether the main window may close now. Services that must not
/// be cut (a program running in a terminal…) add a check; when one blocks,
/// the shell asks the user (`on_blocked`) instead of closing.
#[derive(Default)]
pub struct CloseGuard {
    checks: Vec<Check>,
}

impl gpui::Global for CloseGuard {}

impl std::fmt::Debug for CloseGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloseGuard")
            .field("checks", &self.checks.len())
            .finish()
    }
}

impl CloseGuard {
    /// Adds a check: it returns `true` when closing now would interrupt
    /// something.
    pub fn add(&mut self, blocks: impl Fn(&gpui::App) -> bool + 'static) {
        self.checks.push(Box::new(blocks));
    }

    /// Whether the window may close without asking.
    #[must_use]
    pub fn may_close(&self, cx: &gpui::App) -> bool {
        !self.checks.iter().any(|blocks| blocks(cx))
    }
}

/// Size of a secondary window (a project or a terminal opened apart).
pub const SECONDARY_SIZE: (i32, i32) = (1100, 720);
/// Its smallest size.
pub const SECONDARY_MIN: (i32, i32) = (640, 400);

/// Opens a secondary window showing the view `build` makes. It shares the
/// globals of the application (theme, shortcuts, event bridge): a domain
/// event reaches its views like those of the main window. Closing it leaves
/// the application running.
pub fn open_secondary<V: gpui::Render + 'static>(
    title: impl Into<gpui::SharedString>,
    focus: bool,
    cx: &mut gpui::App,
    build: impl FnOnce(&mut gpui::Window, &mut gpui::App) -> gpui::Entity<V> + 'static,
) -> gpui::Task<Option<gpui::WindowHandle<V>>> {
    let (w, h) = SECONDARY_SIZE;
    #[allow(clippy::cast_precision_loss)]
    let bounds = gpui::Bounds::centered(None, gpui::size(gpui::px(w as f32), gpui::px(h as f32)), cx);
    let (min_w, min_h) = SECONDARY_MIN;
    #[allow(clippy::cast_precision_loss)]
    let options = gpui::WindowOptions {
        focus,
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        window_min_size: Some(gpui::size(gpui::px(min_w as f32), gpui::px(min_h as f32))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, build);
    cx.spawn(async move |_| match opening.await {
        Ok(handle) => Some(handle),
        Err(e) => {
            tracing::warn!(error = %e, "secondary window not opened");
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };
    const SECOND: Rect = Rect {
        x: 1920,
        y: 0,
        width: 2560,
        height: 1400,
    };

    #[gpui::test]
    fn the_close_guard_asks_when_something_runs(cx: &mut gpui::TestAppContext) {
        let running = std::rc::Rc::new(std::cell::Cell::new(false));
        let flag = running.clone();
        cx.update(|cx| {
            let mut guard = CloseGuard::default();
            assert!(guard.may_close(cx));
            guard.add(move |_| flag.get());
            cx.set_global(guard);
        });
        assert!(cx.update(|cx| cx.global::<CloseGuard>().may_close(cx)));
        running.set(true);
        assert!(!cx.update(|cx| cx.global::<CloseGuard>().may_close(cx)));
    }

    struct Pane {
        pings: usize,
    }

    impl gpui::Render for Pane {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
            gpui::div()
        }
    }

    const PING: nexora_core::EventName = nexora_core::EventName::new("test.ping");

    fn pane(cx: &mut gpui::Context<Pane>) -> Pane {
        crate::state::observe_events(cx, &[PING], |p: &mut Pane, _, _| p.pings += 1);
        Pane { pings: 0 }
    }

    #[gpui::test]
    fn secondary_windows_share_events_and_close_alone(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext;
        let bus = nexora_core::Bus::default();
        cx.update(|cx| crate::state::BusBridge::install(&bus, cx));
        let main = cx.add_window(|_, cx| pane(cx));
        let opening = cx.update(|cx| open_secondary("Project", true, cx, |_, cx| cx.new(pane)));
        cx.run_until_parked();
        let second = cx.foreground_executor().block_test(opening).unwrap();
        assert_eq!(cx.update(|cx| cx.windows().len()), 2);
        bus.notify(PING);
        cx.run_until_parked();
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.run_until_parked();
        let pings = |cx: &mut gpui::TestAppContext, w: gpui::WindowHandle<Pane>| {
            w.update(cx, |p, _, _| p.pings).unwrap()
        };
        assert_eq!((pings(cx, main), pings(cx, second)), (1, 1));
        second.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 1, "the main window stays");
    }

    #[test]
    fn a_visible_window_keeps_its_place() {
        let saved = Rect {
            x: 2000,
            y: 100,
            width: 1400,
            height: 900,
        };
        assert_eq!(fit(saved, &[PRIMARY, SECOND], 0, MIN_SIZE), Some(saved));
    }

    #[test]
    fn a_window_on_a_disconnected_screen_is_centred() {
        let saved = Rect {
            x: 2000,
            y: 100,
            width: 1400,
            height: 900,
        };
        assert_eq!(
            fit(saved, &[PRIMARY], 0, MIN_SIZE),
            Some(Rect {
                x: 260,
                y: 70,
                width: 1400,
                height: 900
            })
        );
    }

    #[test]
    fn the_size_is_clamped() {
        let got = fit(
            Rect {
                x: 0,
                y: 0,
                width: 500,
                height: 9000,
            },
            &[PRIMARY],
            0,
            MIN_SIZE,
        )
        .unwrap();
        assert_eq!((got.width, got.height), (1024, 1040));
        assert_eq!(
            fit(
                Rect {
                    width: 1,
                    height: 1,
                    ..Rect::default()
                },
                &[],
                0,
                (1, 1)
            ),
            None
        );
    }

    #[test]
    fn saves_and_loads_the_go_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.json");
        assert_eq!(load(&path), None);
        // A file written by an earlier version.
        std::fs::write(
            &path,
            r#"{"bounds":{"x":10,"y":20,"width":1300,"height":820},"maximised":true}"#,
        )
        .unwrap();
        let state = load(&path).unwrap();
        assert_eq!(
            state,
            WindowState {
                bounds: Rect {
                    x: 10,
                    y: 20,
                    width: 1300,
                    height: 820
                },
                maximised: true
            }
        );
        save(
            &path,
            &WindowState {
                maximised: false,
                ..state
            },
        )
        .unwrap();
        assert!(!load(&path).unwrap().maximised);
        std::fs::write(&path, "{broken").unwrap();
        assert_eq!(load(&path), None);
        std::fs::write(&path, r#"{"bounds":{"x":0,"y":0,"width":0,"height":0}}"#).unwrap();
        assert_eq!(load(&path), None);
    }
}
