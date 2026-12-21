//! The dialogs that bring a repository to this computer: clone one (of the
//! account or from a URL), or create a new one, published or not.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::Repository;
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Checkbox, Choice, SegmentedControl};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::Badge;
use nexora_widgets::field::Field;
use nexora_widgets::input::{SearchInput, TextField};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::dialogs::{HasPublishFields, PublishFields};
use crate::github::{CreateRequest, GitHubService};
use crate::views::projects::actions::choose_folder;

/// `.gitignore` templates offered (names of GitHub's templates).
const GITIGNORES: [&str; 8] = [
    "Go",
    "Node",
    "Python",
    "Rust",
    "Java",
    "VisualStudio",
    "Unity",
    "Dotnet",
];
/// Licences offered (keys of GitHub's licences).
const LICENSES: [&str; 6] = [
    "mit",
    "apache-2.0",
    "bsd-3-clause",
    "mpl-2.0",
    "gpl-3.0",
    "unlicense",
];
/// No template.
const NONE: &str = "none";
/// Most repositories of the account listed.
const MAX_LISTED: usize = 200;

/// The folder name of a clone URL (`…/app.git` → `app`).
pub(crate) fn name_from_url(url: &str) -> String {
    let last = url
        .trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or_default();
    let cut = last.len().saturating_sub(4);
    match (last.get(..cut), last.get(cut..)) {
        (Some(stem), Some(ext)) if ext.eq_ignore_ascii_case(".git") => stem.to_string(),
        _ => last.to_string(),
    }
}

/// The dialog was closed; with the project created or cloned, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done(pub Option<String>);

fn error_line(id: &'static str, error: Option<&AppError>, cx: &gpui::App) -> Option<impl IntoElement> {
    let theme = cx.global::<Theme>();
    error.map(|e| {
        let message = t(&Msg::error(e), cx);
        div()
            .id(id)
            .accessible(Role::Alert, message.clone())
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.danger)
            .child(message)
    })
}

/// The folder that receives the repository, chosen with the system picker.
fn folder_field<V: 'static>(
    value: &str,
    cx: &mut Context<V>,
    on_pick: impl Fn(&mut V, String, &mut Context<V>) + Clone + 'static,
) -> impl IntoElement {
    let theme = cx.global::<Theme>().clone();
    let shown = if value.is_empty() {
        t(&msg!("github-dialogs-noFolder"), cx).to_string()
    } else {
        value.to_string()
    };
    let view = cx.entity().downgrade();
    Field::new(
        msg!("github-dialogs-parent"),
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::XS.size))
                    .child(shown),
            )
            .child(
                Button::new("github-choose-folder", msg!("github-dialogs-choose"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::FolderOpen)
                    .on_click(move |_, _, cx| {
                        let on_pick = on_pick.clone();
                        let _ = view.update(cx, |_, cx| {
                            choose_folder(&msg!("github-dialogs-parent"), cx, move |this, path, cx| {
                                on_pick(this, path, cx);
                                cx.notify();
                            });
                        });
                    }),
            ),
    )
}

/// Clones a repository of the account, or any network URL, into a chosen
/// folder. It opens itself when created.
#[allow(clippy::struct_excessive_bools, reason = "states of the dialog")]
pub struct CloneDialog {
    github: GitHubService,
    connected: bool,
    from_account: bool,
    repos: Option<Result<Vec<Repository>, AppError>>,
    search: Entity<SearchInput>,
    filter: String,
    url_field: Entity<TextField>,
    url: String,
    name_field: Entity<TextField>,
    name: String,
    parent: String,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CloneDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloneDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<Done> for CloneDialog {}

impl CloneDialog {
    /// Opens the dialog; the account's repositories are read when connected.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let connected = github.connected();
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-dialogs-searchRepos"),
                msg!("github-dialogs-searchRepos"),
                window,
                cx,
            )
        });
        let url_field = cx.new(|cx| {
            TextField::new(
                msg!("github-dialogs-url"),
                msg!("github-dialogs-urlPlaceholder"),
                window,
                cx,
            )
        });
        let name_field =
            cx.new(|cx| TextField::new(msg!("github-dialogs-folderName"), Text::data(""), window, cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.filter = e.0.trim().to_lowercase();
                cx.notify();
            }),
            cx.subscribe_in(
                &url_field,
                window,
                |this: &mut Self, _, e: &Changed, window, cx| {
                    this.set_url(e.0.trim(), window, cx);
                },
            ),
            cx.subscribe(&name_field, |this: &mut Self, _, e: &Changed, cx| {
                this.name = e.0.chars().take(255).collect();
                cx.notify();
            }),
        ];
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let first = if connected {
            search.focus_handle(cx)
        } else {
            url_field.focus_handle(cx)
        };
        dialog::open(vec![first.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&first, cx);
        let parent = github.repositories_folder().display().to_string();
        let mut this = Self {
            github,
            connected,
            from_account: connected,
            repos: None,
            search,
            filter: String::new(),
            url_field,
            url: String::new(),
            name_field,
            name: String::new(),
            parent,
            busy: false,
            error: None,
            cancel,
            confirm,
            closed: false,
            _subscriptions: subscriptions,
        };
        if connected {
            this.load(cx);
        }
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let task = cx.background_spawn(async move { github.user_repositories(false) });
        cx.spawn(async move |this, cx| {
            let repos = task.await;
            let _ = this.update(cx, |this, cx| {
                this.repos = Some(repos);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_url(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.url == url {
            return;
        }
        self.url = url.to_string();
        let name = name_from_url(url);
        self.name_field.update(cx, |f, cx| f.set_text(&name, window, cx));
        self.name = name;
        self.error = None;
        cx.notify();
    }

    fn close(&mut self, project: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && project.is_none()) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(Done(project));
    }

    fn ready(&self) -> bool {
        !self.url.is_empty() && !self.name.trim().is_empty() && !self.parent.is_empty()
    }

    fn clone_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.ready() {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, url, parent, name) = (
            self.github.clone(),
            self.url.clone(),
            self.parent.clone(),
            self.name.trim().to_string(),
        );
        let task =
            cx.background_spawn(
                async move { github.clone_repository(&url, &parent, &name).map(|id| (id, name)) },
            );
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok((id, name)) => {
                        Toasts::success(
                            msg!("github-dialogs-cloned", name = name),
                            ToastOptions::default(),
                            cx,
                        );
                        this.close(Some(id), window, cx);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn account_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        if !self.connected {
            return div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("github-dialogs-connectToList"), cx))
                .into_any_element();
        }
        let rows: Vec<AnyElement> = match &self.repos {
            None => Vec::new(),
            Some(Err(e)) => vec![t(&Msg::error(e), cx).into_any_element()],
            Some(Ok(repos)) => {
                let shown: Vec<&Repository> = repos
                    .iter()
                    .filter(|r| r.full_name.to_lowercase().contains(&self.filter))
                    .take(MAX_LISTED)
                    .collect();
                if shown.is_empty() {
                    vec![
                        div()
                            .p(px(12.0))
                            .text_size(text_px(text::SM.size))
                            .text_color(theme.palette.text_faint)
                            .child(t(&msg!("github-dialogs-noRepo"), cx))
                            .into_any_element(),
                    ]
                } else {
                    shown
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| {
                            let url = r.clone_url.clone();
                            let selected = self.url == url;
                            div()
                                .id(("github-clone-repo", i))
                                .accessible(Role::ListBoxOption, r.full_name.clone())
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(8.0))
                                .py(px(6.0))
                                .cursor_pointer()
                                .text_size(text_px(text::SM.size))
                                .when(selected, |d| d.bg(theme.accent.color.alpha(0.15)))
                                .hover(|s| s.bg(theme.palette.surface_hover))
                                .child(div().flex_1().min_w_0().truncate().child(r.full_name.clone()))
                                .when(r.private, |d| {
                                    d.child(Badge::new(msg!("github-visibility-private")))
                                })
                                .when(r.fork, |d| d.child(Badge::new(msg!("github-table-fork"))))
                                .on_click(
                                    cx.listener(move |this, _, window, cx| this.set_url(&url, window, cx)),
                                )
                                .into_any_element()
                        })
                        .collect()
                }
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.search.clone())
            .child(
                div()
                    .id("github-clone-list")
                    .accessible(Role::ListBox, t(&msg!("github-dialogs-yourRepos"), cx))
                    .flex()
                    .flex_col()
                    .max_h(px(224.0))
                    .overflow_y_scroll()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .children(rows)
                    .scrollbar(),
            )
            .into_any_element()
    }
}

impl Render for CloneDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let pick = this.clone();
        let source = SegmentedControl::new(
            "github-clone-source",
            msg!("github-dialogs-source"),
            vec![
                Choice::new("account", msg!("github-dialogs-fromAccount")),
                Choice::new("url", msg!("github-dialogs-fromURL")),
            ],
            if self.from_account { "account" } else { "url" },
        )
        .on_change(move |value, _, cx| {
            let _ = pick.update(cx, |this, cx| {
                this.from_account = value.as_ref() == "account";
                cx.notify();
            });
        });
        let from = if self.from_account {
            self.account_list(cx)
        } else {
            Field::new(msg!("github-dialogs-url"), self.url_field.clone())
                .description(msg!("github-dialogs-urlHelp"))
                .into_any_element()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(source)
            .child(from)
            .child(folder_field(&self.parent, cx, |this: &mut Self, path, _| {
                this.parent = path;
            }))
            .child(Field::new(
                msg!("github-dialogs-folderName"),
                self.name_field.clone(),
            ))
            .children(error_line("github-clone-error", self.error.as_ref(), cx));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("clone-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new("clone-confirm", msg!("github-dialogs-clone"))
                    .variant(ButtonVariant::Primary)
                    .disabled(!self.ready())
                    .loading(self.busy)
                    .track_focus(&self.confirm)
                    .on_click(cx.listener(|this, _, window, cx| this.clone_now(window, cx))),
            );
        Dialog::new(msg!("github-dialogs-cloneTitle"))
            .size(DialogSize::Md)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(None, window, cx));
            })
    }
}

/// Creates a repository on this computer, published on GitHub when asked.
/// It opens itself when created.
#[allow(clippy::struct_excessive_bools, reason = "choices of the dialog")]
pub struct CreateDialog {
    github: GitHubService,
    connected: bool,
    parent: String,
    fields: PublishFields,
    gitignore: Entity<Select>,
    gitignore_value: String,
    license: Entity<Select>,
    license_value: String,
    readme: bool,
    publish: bool,
    busy: bool,
    error: Option<AppError>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    closed: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CreateDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<Done> for CreateDialog {}

impl HasPublishFields for CreateDialog {
    fn fields(&mut self) -> &mut PublishFields {
        &mut self.fields
    }
}

fn template_select<V: 'static>(
    id: &'static str,
    label: Msg,
    values: &[&str],
    upper: bool,
    cx: &mut Context<V>,
) -> Entity<Select> {
    let mut options = vec![SelectOption::new(NONE, msg!("github-dialogs-none"))];
    options.extend(values.iter().map(|v| {
        let shown = if upper { v.to_uppercase() } else { (*v).to_string() };
        SelectOption::new(*v, Text::data(shown))
    }));
    cx.new(|cx| Select::new(id, label, options, Some(SharedString::from(NONE)), cx))
}

impl CreateDialog {
    /// Opens the dialog.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let connected = github.connected();
        let fields = PublishFields::new(&github, "", window, cx);
        let gitignore = template_select(
            "github-gitignore",
            msg!("github-dialogs-gitignore"),
            &GITIGNORES,
            false,
            cx,
        );
        let license = template_select(
            "github-license",
            msg!("github-dialogs-license"),
            &LICENSES,
            true,
            cx,
        );
        let mut subscriptions = fields.subscribe(cx);
        subscriptions.push(
            cx.subscribe(&gitignore, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.gitignore_value = e.0.to_string();
                cx.notify();
            }),
        );
        subscriptions.push(
            cx.subscribe(&license, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.license_value = e.0.to_string();
                cx.notify();
            }),
        );
        let (cancel, confirm) = (cx.focus_handle(), cx.focus_handle());
        let first = fields.name.focus_handle(cx);
        dialog::open(vec![first.clone(), cancel.clone(), confirm.clone()], window, cx);
        window.focus(&first, cx);
        let parent = github.repositories_folder().display().to_string();
        Self {
            github,
            connected,
            parent,
            fields,
            gitignore,
            gitignore_value: NONE.into(),
            license,
            license_value: NONE.into(),
            readme: true,
            publish: false,
            busy: false,
            error: None,
            cancel,
            confirm,
            closed: false,
            _subscriptions: subscriptions,
        }
    }

    fn close(&mut self, project: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closed || (self.busy && project.is_none()) {
            return;
        }
        self.closed = true;
        dialog::close(window, cx);
        cx.emit(Done(project));
    }

    fn ready(&self) -> bool {
        !self.parent.is_empty() && self.fields.valid()
    }

    fn request(&self) -> CreateRequest {
        let template = |v: &str| if v == NONE { String::new() } else { v.to_string() };
        let publish = self.fields.request();
        CreateRequest {
            parent: self.parent.clone(),
            name: publish.name,
            description: publish.description,
            readme: self.readme,
            gitignore: template(&self.gitignore_value),
            license: template(&self.license_value),
            publish: self.publish,
            org: publish.org,
            private: publish.private,
        }
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.ready() {
            return;
        }
        self.busy = true;
        self.error = None;
        let request = self.request();
        let github = self.github.clone();
        let task = cx.background_spawn(async move {
            github
                .create_repository(&request)
                .map(|id| (id, request.name, request.publish))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok((id, name, published)) => {
                        let done = if published {
                            msg!("github-dialogs-createdPublished", name = name)
                        } else {
                            msg!("github-dialogs-created", name = name)
                        };
                        Toasts::success(done, ToastOptions::default(), cx);
                        this.close(Some(id), window, cx);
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

impl Render for CreateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let (readme, publish, private) = (this.clone(), this.clone(), this.clone());
        let templates = div()
            .flex()
            .gap(px(12.0))
            .child(div().w(px(176.0)).child(Field::new(
                msg!("github-dialogs-gitignore"),
                self.gitignore.clone(),
            )))
            .child(
                div()
                    .w(px(176.0))
                    .child(Field::new(msg!("github-dialogs-license"), self.license.clone())),
            );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(folder_field(&self.parent, cx, |this: &mut Self, path, _| {
                this.parent = path;
            }))
            .child(self.fields.render(self.publish, move |on, _, cx| {
                let _ = private.update(cx, |this, cx| {
                    this.fields.private = on;
                    cx.notify();
                });
            }))
            .when(self.connected, |d| d.child(templates))
            .when(!self.connected, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(t(&msg!("github-dialogs-templatesNeedAccount"), cx)),
                )
            })
            .child(
                Checkbox::new("github-readme", msg!("github-dialogs-readme"), self.readme).on_change(
                    move |on, _, cx| {
                        let _ = readme.update(cx, |this, cx| {
                            this.readme = on;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                Checkbox::new(
                    "github-publish-too",
                    msg!("github-dialogs-publishToo"),
                    self.publish,
                )
                .disabled(!self.connected)
                .on_change(move |on, _, cx| {
                    let _ = publish.update(cx, |this, cx| {
                        this.publish = on;
                        cx.notify();
                    });
                }),
            )
            .children(error_line("github-create-error", self.error.as_ref(), cx));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("create-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new(
                    "create-confirm",
                    if self.publish {
                        msg!("github-dialogs-createAndPublish")
                    } else {
                        msg!("github-dialogs-create")
                    },
                )
                .variant(ButtonVariant::Primary)
                .disabled(!self.ready())
                .loading(self.busy)
                .track_focus(&self.confirm)
                .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
            );
        Dialog::new(msg!("github-dialogs-createTitle"))
            .size(DialogSize::Md)
            .body(body)
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |d, cx| d.close(None, window, cx));
            })
    }
}

#[cfg(test)]
mod tests {
    use super::name_from_url;

    #[test]
    fn the_folder_name_comes_from_the_url() {
        assert_eq!(name_from_url("https://github.com/octo/app.git"), "app");
        assert_eq!(name_from_url("git@github.com:octo/App.GIT"), "App");
        assert_eq!(name_from_url("ssh://git@github.com/octo/tool/"), "tool");
        assert_eq!(name_from_url(""), "");
        assert_eq!(name_from_url("dépôt"), "dépôt", "no panic on a multibyte name");
    }
}
