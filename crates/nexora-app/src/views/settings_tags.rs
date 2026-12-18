//! Settings › Projects › Tags: rename, recolour, merge or delete a tag for
//! every project.

use std::sync::Arc;

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_projects::TagInfo;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{ACCENT_PRESETS, Rgb, Theme, radius, text};
use nexora_widgets::button::{ButtonSize, IconButton};
use nexora_widgets::dialog::{self, ConfirmDialog, ConfirmOutcome, Confirmation, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, IconName};

use super::settings::{accent_label, section};
use crate::projects::CATALOGUE_CHANGED;
use crate::startup::Services;

/// Longest tag name, in characters (as the repository checks).
const MAX_NAME: usize = 40;
/// The colour of a tag without one, in the editor.
const DEFAULT_COLOR: &str = "#5b5bd6";

/// The dialog open over the list, and how it reports its end.
struct Open {
    view: AnyView,
    _done: Subscription,
}

/// The tags of the catalogue.
pub struct TagsManager {
    services: Arc<Services>,
    tags: Vec<TagInfo>,
    open: Option<Open>,
}

impl std::fmt::Debug for TagsManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TagsManager")
            .field("tags", &self.tags.len())
            .finish_non_exhaustive()
    }
}

impl TagsManager {
    /// The section; the tags are read in the background, again when the
    /// catalogue changes.
    pub fn new(services: Arc<Services>, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[CATALOGUE_CHANGED], |this: &mut Self, _, cx| this.load(cx));
        let mut this = Self {
            services,
            tags: Vec::new(),
            open: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let projects = self.services.projects.clone();
        let task = cx.background_spawn(async move { projects.tags() });
        cx.spawn(async move |this, cx| {
            let tags = task.await;
            let _ = this.update(cx, |this, cx| {
                match tags {
                    Ok(tags) => this.tags = tags,
                    Err(e) => tracing::warn!(error = %e, "cannot read the tags"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn edit(&mut self, tag: &TagInfo, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let editor = cx.new(|cx| TagEditor::new(services, tag, window, cx));
        let done = cx.subscribe(&editor, |this: &mut Self, _, _: &Closed, cx| {
            this.open = None;
            cx.notify();
        });
        self.open = Some(Open {
            view: editor.into(),
            _done: done,
        });
        cx.notify();
    }

    fn merge(&mut self, tag: &TagInfo, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.services.clone();
        let tags = self.tags.clone();
        let merge = cx.new(|cx| TagMerge::new(services, tag, &tags, window, cx));
        let done = cx.subscribe(&merge, |this: &mut Self, _, _: &Closed, cx| {
            this.open = None;
            cx.notify();
        });
        self.open = Some(Open {
            view: merge.into(),
            _done: done,
        });
        cx.notify();
    }

    fn ask_delete(&mut self, tag: &TagInfo, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("discovery-tags-deleteTitle", name = tag.tag.name.clone()),
            msg!("discovery-tags-deleteConfirm"),
        );
        spec.consequences = vec![msg!("discovery-tags-deleteConsequence", count = tag.projects).into()];
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let id = tag.tag.id.clone();
        let done = cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.open = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let projects = this.services.projects.clone();
                    let id = id.clone();
                    let task = cx.background_spawn(async move { projects.delete_tag(&id) });
                    cx.spawn(async move |_, cx| {
                        if let Err(e) = task.await {
                            cx.update(|cx| Toasts::error(Msg::error(&e), ToastOptions::default(), cx));
                        }
                    })
                    .detach();
                }
                cx.notify();
            },
        );
        self.open = Some(Open {
            view: confirm.into(),
            _done: done,
        });
        cx.notify();
    }

    fn row(&self, index: usize, info: &TagInfo, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let name = info.tag.name.clone();
        let dot = Rgb::parse(&info.tag.color).map_or(theme.palette.border_strong, Into::into);
        let (edit, merge, delete) = (info.clone(), info.clone(), info.clone());
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(4.0))
            .when(index > 0, |d| d.border_t_1().border_color(theme.palette.border))
            .child(div().size(px(12.0)).flex_shrink_0().rounded_full().bg(dot))
            .child(div().flex_1().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(&msg!("discovery-tags-projects", count = info.projects), cx)),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("tag-edit-{index}")),
                    IconName::Pencil,
                    msg!("discovery-tags-edit", name = name.clone()),
                )
                .size(ButtonSize::Xs)
                .on_click(cx.listener(move |this, _, window, cx| this.edit(&edit, window, cx))),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("tag-merge-{index}")),
                    IconName::Merge,
                    msg!("discovery-tags-merge", name = name.clone()),
                )
                .size(ButtonSize::Xs)
                .disabled(self.tags.len() < 2)
                .on_click(cx.listener(move |this, _, window, cx| this.merge(&merge, window, cx))),
            )
            .child(
                IconButton::new(
                    SharedString::from(format!("tag-delete-{index}")),
                    IconName::Trash2,
                    msg!("discovery-tags-delete", name = name),
                )
                .size(ButtonSize::Xs)
                .on_click(cx.listener(move |this, _, window, cx| this.ask_delete(&delete, window, cx))),
            )
            .into_any_element()
    }
}

impl Render for TagsManager {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = if self.tags.is_empty() {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&msg!("discovery-tags-none"), cx))
                .into_any_element()
        } else {
            let tags = self.tags.clone();
            div()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .children(tags.iter().enumerate().map(|(i, tag)| self.row(i, tag, cx)))
                .into_any_element()
        };
        let dialog = self.open.as_ref().map(|o| o.view.clone());
        div()
            .child(section(
                &msg!("discovery-tags-title"),
                Some(&msg!("discovery-tags-description")),
                body,
                cx,
            ))
            .children(dialog)
    }
}

/// A dialog over the list closed.
#[derive(Clone, Copy, Debug)]
struct Closed;

/// Renames and recolours a tag.
struct TagEditor {
    services: Arc<Services>,
    id: String,
    title: Msg,
    name: Entity<TextField>,
    color: Entity<TextField>,
    chosen: String,
    error: Option<AppError>,
    saving: bool,
    cancel: FocusHandle,
    save: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<Closed> for TagEditor {}

impl TagEditor {
    fn new(services: Arc<Services>, info: &TagInfo, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tag = &info.tag;
        let chosen = if tag.color.is_empty() {
            DEFAULT_COLOR.to_string()
        } else {
            tag.color.clone()
        };
        let name = cx.new(|cx| {
            let mut f = TextField::new(msg!("discovery-tags-name"), Text::data(""), window, cx);
            f.set_text(&tag.name, window, cx);
            f
        });
        let color = cx.new(|cx| {
            let mut f = TextField::new(
                msg!("discovery-tags-color"),
                Text::data(DEFAULT_COLOR),
                window,
                cx,
            );
            f.set_text(&chosen, window, cx);
            f
        });
        let subscriptions = vec![
            cx.subscribe(&name, |this: &mut Self, _, _: &Changed, cx| {
                this.error = None;
                cx.notify();
            }),
            cx.subscribe_in(&name, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.submit(window, cx);
            }),
            cx.subscribe(&color, |this: &mut Self, field, _: &Changed, cx| {
                let value = field.read(cx).text(cx).trim().to_string();
                if let Some(rgb) = Rgb::parse(&value) {
                    this.chosen = rgb.to_hex();
                    cx.notify();
                }
            }),
        ];
        let (cancel, save) = (cx.focus_handle(), cx.focus_handle());
        let first = name.focus_handle(cx);
        dialog::open(
            vec![
                first.clone(),
                color.focus_handle(cx),
                cancel.clone(),
                save.clone(),
            ],
            window,
            cx,
        );
        window.focus(&first, cx);
        Self {
            services,
            id: tag.id.clone(),
            title: msg!("discovery-tags-editTitle", name = tag.name.clone()),
            name,
            color,
            chosen,
            error: None,
            saving: false,
            cancel,
            save,
            _subscriptions: subscriptions,
        }
    }

    fn name(&self, cx: &gpui::App) -> String {
        self.name
            .read(cx)
            .text(cx)
            .trim()
            .chars()
            .take(MAX_NAME)
            .collect()
    }

    fn pick(&mut self, color: Rgb, window: &mut Window, cx: &mut Context<Self>) {
        self.chosen = color.to_hex();
        let hex = self.chosen.clone();
        self.color.update(cx, |f, cx| f.set_text(&hex, window, cx));
        cx.notify();
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(Closed);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name(cx);
        if self.saving || name.is_empty() {
            return;
        }
        self.saving = true;
        let (projects, id, color) = (
            self.services.projects.clone(),
            self.id.clone(),
            self.chosen.clone(),
        );
        let task = cx.background_spawn(async move { projects.update_tag(&id, &name, &color) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(()) => Self::close(window, cx),
                    Err(e) => {
                        this.error = Some(e);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for TagEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let current = Rgb::parse(&self.chosen);
        let swatches = ACCENT_PRESETS.iter().enumerate().map(|(i, (id, color))| {
            let selected = current == Some(*color);
            let color = *color;
            div()
                .id(("tag-color", i))
                .accessible(Role::RadioButton, t(&accent_label(id), cx))
                .aria_toggled(if selected { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .flex()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded_full()
                .cursor_pointer()
                .bg(color)
                .text_color(color.readable_foreground())
                .when(selected, |d| d.border_2().border_color(theme.palette.text))
                .focus_visible(|s| s.border_2().border_color(theme.palette.text))
                .when(selected, |d| {
                    d.child(Icon::new(IconName::Check).size(IconSize::Xs))
                })
                .on_click(cx.listener(move |this, _, window, cx| this.pick(color, window, cx)))
        });
        let error = self.error.as_ref().map(|e| Text::from(Msg::error(e)));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("tag-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("tag-save", msg!("discovery-tags-save"))
                    .variant(ButtonVariant::Primary)
                    .disabled(self.name(cx).is_empty())
                    .loading(self.saving)
                    .track_focus(&self.save)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(self.title.clone())
            .size(DialogSize::Sm)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(Field::new(msg!("discovery-tags-name"), self.name.clone()).error(error))
                    .child(Field::new(
                        msg!("discovery-tags-color"),
                        div()
                            .id("tag-colors")
                            .accessible(Role::RadioGroup, t(&msg!("discovery-tags-color"), cx))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .children(swatches)
                            .child(div().w(px(1.0)).h(px(20.0)).mx(px(4.0)).bg(theme.palette.border))
                            .child(div().w(px(112.0)).child(self.color.clone())),
                    )),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}

/// Merges a tag into another one.
struct TagMerge {
    services: Arc<Services>,
    id: String,
    title: Msg,
    target: Entity<Select>,
    merging: bool,
    cancel: FocusHandle,
    confirm: FocusHandle,
}

impl EventEmitter<Closed> for TagMerge {}

impl TagMerge {
    fn new(
        services: Arc<Services>,
        info: &TagInfo,
        tags: &[TagInfo],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let options: Vec<SelectOption> = tags
            .iter()
            .filter(|t| t.tag.id != info.tag.id)
            .map(|t| SelectOption::new(t.tag.id.clone(), Text::data(t.tag.name.clone())))
            .collect();
        let first = options.first().map(|o| o.value.clone());
        let target = cx.new(|cx| {
            Select::new(
                "tag-merge-into",
                msg!("discovery-tags-mergeInto"),
                options,
                first,
                cx,
            )
        });
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let select = target.focus_handle(cx);
        dialog::open(vec![select.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&select, cx);
        Self {
            services,
            id: info.tag.id.clone(),
            title: msg!("discovery-tags-mergeTitle", name = info.tag.name.clone()),
            target,
            merging: false,
            cancel,
            confirm,
        }
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(Closed);
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.read(cx).value().map(ToString::to_string) else {
            return;
        };
        if self.merging {
            return;
        }
        self.merging = true;
        let (projects, source) = (self.services.projects.clone(), self.id.clone());
        let task = cx.background_spawn(async move { projects.merge_tags(&source, &target) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.merging = false;
                if let Err(e) = result {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
                Self::close(window, cx);
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for TagMerge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("merge-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("merge-confirm", msg!("discovery-tags-mergeConfirm"))
                    .variant(ButtonVariant::Primary)
                    .disabled(self.target.read(cx).value().is_none())
                    .loading(self.merging)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(self.title.clone())
            .size(DialogSize::Sm)
            .description(msg!("discovery-tags-mergeDescription"))
            .body(Field::new(msg!("discovery-tags-mergeInto"), self.target.clone()))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}
