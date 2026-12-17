//! The main window and its root view.

use std::sync::Arc;

use gpui::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, Styled, Window, WindowAppearance, WindowBounds, WindowOptions, div, point,
    px, size,
};
use nexora_core::events::SETTINGS_CHANGED;
use nexora_settings::{Registry, definitions};
use nexora_ui::layers::{self, Modals};
use nexora_ui::shortcuts::{KeyPress, Outcome, Registry as Shortcuts, Scope};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Accent, Preference, Rgb, Theme};
use nexora_ui::window::{self as win, CloseGuard, WindowState};

/// The shortcut registry of the application.
#[derive(Debug, Default)]
pub struct AppShortcuts(pub Shortcuts);

impl gpui::Global for AppShortcuts {}

/// The interface language the settings ask for (`system` follows Windows).
#[must_use]
pub fn language_from(settings: &Registry) -> nexora_i18n::Lang {
    nexora_i18n::Lang::from_setting(
        &settings.string(definitions::LANGUAGE),
        &nexora_platform::locale::user_locale(),
    )
}

/// The theme the settings ask for, for the window appearance.
#[must_use]
pub fn theme_from(settings: &Registry, appearance: WindowAppearance) -> Theme {
    let light = matches!(
        appearance,
        WindowAppearance::Light | WindowAppearance::VibrantLight
    );
    let mode = Preference::parse(&settings.string(definitions::THEME)).resolve(light);
    let accent = Rgb::parse(&settings.string(definitions::ACCENT)).map_or_else(Accent::default, Accent::new);
    Theme::new(mode, accent, settings.bool(definitions::REDUCE_MOTION))
}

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

/// Opens the main window; the application quits if it cannot be created
/// (no graphics device…).
pub fn open(settings: Arc<Registry>, state_file: std::path::PathBuf, cx: &mut App) {
    let saved = win::load(&state_file);
    let (min_w, min_h) = win::MIN_SIZE;
    #[allow(clippy::cast_precision_loss)]
    let options = WindowOptions {
        window_bounds: Some(initial_bounds(saved, cx)),
        window_min_size: Some(size(px(min_w as f32), px(min_h as f32))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("NEXORA".into()),
            ..Default::default()
        }),
        app_id: Some(crate::startup::APP_ID.into()),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.set_global(theme_from(&settings, window.appearance()));
        let shell = cx.new(|cx| Shell::new(settings.clone(), window, cx));
        window.on_window_should_close(cx, move |window, cx| {
            let may_close = cx.try_global::<CloseGuard>().is_none_or(|g| g.may_close(cx));
            if may_close {
                save_state(window, &state_file);
            }
            // A blocked close is confirmed in the interface (R07).
            may_close
        });
        shell
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        Err(e) => {
            tracing::error!(error = %e, "cannot open the window");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn save_state(window: &Window, path: &std::path::Path) {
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

/// The root view: holds the theme in step with the settings and the system,
/// and sends the keys to the shortcut registry.
pub struct Shell {
    settings: Arc<Registry>,
    focus: FocusHandle,
    toaster: gpui::Entity<nexora_widgets::toast::Toaster>,
    _appearance: gpui::Subscription,
}

impl std::fmt::Debug for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shell").finish_non_exhaustive()
    }
}

impl Shell {
    fn new(settings: Arc<Registry>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[SETTINGS_CHANGED], |this: &mut Self, _, cx| {
            nexora_ui::i18n::set_language(language_from(&this.settings), cx);
            this.refresh_theme(None, cx);
        });
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            this.refresh_theme(Some(window.appearance()), cx);
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            settings,
            focus,
            toaster: cx.new(|_| nexora_widgets::toast::Toaster),
            _appearance: appearance,
        }
    }

    fn refresh_theme(&mut self, appearance: Option<WindowAppearance>, cx: &mut Context<Self>) {
        let appearance = appearance.unwrap_or_else(|| {
            if cx.global::<Theme>().mode == nexora_ui::theme::Mode::Light {
                WindowAppearance::Light
            } else {
                WindowAppearance::Dark
            }
        });
        let theme = theme_from(&self.settings, appearance);
        if *cx.global::<Theme>() != theme {
            cx.set_global(theme);
            cx.refresh_windows();
        }
    }

    #[allow(clippy::unused_self, reason = "the signature of a GPUI listener")]
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let in_dialog = cx.try_global::<Modals>().is_some_and(Modals::any_open);
        // Tab moves the focus, and stays inside an open dialog. (The terminal,
        // which types Tab, will be exempted when it is ported: R11.)
        let m = event.keystroke.modifiers;
        if event.keystroke.key == "tab" && !m.control && !m.alt {
            layers::move_focus(!m.shift, window, cx);
            cx.stop_propagation();
            return;
        }
        let scopes: &[Scope] = if in_dialog {
            &[Scope::Dialog]
        } else {
            &[Scope::Global, Scope::View]
        };
        let in_field = nexora_ui::text_input::text_field_focused(window, cx);
        let press = KeyPress::from_keystroke(&event.keystroke);
        let now = std::time::Instant::now();
        let outcome = cx.try_global::<AppShortcuts>().is_some().then(|| {
            cx.global_mut::<AppShortcuts>()
                .0
                .handle(&press, scopes, in_field, now)
        });
        match outcome {
            Some(Outcome::Run(id)) => {
                tracing::debug!(shortcut = %id, "shortcut");
                cx.stop_propagation();
            }
            Some(o) if o.consumed() => cx.stop_propagation(),
            _ => {}
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .id("shell")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(theme.palette.bg)
            .text_color(theme.palette.text)
            .font(nexora_ui::fonts::sans())
            .text_size(px(nexora_ui::theme::text::SM.size))
            .child(div())
            .child(self.toaster.clone())
    }
}
