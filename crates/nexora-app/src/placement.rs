//! Where the main window opens, and its saved size and position.

use gpui::{App, Bounds, Pixels, Window, WindowBounds, point, px, size};
use nexora_ui::window::{self as win, WindowState};

fn to_rect(b: Bounds<Pixels>) -> win::Rect {
    // Logical pixels of a screen: far inside the i32 range.
    #[allow(clippy::cast_possible_truncation)]
    let v = |p: Pixels| f32::from(p).round() as i32;
    win::Rect {
        x: v(b.origin.x),
        y: v(b.origin.y),
        width: v(b.size.width),
        height: v(b.size.height),
    }
}

#[allow(clippy::cast_precision_loss)]
fn to_bounds(r: win::Rect) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(r.x as f32), px(r.y as f32)),
        size: size(px(r.width as f32), px(r.height as f32)),
    }
}

/// Where the window opens: the saved place adapted to the current screens,
/// or the default size centred on the primary screen.
#[must_use]
pub fn initial_bounds(saved: Option<WindowState>, cx: &App) -> WindowBounds {
    let screens: Vec<win::Rect> = cx
        .displays()
        .iter()
        .map(|d| to_rect(d.visible_bounds()))
        .collect();
    let primary_id = cx.primary_display().map(|d| d.id());
    let primary = cx
        .displays()
        .iter()
        .position(|d| Some(d.id()) == primary_id)
        .unwrap_or(0);
    let default = {
        let area = screens.get(primary).copied().unwrap_or_default();
        let (w, h) = win::DEFAULT_SIZE;
        win::Rect {
            x: area.x + (area.width - w) / 2,
            y: area.y + (area.height - h) / 2,
            width: w,
            height: h,
        }
    };
    let wanted = saved.map_or(default, |s| s.bounds);
    let bounds = to_bounds(win::fit(wanted, &screens, primary, win::MIN_SIZE).unwrap_or(wanted));
    if saved.is_some_and(|s| s.maximised) {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

/// Saves the size and position of the window.
pub fn save_state(window: &Window, path: &std::path::Path) {
    let (bounds, maximised) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, true),
    };
    let state = WindowState {
        bounds: to_rect(bounds),
        maximised,
    };
    if let Err(e) = win::save(path, &state) {
        tracing::warn!(error = %e, "window state not saved");
    }
}
