//! The Extensions page: the modules of the application, what each adds,
//! what it may do, and its switch.

use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::ErrorCode;
use nexora_i18n::{Msg, Text, msg};
use nexora_plugins::{API_VERSION, Extension, JournalEntry, Manifest, Permission, Point, State};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{t, text as tr};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use crate::extensions::EXTENSIONS_CHANGED;
use crate::nav::{Page, ProjectTab, Route, SettingsSection};
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::dashboard::layout::Kind;

/// Width of the page.
const WIDTH: f32 = 760.0;

/// The page of a manifest: its first view that is a page.
fn page_of(manifest: &Manifest) -> Option<Page> {
    manifest.contributes.views.iter().find_map(|v| Page::from_id(v))
}

/// The name of an extension, translated for a module of the application.
pub(crate) fn name_of(manifest: &Manifest) -> Text {
    page_of(manifest).map_or_else(|| Text::data(manifest.name.clone()), |p| p.label().into())
}

fn about(manifest: &Manifest) -> Text {
    match page_of(manifest) {
        Some(Page::GitHub) => msg!("views-extensions-about-github").into(),
        Some(Page::Tasks) => msg!("views-extensions-about-tasks").into(),
        Some(Page::Notes) => msg!("views-extensions-about-notes").into(),
        Some(Page::Snippets) => msg!("views-extensions-about-snippets").into(),
        Some(Page::Environments) => msg!("views-extensions-about-environments").into(),
        Some(Page::Databases) => msg!("views-extensions-about-databases").into(),
        Some(Page::Docker) => msg!("views-extensions-about-docker").into(),
        Some(Page::Statistics) => msg!("views-extensions-about-statistics").into(),
        _ => Text::data(manifest.description.clone()),
    }
}

/// What a permission allows.
fn permission_label(permission: &Permission) -> Msg {
    match permission {
        Permission::ProjectsRead => msg!("views-extensions-can-projectsRead"),
        Permission::GitRead => msg!("views-extensions-can-gitRead"),
        Permission::GitWrite => msg!("views-extensions-can-gitWrite"),
        Permission::GitHubRead => msg!("views-extensions-can-githubRead"),
        Permission::GitHubWrite => msg!("views-extensions-can-githubWrite"),
        Permission::TerminalCreate => msg!("views-extensions-can-terminalCreate"),
        Permission::NotificationsSend => msg!("views-extensions-can-notificationsSend"),
        Permission::Network(domain) => msg!("views-extensions-can-network", domain = domain.clone()),
        Permission::StorageOwn => msg!("views-extensions-can-storageOwn"),
        Permission::FilesReadProject => msg!("views-extensions-can-filesReadProject"),
    }
}

/// The names of what an extension adds at a point, as the interface shows
/// them.
fn added(manifest: &Manifest, point: Point, cx: &gpui::App) -> Vec<String> {
    let commands = (point == Point::Command)
        .then(crate::commands::all)
        .unwrap_or_default();
    manifest
        .contributes
        .at(point)
        .iter()
        // Opening the page: said with the pages.
        .filter(|id| point != Point::Command || !id.starts_with("nav."))
        .map(|id| {
            let label = match point {
                Point::View => id.strip_prefix("project.").map_or_else(
                    || Page::from_id(id).map(Page::label),
                    |tab| {
                        ProjectTab::from_id(tab).map(|tab| {
                            msg!(
                                "views-extensions-projectTab",
                                name = t(&tab.label(), cx).to_string()
                            )
                        })
                    },
                ),
                Point::Widget => Kind::from_id(id).map(Kind::title),
                Point::Settings => SettingsSection::ALL
                    .into_iter()
                    .find(|s| s.id() == id)
                    .map(SettingsSection::label),
                Point::Command => commands.iter().find(|c| c.id == *id).map(|c| c.title.clone()),
                Point::StatusBarItem | Point::SearchProvider => {
                    return tr(&name_of(manifest), cx).to_string();
                }
            };
            label.map_or_else(|| id.clone(), |l| t(&l, cx).to_string())
        })
        .collect()
}

const fn point_label(point: Point) -> &'static str {
    match point {
        Point::View => "views",
        Point::Command => "commands",
        Point::Widget => "widgets",
        Point::SearchProvider => "search",
        Point::StatusBarItem => "statusBar",
        Point::Settings => "settings",
    }
}

/// A line of the journal.
fn event_label(entry: &JournalEntry, cx: &gpui::App) -> Msg {
    let permission = || {
        entry.detail.parse().map_or_else(
            |_| entry.detail.clone(),
            |p| t(&permission_label(&p), cx).to_string(),
        )
    };
    match entry.kind.as_str() {
        "enabled" => msg!("views-extensions-event-enabled"),
        "disabled" => msg!("views-extensions-event-disabled"),
        "granted" => msg!("views-extensions-event-granted", permission = permission()),
        "revoked" => msg!("views-extensions-event-revoked", permission = permission()),
        "denied" => msg!("views-extensions-event-denied", permission = permission()),
        _ => {
            let code = ErrorCode::parse(&entry.detail).unwrap_or(ErrorCode::Internal);
            let error = nexora_core::AppError::new(code);
            msg!(
                "views-extensions-event-failed",
                error = t(&Msg::error(&error), cx).to_string()
            )
        }
    }
}

/// The page.
pub struct ExtensionsView {
    services: Arc<Services>,
    shell: WeakEntity<Shell>,
    list: Vec<Extension>,
    /// The extension whose details are shown, with its journal.
    open: Option<(String, Vec<JournalEntry>)>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
}

impl std::fmt::Debug for ExtensionsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionsView")
            .field("list", &self.list.len())
            .finish_non_exhaustive()
    }
}

impl ExtensionsView {
    /// The page.
    pub fn new(services: Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[EXTENSIONS_CHANGED], |this: &mut Self, _, cx| {
            this.list = this.services.extensions.list();
            if let Some((id, _)) = this.open.take() {
                this.show(&id, cx);
            }
            cx.notify();
        });
        Self {
            list: services.extensions.list(),
            services,
            shell,
            open: None,
            confirm: None,
        }
    }

    fn show(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.services.extensions.journal(id) {
            Ok(journal) => self.open = Some((id.to_string(), journal)),
            Err(e) => {
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
            }
        }
        cx.notify();
    }

    fn set(&self, id: &str, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.services.extensions.set(id, on) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
    }

    /// Turning off asks first: a whole part of the application goes.
    fn ask(&mut self, index: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.list.get(index) else { return };
        let id = e.manifest.id.clone();
        if on {
            self.set(&id, true, cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!(
                "views-extensions-offTitle",
                name = tr(&name_of(&e.manifest), cx).to_string()
            ),
            msg!("views-extensions-offConfirm"),
        );
        spec.description = Some(msg!("views-extensions-offDescription").into());
        spec.danger = false;
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe(&dialog, move |this, _, outcome: &ConfirmOutcome, cx| {
            this.confirm = None;
            if *outcome == ConfirmOutcome::Confirmed {
                this.set(&id, false, cx);
            }
            cx.notify();
        });
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn details(e: &Extension, journal: &[JournalEntry], cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let lang = nexora_ui::i18n::language(cx);
        let block = |title: Msg, lines: Vec<String>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(240.0))
                .gap(px(4.0))
                .child(div().text_color(theme.palette.text_faint).child(t(&title, cx)))
                .children(lines.into_iter().map(|l| div().child(SharedString::from(l))))
        };
        let adds = Point::ALL
            .into_iter()
            .filter_map(|point| {
                let names = added(&e.manifest, point, cx);
                (!names.is_empty()).then(|| {
                    t(
                        &Msg::dynamic(
                            nexora_i18n::msg_prefix!("views-extensions-adds-"),
                            point_label(point),
                        )
                        .arg("names", names.join(", ")),
                        cx,
                    )
                    .to_string()
                })
            })
            .collect();
        let can = e
            .manifest
            .permissions
            .iter()
            .map(|p| t(&permission_label(p), cx).to_string())
            .collect();
        let now = nexora_widgets::data::now_millis();
        let events: Vec<String> = journal
            .iter()
            .take(5)
            .map(|j| {
                t(
                    &msg!(
                        "views-extensions-eventLine",
                        event = t(&event_label(j, cx), cx).to_string(),
                        when = nexora_i18n::format::relative(j.at, now, lang)
                    ),
                    cx,
                )
                .to_string()
            })
            .collect();
        div()
            .pl(px(28.0))
            .flex()
            .flex_wrap()
            .gap_x(px(32.0))
            .gap_y(px(12.0))
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_muted)
            .child(block(msg!("views-extensions-addsTitle"), adds))
            .child(block(msg!("views-extensions-canTitle"), can))
            .when(!events.is_empty(), |d| {
                d.child(block(msg!("views-extensions-journalTitle"), events))
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "one tree: name, state, actions and switch")]
    fn card(&self, index: usize, e: &Extension, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let page = page_of(&e.manifest);
        let name = tr(&name_of(&e.manifest), cx);
        let open = self
            .open
            .as_ref()
            .filter(|(id, _)| *id == e.manifest.id)
            .map(|(_, journal)| journal.as_slice());
        let state = match e.state {
            State::Enabled | State::Disabled => None,
            State::Incompatible => Some((msg!("views-extensions-incompatible"), Tone::Warning)),
            State::Failed => Some((msg!("views-extensions-failed"), Tone::Danger)),
        };
        let this = cx.entity().downgrade();
        let id = e.manifest.id.clone();
        let is_open = open.is_some();
        let section = e
            .manifest
            .contributes
            .settings
            .iter()
            .find_map(|s| SettingsSection::ALL.into_iter().find(|x| x.id() == s))
            .filter(|_| e.state == State::Enabled);
        let details = Button::new(
            ("extension-details", index),
            if is_open {
                msg!("views-extensions-less")
            } else {
                msg!("views-extensions-details")
            },
        )
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
        .on_click(cx.listener(move |this, _, _, cx| {
            if is_open {
                this.open = None;
                cx.notify();
            } else {
                this.show(&id, cx);
            }
        }));
        div()
            .id(("extension", index))
            .accessible(Role::Group, name.clone())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .border_1()
            .border_color(theme.palette.border)
            .rounded(px(radius::LG))
            .bg(theme.palette.bg_subtle)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(
                        div()
                            .pt(px(2.0))
                            .child(Icon::new(page.map_or(IconName::Blocks, Page::icon)).size(IconSize::Md)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(div().font_weight(gpui::FontWeight::MEDIUM).child(name.clone()))
                                    .child(
                                        div()
                                            .text_size(text_px(text::XS.size))
                                            .text_color(theme.palette.text_faint)
                                            .child(SharedString::from(e.manifest.version.to_string())),
                                    )
                                    .when_some(state, |d, (label, tone)| {
                                        d.child(Badge::new(label).tone(tone))
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(text_px(text::SM.size))
                                    .text_color(theme.palette.text_muted)
                                    .child(tr(&about(&e.manifest), cx)),
                            )
                            .child(
                                div()
                                    .pt(px(4.0))
                                    .ml(px(-8.0))
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(4.0))
                                    .child(details)
                                    .when_some(section, |d, section| {
                                        let shell = self.shell.clone();
                                        d.child(
                                            Button::new(
                                                ("extension-settings", index),
                                                msg!("views-extensions-settings"),
                                            )
                                            .size(ButtonSize::Sm)
                                            .variant(ButtonVariant::Ghost)
                                            .on_click(
                                                move |_, window, cx| {
                                                    let _ = shell.update(cx, |s, cx| {
                                                        s.navigate(Route::Settings(section), window, cx);
                                                    });
                                                },
                                            ),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        Switch::new(
                            ("extension-switch", index),
                            msg!("views-extensions-switch", name = name.to_string()),
                            e.state == State::Enabled,
                        )
                        .bare()
                        .disabled(e.state == State::Incompatible)
                        .on_change(move |on, window, cx| {
                            let _ = this.update(cx, |this, cx| this.ask(index, on, window, cx));
                        }),
                    ),
            )
            .when_some(open, |d, journal| d.child(Self::details(e, journal, cx)))
            .into_any_element()
    }
}

impl Render for ExtensionsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let list = self.list.clone();
        let cards: Vec<_> = list
            .iter()
            .enumerate()
            .map(|(i, e)| self.card(i, e, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Extensions.icon(), Page::Extensions.label())
                    .description(msg!("views-extensions-description")),
            )
            .child(
                div()
                    .id("extensions-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .p(px(16.0))
                            .max_w(px(WIDTH))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .children(cards)
                            .child(
                                div()
                                    .text_size(text_px(text::XS.size))
                                    .text_color(theme.palette.text_faint)
                                    .child(t(
                                        &msg!("views-extensions-api", version = API_VERSION.to_string()),
                                        cx,
                                    )),
                            ),
                    )
                    .scrollbar(),
            )
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}
