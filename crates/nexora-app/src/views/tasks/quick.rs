//! The quick entry of a task: what the line typed is read as, and the
//! dialog that opens from anywhere (Ctrl+Shift+N).

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_tasks::quick::{Quick, parse, project};
use nexora_tasks::{NewTask, Priority};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::input::TextField;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant, Icon, IconName, IconSize};

use super::look;
use crate::dialogs::DialogDone;
use crate::tasks::{Tasks, today};

/// What a line is read as, besides its title: the priority, the day, the
/// project and the tags, each with its icon. `None` without any.
pub(crate) fn reading(entry: &Quick, projects: &[(String, String)], cx: &App) -> Option<AnyElement> {
    let theme = cx.global::<Theme>().clone();
    let mut parts: Vec<(IconName, gpui::Hsla, String)> = Vec::new();
    let muted = gpui::Hsla::from(theme.palette.text_muted);
    if let Some(p) = entry.priority.filter(|p| *p != Priority::None) {
        let color = look::priority_color(p, &theme);
        parts.push((IconName::Flag, color, t(&look::priority_label(p), cx).to_string()));
    }
    if let Some(due) = entry.due {
        parts.push((IconName::Calendar, muted, look::day_label(due, today(), cx)));
    }
    if let Some(name) = &entry.project {
        let found = project(name, projects).and_then(|id| projects.iter().find(|(p, _)| p == id));
        parts.push(match found {
            Some((_, title)) => (IconName::FolderGit2, muted, title.clone()),
            None => (
                IconName::AlertTriangle,
                theme.palette.warning.into(),
                t(&msg!("tasks-quickNoProject", name = name.clone()), cx).to_string(),
            ),
        });
    }
    parts.extend(entry.tags.iter().map(|tag| (IconName::Tag, muted, tag.clone())));
    (!parts.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.0))
            .gap_y(px(4.0))
            .text_size(text_px(text::XS.size))
            .children(parts.into_iter().map(|(icon, color, label)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_color(theme.palette.text_muted)
                    .child(Icon::new(icon).size(IconSize::Sm).color(color))
                    .child(label)
            }))
            .into_any_element()
    })
}

/// The dialog.
pub struct QuickAdd {
    tasks: Tasks,
    field: Entity<TextField>,
    projects: Vec<(String, String)>,
    cancel: FocusHandle,
    add: FocusHandle,
    busy: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for QuickAdd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuickAdd").finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for QuickAdd {}

impl QuickAdd {
    /// Opens the dialog, the focus in its field.
    pub fn new(tasks: Tasks, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx
            .new(|cx| TextField::growing(msg!("tasks-title"), msg!("tasks-quickPlaceholder"), 4, window, cx));
        let subscriptions = vec![
            cx.subscribe(&field, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe_in(&field, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.create(window, cx);
            }),
        ];
        let (cancel, add) = (cx.focus_handle(), cx.focus_handle());
        let first = field.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), add.clone()], window, cx);
        window.focus(&first, cx);
        let names = tasks.clone();
        let task = cx.background_spawn(async move { names.project_names() });
        cx.spawn(async move |this, cx| {
            let names = task.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.projects = names;
                cx.notify();
            });
        })
        .detach();
        Self {
            tasks,
            field,
            projects: Vec::new(),
            cancel,
            add,
            busy: false,
            _subscriptions: subscriptions,
        }
    }

    fn entry(&self, cx: &App) -> Quick {
        parse(self.field.read(cx).text(cx), today())
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(DialogDone(None));
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.entry(cx);
        if self.busy || entry.title.is_empty() {
            return;
        }
        self.busy = true;
        let tasks = self.tasks.clone();
        let task = cx.background_spawn(async move { tasks.create_quick(entry, NewTask::default()) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => {
                        Toasts::success(msg!("tasks-created"), ToastOptions::default(), cx);
                        Self::close(window, cx);
                    }
                    Err(e) => super::detail::failed(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for QuickAdd {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = self.entry(cx);
        let empty = entry.title.is_empty();
        let faint = cx.global::<Theme>().palette.text_faint;
        let read = reading(&entry, &self.projects, cx);
        let help = read.is_none();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("quick-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("quick-add", msg!("tasks-create"))
                    .variant(ButtonVariant::Primary)
                    .disabled(empty)
                    .loading(self.busy)
                    .track_focus(&self.add)
                    .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
            );
        let this = cx.entity().downgrade();
        Dialog::new(Text::from(msg!("tasks-new")))
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(self.field.clone())
                    .children(read)
                    .when(help, |d| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(faint)
                                .child(t(&msg!("tasks-quickHelp"), cx)),
                        )
                    }),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}
