//! The dialogs that put a repository on GitHub: publish an existing one.

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant};

use crate::github::{GitHubService, PublishRequest};

/// Longest description GitHub accepts.
const MAX_DESCRIPTION: usize = 350;
/// The owner value of the account (not an organisation).
const ME: &str = "@me";

/// A name GitHub accepts, from a project's title: spaces and other
/// characters become dashes.
pub(crate) fn repository_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .take(100)
        .collect();
    name
}

/// The dialog was closed; `true` when the repository was published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogClosed(pub bool);

/// A view that holds [`PublishFields`].
pub(super) trait HasPublishFields: Sized + 'static {
    /// The fields.
    fn fields(&mut self) -> &mut PublishFields;
}

/// Owner, name, description and visibility of a repository to publish.
pub(super) struct PublishFields {
    pub(super) owner: Entity<Select>,
    pub(super) org: String,
    pub(super) name: Entity<TextField>,
    pub(super) name_value: String,
    pub(super) description: Entity<TextField>,
    pub(super) description_value: String,
    pub(super) private: bool,
}

impl PublishFields {
    pub(super) fn new<V: Render>(
        github: &GitHubService,
        name: &str,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        let login = github
            .status()
            .ok()
            .and_then(|s| s.account)
            .map_or_else(String::new, |a| a.login);
        let owner = cx.new(|cx| {
            Select::new(
                "github-owner",
                msg!("github-dialogs-owner"),
                vec![SelectOption::new(ME, Text::data(login.clone()))],
                Some(SharedString::from(ME)),
                cx,
            )
        });
        let name_field = cx.new(|cx| {
            let mut f = TextField::new(msg!("github-dialogs-name"), Text::data(""), window, cx);
            f.set_text(name, window, cx);
            f
        });
        let description =
            cx.new(|cx| TextField::new(msg!("github-dialogs-description"), Text::data(""), window, cx));
        // The organisations come from GitHub.
        let gh = github.clone();
        let task = cx.background_spawn(async move { gh.organizations() });
        let select = owner.clone();
        cx.spawn(async move |_, cx| {
            if let Ok(orgs) = task.await {
                select.update(cx, |s, cx| {
                    let mut options = vec![SelectOption::new(ME, Text::data(login))];
                    options.extend(
                        orgs.into_iter()
                            .map(|o| SelectOption::new(o.login.clone(), Text::data(o.login))),
                    );
                    s.set_options(options, cx);
                });
            }
        })
        .detach();
        Self {
            owner,
            org: String::new(),
            name: name_field,
            name_value: name.to_string(),
            description,
            description_value: String::new(),
            private: true,
        }
    }

    pub(super) fn valid(&self) -> bool {
        nexora_github::valid_name(&self.name_value).is_ok()
    }

    pub(super) fn request(&self) -> PublishRequest {
        PublishRequest {
            name: self.name_value.clone(),
            description: self.description_value.trim().to_string(),
            org: self.org.clone(),
            private: self.private,
        }
    }

    /// Follows the fields into the view that holds them.
    pub(super) fn subscribe<V: HasPublishFields + Render>(&self, cx: &mut Context<V>) -> Vec<Subscription> {
        vec![
            cx.subscribe(&self.owner, |this: &mut V, _, e: &SelectChanged, cx| {
                this.fields().org = if e.0.as_ref() == ME {
                    String::new()
                } else {
                    e.0.to_string()
                };
                cx.notify();
            }),
            cx.subscribe(&self.name, |this: &mut V, _, e: &Changed, cx| {
                this.fields().name_value = e.0.replace(' ', "-").chars().take(100).collect();
                cx.notify();
            }),
            cx.subscribe(&self.description, |this: &mut V, _, e: &Changed, cx| {
                this.fields().description_value = e.0.chars().take(MAX_DESCRIPTION).collect();
                cx.notify();
            }),
        ]
    }

    /// The fields; the owner and the visibility only `with_owner`.
    pub(super) fn render(
        &self,
        with_owner: bool,
        on_private: impl Fn(bool, &mut Window, &mut gpui::App) + 'static,
    ) -> impl IntoElement {
        let invalid = !self.name_value.is_empty() && !self.valid();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(with_owner, |d| {
                d.child(Field::new(msg!("github-dialogs-owner"), self.owner.clone()))
            })
            .child(
                Field::new(msg!("github-dialogs-name"), self.name.clone())
                    .error(invalid.then(|| msg!("github-dialogs-invalidName").into())),
            )
            .child(Field::new(
                msg!("github-dialogs-description"),
                self.description.clone(),
            ))
            .when(with_owner, |d| {
                d.child(
                    Checkbox::new("github-private", msg!("github-dialogs-private"), self.private)
                        .on_change(on_private),
                )
            })
    }
}

/// Publishes a project's repository on GitHub. It opens itself when created.
pub struct PublishDialog {
    github: GitHubService,
    project_id: String,
    fields: PublishFields,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for PublishDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PublishDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<DialogClosed> for PublishDialog {}

impl HasPublishFields for PublishDialog {
    fn fields(&mut self) -> &mut PublishFields {
        &mut self.fields
    }
}

impl PublishDialog {
    /// Opens the dialog, the name proposed from the project's title.
    pub fn new(
        github: GitHubService,
        project_id: String,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = PublishFields::new(&github, &repository_name(title), window, cx);
        let subscriptions = fields.subscribe(cx);
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let first = fields.name.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&first, cx);
        Self {
            github,
            project_id,
            fields,
            busy: false,
            error: None,
            cancel,
            confirm,
            closed: false,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, published: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && !published) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(DialogClosed(published));
    }

    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.fields.valid() {
            return;
        }
        self.busy = true;
        self.error = None;
        let request = self.fields.request();
        let (github, id) = (self.github.clone(), self.project_id.clone());
        let task = cx.background_spawn(async move { github.publish(&id, &request).map(|()| request.name) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(name) => {
                        Toasts::success(
                            msg!("github-dialogs-published", name = name),
                            ToastOptions::default(),
                            cx,
                        );
                        this.close(true, window, cx);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for PublishDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let toggle = this.clone();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("publish-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(false, window, cx))),
            )
            .child(
                Button::new("publish-confirm", msg!("github-dialogs-publish"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!self.fields.valid())
                    .loading(self.busy)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(|this, _, window, cx| this.publish(window, cx))),
            );
        let error = self.error.as_ref().map(|e| {
            let message = t(&Msg::error(e), cx);
            div()
                .id("publish-error")
                .accessible(Role::Alert, message.clone())
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.danger)
                .child(message)
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(self.fields.render(true, move |on, _, cx| {
                let _ = toggle.update(cx, |this, cx| {
                    this.fields.private = on;
                    cx.notify();
                });
            }))
            .when_some(error, ParentElement::child);
        Dialog::new(msg!("github-dialogs-publishTitle"))
            .size(DialogSize::Sm)
            .description(msg!("github-dialogs-publishDescription"))
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(false, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::repository_name;

    #[test]
    fn a_title_becomes_a_repository_name() {
        assert_eq!(repository_name("My project"), "My-project");
        assert_eq!(repository_name("café.rs"), "caf-.rs");
        assert_eq!(repository_name(&"a".repeat(150)).len(), 100);
    }
}
