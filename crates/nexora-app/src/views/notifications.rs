//! The notification centre: the bell of the top bar with the number of
//! notifications not read, and its panel: the notifications of the last 30
//! days by day, filtered by category, marked as read, removed, opened.

use gpui::{
    Anchor, AnyElement, AppContext, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Task,
    WeakEntity, Window, anchored, deferred, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_core::events::SETTINGS_CHANGED;
use nexora_i18n::{Msg, Text, msg};
use nexora_settings::definitions;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::layers::Layer;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{EmptyState, ErrorState};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::nav::{Route, SettingsSection};
use crate::notifications::{CENTER_CHANGED, Category, Center, NOTIFIED, Severity, Stored};
use crate::shell::Shell;
use crate::startup::Services;

/// Notifications listed, at most.
const MAX_LISTED: usize = 100;
/// The badge says "99+" past this.
const MAX_BADGE: usize = 99;
const DAY: i64 = 24 * 60 * 60 * 1000;

/// The icon of a severity.
pub(crate) fn severity_icon(severity: Severity, theme: &Theme) -> Icon {
    let (icon, color) = match severity {
        Severity::Info => (IconName::Info, theme.palette.text_muted),
        Severity::Success => (IconName::CircleCheck, theme.palette.success),
        Severity::Warning => (IconName::AlertTriangle, theme.palette.warning),
        Severity::Error => (IconName::CircleX, theme.palette.danger),
    };
    Icon::new(icon).size(IconSize::Sm).color(color)
}

/// The lines of an export: the titles, then a line for each notification,
/// in the language of the interface.
fn export_rows(list: &[Stored], cx: &gpui::App) -> Vec<Vec<String>> {
    let format = Format::of(cx);
    let titles = [
        msg!("notifications-export-date"),
        msg!("notifications-export-category"),
        msg!("notifications-export-title"),
        msg!("notifications-export-details"),
    ];
    std::iter::once(titles.iter().map(|m| t(m, cx).to_string()).collect())
        .chain(list.iter().map(|n| {
            vec![
                format.date_time(n.created_at),
                t(&n.category.label(), cx).to_string(),
                t(&n.title, cx).to_string(),
                n.description
                    .as_ref()
                    .map_or_else(String::new, |d| t(d, cx).to_string()),
            ]
        }))
        .collect()
}

/// The bell and its panel.
pub struct NotificationCenter {
    center: Center,
    services: std::sync::Arc<Services>,
    shell: WeakEntity<Shell>,
    open: bool,
    focus: FocusHandle,
    category: Option<Category>,
    unread_only: bool,
    unread: usize,
    list: Result<Vec<Stored>, AppError>,
    /// The last reading; a newer one replaces it.
    loading: Option<Task<()>>,
}

impl std::fmt::Debug for NotificationCenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotificationCenter")
            .field("unread", &self.unread)
            .finish_non_exhaustive()
    }
}

impl NotificationCenter {
    /// The centre, read again when a notification is made, read or removed.
    pub fn new(services: std::sync::Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[NOTIFIED, CENTER_CHANGED], |this: &mut Self, _, cx| {
            this.load(cx);
        });
        observe_events(cx, &[SETTINGS_CHANGED], |_: &mut Self, _, cx| cx.notify());
        let mut this = Self {
            center: services.notifications.clone(),
            services,
            shell,
            open: false,
            focus: cx.focus_handle(),
            category: None,
            unread_only: false,
            unread: 0,
            list: Ok(Vec::new()),
            loading: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let (center, category, unread_only, open) =
            (self.center.clone(), self.category, self.unread_only, self.open);
        let task = cx.background_spawn(async move {
            let unread = center.unread()?;
            // The list is only read while it shows.
            let list = if open {
                center.list(category, unread_only, MAX_LISTED)?
            } else {
                Vec::new()
            };
            Ok((unread, list))
        });
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result: Result<(usize, Vec<Stored>), AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                match result {
                    Ok((unread, list)) => {
                        this.unread = unread;
                        this.list = Ok(list);
                    }
                    Err(e) => this.list = Err(e),
                }
                cx.notify();
            });
        }));
    }

    /// Opens or closes the panel.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(!self.open, window, cx);
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            window.focus(&self.focus, cx);
            self.load(cx);
        }
        cx.notify();
    }

    /// Changes the centre in the background; its event then reads it again.
    fn change(
        &self,
        change: impl FnOnce(&Center) -> Result<(), AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let center = self.center.clone();
        let task = cx.background_spawn(async move { change(&center) });
        cx.spawn(async move |_, cx| {
            if let Err(e) = task.await {
                cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
            }
        })
        .detach();
    }

    /// Writes the notifications of the filters, all of them, in a file
    /// chosen by the user.
    fn export(&self, cx: &mut Context<Self>) {
        let folder = std::path::PathBuf::from(crate::discovery::home_dir());
        let chosen = cx.prompt_for_new_path(&folder, Some("notifications.csv"));
        let (center, category, unread_only) = (self.center.clone(), self.category, self.unread_only);
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let list = cx
                .background_spawn(async move { center.list(category, unread_only, usize::MAX) })
                .await;
            let result = match list {
                Ok(list) => {
                    let rows = cx.update(|cx| export_rows(&list, cx));
                    cx.background_spawn(async move {
                        std::fs::write(&path, crate::notifications::csv(&rows))
                            .map(|()| rows.len() - 1)
                            .map_err(AppError::internal)
                    })
                    .await
                }
                Err(e) => Err(e),
            };
            cx.update(|cx| match result {
                Ok(count) => Toasts::success(
                    msg!("notifications-center-exported", count = count),
                    ToastOptions::default(),
                    cx,
                ),
                Err(e) => Toasts::error(Msg::error(&e), ToastOptions::default(), cx),
            });
        })
        .detach();
    }

    fn activate(&mut self, n: &Stored, window: &mut Window, cx: &mut Context<Self>) {
        if !n.read {
            let id = n.id.clone();
            self.change(move |c| c.set_read(&id, true), cx);
        }
        if let Some(target) = n.target.clone() {
            self.set_open(false, window, cx);
            let _ = self.shell.update(cx, |s, cx| s.open_target(target, window, cx));
        }
    }

    fn header(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let quiet = self.services.settings.bool(definitions::DO_NOT_DISTURB);
        let shell = self.shell.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(40.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(text_px(text::SM.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("notifications-center-title"), cx)),
            )
            .child(
                IconButton::new(
                    "notifications-quiet",
                    IconName::Moon,
                    msg!("notifications-center-quiet"),
                )
                .size(ButtonSize::Sm)
                .pressed(quiet)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let set = this
                        .services
                        .settings
                        .set(&[(definitions::DO_NOT_DISTURB, serde_json::json!(!quiet))]);
                    if let Err(e) = set {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                })),
            )
            .child(
                IconButton::new(
                    "notifications-read-all",
                    IconName::Check,
                    msg!("notifications-center-readAll"),
                )
                .size(ButtonSize::Sm)
                .disabled(self.unread == 0)
                .on_click(cx.listener(|this, _, _, cx| {
                    let category = this.category;
                    this.change(move |c| c.read_all(category), cx);
                })),
            )
            .child(
                IconButton::new(
                    "notifications-export",
                    IconName::Download,
                    msg!("notifications-center-export"),
                )
                .size(ButtonSize::Sm)
                .disabled(!matches!(&self.list, Ok(list) if !list.is_empty()))
                .on_click(cx.listener(|this, _, _, cx| this.export(cx))),
            )
            .child(
                IconButton::new(
                    "notifications-settings",
                    IconName::Settings,
                    msg!("notifications-center-settings"),
                )
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_open(false, window, cx);
                    let _ = shell.update(cx, |s, cx| {
                        s.navigate(Route::Settings(SettingsSection::Notifications), window, cx);
                    });
                })),
            )
            .border_b_1()
            .border_color(theme.palette.border)
            .into_any_element()
    }

    fn filters(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let variant = |on: bool| {
            if on {
                ButtonVariant::Secondary
            } else {
                ButtonVariant::Ghost
            }
        };
        let unread_only = self.unread_only;
        let categories = std::iter::once(None).chain(Category::ALL.into_iter().map(Some));
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                Button::new("notifications-unread", msg!("notifications-center-unread"))
                    .size(ButtonSize::Xs)
                    .variant(variant(unread_only))
                    .icon(if unread_only {
                        IconName::CircleDot
                    } else {
                        IconName::Circle
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unread_only = !unread_only;
                        this.load(cx);
                    })),
            )
            .children(categories.map(|category| {
                let (id, label) = category.map_or_else(
                    || ("all", msg!("notifications-center-all")),
                    |c| (c.as_str(), c.label()),
                );
                Button::new(SharedString::from(format!("notifications-{id}")), label)
                    .size(ButtonSize::Xs)
                    .variant(variant(self.category == category))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.category = category;
                        this.load(cx);
                    }))
            }))
            .into_any_element()
    }

    fn row(i: usize, n: &Stored, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let title = t(&n.title, cx);
        let description = n.description.as_ref().map(|d| t(d, cx));
        let (opened, read, removed) = (n.clone(), (n.id.clone(), !n.read), n.id.clone());
        div()
            .id(("notification", i))
            .accessible(Role::Link, title.clone())
            .tab_index(0)
            .flex()
            .items_start()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(8.0))
            .cursor_pointer()
            .hover(|s| s.bg(theme.palette.surface_hover))
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .on_click(cx.listener(move |this, _, window, cx| this.activate(&opened, window, cx)))
            .child(
                div()
                    .flex_none()
                    .pt(px(2.0))
                    .child(severity_icon(n.severity, theme)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .map(|d| {
                                if n.read {
                                    d.text_color(theme.palette.text_muted)
                                } else {
                                    d.font_weight(FontWeight::MEDIUM)
                                }
                            })
                            .child(title),
                    )
                    .when_some(description, |d, text| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(text),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .text_size(text_px(text::XS2.size))
                            .text_color(theme.palette.text_faint)
                            .child(RelativeTime::new(("notification-time", i), n.created_at)),
                    ),
            )
            .child(
                IconButton::new(
                    ("notification-read", i),
                    if n.read {
                        IconName::Circle
                    } else {
                        IconName::CircleDot
                    },
                    if n.read {
                        msg!("notifications-center-markUnread")
                    } else {
                        msg!("notifications-center-markRead")
                    },
                )
                .size(ButtonSize::Xs)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let (id, read) = read.clone();
                    this.change(move |c| c.set_read(&id, read), cx);
                })),
            )
            .child(
                IconButton::new(
                    ("notification-delete", i),
                    IconName::X,
                    msg!("notifications-center-delete"),
                )
                .size(ButtonSize::Xs)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let id = removed.clone();
                    this.change(move |c| c.delete(&id), cx);
                })),
            )
            .into_any_element()
    }

    /// The rows under the day they were made.
    fn rows(&self, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let list = match &self.list {
            Ok(list) => list,
            Err(e) => {
                return vec![
                    div()
                        .p(px(12.0))
                        .child(ErrorState::new("notifications-error", e))
                        .into_any_element(),
                ];
            }
        };
        if list.is_empty() {
            return vec![
                div()
                    .py(px(24.0))
                    .child(EmptyState::new(
                        IconName::Bell,
                        msg!("notifications-center-empty"),
                    ))
                    .into_any_element(),
            ];
        }
        let format = Format::of(cx);
        let now = now_millis();
        let (today, yesterday) = (format.date(now), format.date(now - DAY));
        let mut rows = Vec::new();
        let mut previous = String::new();
        for (i, n) in list.iter().enumerate() {
            let date = format.date(n.created_at);
            if date != previous {
                let label: Text = if date == today {
                    msg!("notifications-center-today").into()
                } else if date == yesterday {
                    msg!("notifications-center-yesterday").into()
                } else {
                    Text::data(date.clone())
                };
                rows.push(
                    div()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .text_size(text_px(text::XS.size))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.palette.text_faint)
                        .child(nexora_ui::i18n::text(&label, cx))
                        .into_any_element(),
                );
                previous = date;
            }
            rows.push(Self::row(i, n, theme, cx));
        }
        rows
    }

    fn panel(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let header = self.header(theme, cx);
        let filters = self.filters(theme, cx);
        let rows = self.rows(theme, cx);
        deferred(
            anchored().anchor(Anchor::TopRight).child(
                div()
                    .id("notifications-panel")
                    .accessible(Role::Dialog, t(&msg!("notifications-center-title"), cx))
                    .track_focus(&self.focus)
                    .occlude()
                    .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                        if e.keystroke.key == "escape" {
                            this.set_open(false, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, window, cx| this.set_open(false, window, cx)))
                    .mt(px(4.0))
                    .w(px(400.0))
                    .flex()
                    .flex_col()
                    .rounded(px(radius::LG))
                    .border_1()
                    .border_color(theme.palette.border)
                    .bg(theme.palette.bg_elevated)
                    .shadow_lg()
                    .text_color(theme.palette.text)
                    .child(header)
                    .child(filters)
                    .child(
                        div()
                            .id("notifications-list")
                            .max_h(px(440.0))
                            .overflow_y_scroll()
                            .pb(px(4.0))
                            .children(rows)
                            .scrollbar(),
                    ),
            ),
        )
        .with_priority(Layer::Dropdown as usize)
    }
}

impl Render for NotificationCenter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let badge = (self.unread > 0).then(|| {
            let label = if self.unread > MAX_BADGE {
                format!("{MAX_BADGE}+")
            } else {
                self.unread.to_string()
            };
            div()
                .absolute()
                .top(px(-2.0))
                .right(px(-2.0))
                .min_w(px(14.0))
                .h(px(14.0))
                .px(px(3.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(theme.accent.color)
                .text_color(theme.accent.fg)
                .text_size(text_px(9.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        });
        let panel = self.open.then(|| self.panel(&theme, cx));
        div()
            .relative()
            .child(
                IconButton::new(
                    "notifications",
                    IconName::Bell,
                    msg!("shell-notifications-open", count = self.unread),
                )
                .pressed(self.open)
                .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
            )
            .children(badge)
            .when_some(panel, |d, panel| {
                d.child(div().absolute().top_full().right_0().child(panel))
            })
    }
}
