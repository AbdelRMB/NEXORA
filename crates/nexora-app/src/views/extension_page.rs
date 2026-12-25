//! A page of an extension the user added. The extension describes it, the
//! application draws it: no code of the extension touches the interface.

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_plugins::Manifest;
use nexora_plugins::protocol::{Block, Event, Reply};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::plugins::{Entry, Plugins};
use crate::startup::Services;

/// Width of the page.
const WIDTH: f32 = 760.0;

/// The page is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left;

/// A page of an extension, or the answer to one of its commands.
pub struct ExtensionPage {
    plugins: Plugins,
    entry: Entry,
    name: SharedString,
    title: SharedString,
    blocks: Vec<Block>,
    /// The fields of the page, by the place of their block.
    fields: BTreeMap<usize, (String, Entity<TextField>)>,
    running: bool,
    message: Option<SharedString>,
    failed: Option<AppError>,
}

impl std::fmt::Debug for ExtensionPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtensionPage").finish_non_exhaustive()
    }
}

impl EventEmitter<Left> for ExtensionPage {}

/// The name of a page or of a command, in the language of the interface.
pub(crate) fn title_of(manifest: &Manifest, id: &str, cx: &gpui::App) -> String {
    let language = nexora_ui::i18n::language(cx);
    let title = manifest.titles.get(id).map(|t| t.get(language.tag()));
    title.unwrap_or(&manifest.name).to_string()
}

impl ExtensionPage {
    /// Opens `entry` and asks its extension what to show.
    pub fn new(
        services: &Arc<Services>,
        manifest: &Manifest,
        entry: Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let event = if entry.command {
            Event::Command { id: entry.id.clone() }
        } else {
            Event::View { id: entry.id.clone() }
        };
        let mut page = Self {
            plugins: services.plugins.clone(),
            name: title_of(manifest, &manifest.id, cx).into(),
            title: title_of(manifest, &entry.id, cx).into(),
            entry,
            blocks: Vec::new(),
            fields: BTreeMap::new(),
            running: false,
            message: None,
            failed: None,
        };
        page.send(event, window, cx);
        page
    }

    fn send(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        self.running = true;
        let (plugins, id) = (self.plugins.clone(), self.entry.extension.clone());
        let language = nexora_ui::i18n::language(cx).tag().to_string();
        let task = cx.background_spawn(async move { plugins.run(&id, &event, &language) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.running = false;
                match result {
                    Ok(reply) => this.show(reply, window, cx),
                    Err(e) => {
                        this.blocks.clear();
                        this.fields.clear();
                        this.failed = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        self.message = reply.message.filter(|m| !m.trim().is_empty()).map(Into::into);
        let Some(screen) = reply.screen else { return };
        self.fields.clear();
        for (place, block) in screen.blocks.iter().enumerate() {
            if let Block::Input { id, label, value } = block {
                let field = cx.new(|cx| {
                    let mut field = TextField::new(Text::data(label.clone()), Text::data(""), window, cx);
                    field.load_text(value, window, cx);
                    field
                });
                self.fields.insert(place, (id.clone(), field));
            }
        }
        self.blocks = screen.blocks;
    }

    fn press(&mut self, button: &str, window: &mut Window, cx: &mut Context<Self>) {
        let values = self
            .fields
            .values()
            .map(|(id, field)| (id.clone(), field.read(cx).text(cx).to_string()))
            .collect();
        let event = Event::Action {
            view: self.entry.id.clone(),
            id: button.to_string(),
            values,
        };
        self.send(event, window, cx);
    }

    fn table(place: usize, columns: &[String], rows: &[Vec<String>], cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>();
        let line = |n: usize, cells: &[String]| {
            let said = cells.join(", ");
            div()
                .id(SharedString::from(format!("extension-row-{place}-{n}")))
                .accessible(Role::Label, said.clone())
                .aria_value(said)
                .flex()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(6.0))
                .children(
                    cells
                        .iter()
                        .map(|c| div().flex_1().min_w_0().child(SharedString::from(c.clone())))
                        .collect::<Vec<_>>(),
                )
        };
        div()
            .border_1()
            .border_color(theme.palette.border)
            .rounded(px(radius::LG))
            .text_size(text_px(text::SM.size))
            .child(
                line(0, columns)
                    .text_color(theme.palette.text_muted)
                    .font_weight(FontWeight::MEDIUM),
            )
            .children(
                rows.iter()
                    .enumerate()
                    .map(|(n, r)| line(n + 1, r).border_t_1().border_color(theme.palette.border)),
            )
            .into_any_element()
    }

    fn block(&self, place: usize, block: &Block, cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>();
        let shown = |text: &str| SharedString::from(text.to_string());
        match block {
            Block::Heading { text: heading } => div()
                .id(("extension-heading", place))
                .accessible(Role::Heading, shown(heading))
                .pt(px(4.0))
                .text_size(text_px(text::LG.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(shown(heading))
                .into_any_element(),
            Block::Text { text, muted } => div()
                .id(("extension-text", place))
                .accessible(Role::Label, shown(text))
                .aria_value(shown(text))
                .when(*muted, |d| d.text_color(theme.palette.text_muted))
                .child(shown(text))
                .into_any_element(),
            Block::Code { text: code } => div()
                .id(("extension-code", place))
                .accessible(Role::Label, shown(code))
                .aria_value(shown(code))
                .p(px(12.0))
                .overflow_x_scroll()
                .rounded(px(radius::LG))
                .bg(theme.palette.bg_subtle)
                .font(nexora_ui::fonts::mono())
                .text_size(text_px(text::SM.size))
                .child(shown(code))
                .into_any_element(),
            Block::List { items } => div()
                .id(("extension-list", place))
                .accessible(Role::Label, items.join(", "))
                .aria_value(items.join(", "))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(items.iter().map(|item| {
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(div().text_color(theme.palette.text_faint).child("•"))
                        .child(div().flex_1().min_w_0().child(shown(item)))
                }))
                .into_any_element(),
            Block::Table { columns, rows } => Self::table(place, columns, rows, cx),
            Block::Input { label, .. } => div()
                .max_w(px(420.0))
                .children(
                    self.fields
                        .get(&place)
                        .map(|(_, field)| Field::new(Text::data(label.clone()), field.clone())),
                )
                .into_any_element(),
            Block::Button { id, label } => {
                let id = id.clone();
                div()
                    .flex()
                    .child(
                        Button::new(("extension-button", place), Text::data(label.clone()))
                            .variant(ButtonVariant::Secondary)
                            .disabled(self.running)
                            .on_click(cx.listener(move |this, _, window, cx| this.press(&id, window, cx))),
                    )
                    .into_any_element()
            }
        }
    }

    fn content(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>();
        if let Some(e) = &self.failed {
            return EmptyState::new(IconName::AlertTriangle, Msg::error(e))
                .description(msg!("views-extensions-stopped"))
                .into_any_element();
        }
        if self.running && self.blocks.is_empty() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(Spinner::new().label(msg!("views-extensions-running")))
                .into_any_element();
        }
        div()
            .p(px(16.0))
            .max_w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when_some(self.message.clone(), |d, message| {
                d.child(
                    div()
                        .id("extension-message")
                        .accessible(Role::Status, message.clone())
                        .p(px(12.0))
                        .rounded(px(radius::LG))
                        .bg(theme.palette.bg_subtle)
                        .child(message),
                )
            })
            .children(self.blocks.iter().enumerate().map(|(i, b)| self.block(i, b, cx)))
            .when(self.message.is_none() && self.blocks.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(theme.palette.text_muted)
                        .child(t(&msg!("views-extensions-done"), cx)),
                )
            })
            .into_any_element()
    }
}

impl Render for ExtensionPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Always under the name of the extension: its page cannot pass for
        // one of the application.
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(IconName::Blocks, Text::data(self.title.to_string()))
                    .description(msg!("views-extensions-pageOf", name = self.name.to_string()))
                    .action(
                        Button::new("extension-back", msg!("views-extensions-back"))
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::ArrowLeft)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Left))),
                    ),
            )
            .child(
                div()
                    .id("extension-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.content(cx))
                    .scrollbar(),
            )
    }
}

/// Says what went wrong.
pub(crate) fn complain(e: &AppError, cx: &mut gpui::App) {
    Toasts::error(Msg::error(e), ToastOptions::default(), cx);
}
