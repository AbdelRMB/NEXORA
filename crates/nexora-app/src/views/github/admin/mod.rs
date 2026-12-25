//! The administration of a repository on GitHub: its general settings, who
//! has access to it, how its branches are protected, what it is
//! connected to, what its workflows are given and its danger zone. Only what changed is sent, and what
//! cannot be undone is confirmed first.

mod integrations;
mod people;
mod protection;
mod section;
mod workflows;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{RepoOption, RepoSettings, valid_name};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::dialog::{self, ConfirmDialog, ConfirmOutcome, Confirmation, Dialog, DialogSize};
use nexora_widgets::feedback::{ErrorState, Spinner};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::navigation::{TabItem, Tabs};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant};

use self::integrations::Integrations;
use self::people::People;
use self::protection::Protection;
use self::section::{HEIGHT, error_line, notice};
use self::workflows::Workflows;
use super::conversation::Loading;
use crate::github::{GitHubService, RepoAdmin};

/// The dialog was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminClosed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    General,
    People,
    Protection,
    Integrations,
    Workflows,
    Danger,
}

impl Part {
    const ALL: [Self; 6] = [
        Self::General,
        Self::People,
        Self::Protection,
        Self::Integrations,
        Self::Workflows,
        Self::Danger,
    ];

    const fn key(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::People => "people",
            Self::Protection => "protection",
            Self::Integrations => "integrations",
            Self::Workflows => "workflows",
            Self::Danger => "danger",
        }
    }

    const fn label(self) -> Msg {
        match self {
            Self::General => msg!("github-admin-general"),
            Self::People => msg!("github-admin-people"),
            Self::Protection => msg!("github-admin-protection"),
            Self::Integrations => msg!("github-admin-integrations"),
            Self::Workflows => msg!("github-admin-workflows"),
            Self::Danger => msg!("github-admin-danger"),
        }
    }
}

/// What is sent to GitHub.
#[derive(Clone, Debug)]
enum Action {
    Save(Box<RepoSettings>),
    Archive(bool),
    Transfer(String),
    /// The repository `owner/name`, as the user typed it.
    Delete(String),
}

const fn option_label(option: RepoOption) -> Msg {
    match option {
        RepoOption::Issues => msg!("github-admin-option-issues"),
        RepoOption::Wiki => msg!("github-admin-option-wiki"),
        RepoOption::Discussions => msg!("github-admin-option-discussions"),
        RepoOption::Projects => msg!("github-admin-option-projects"),
        RepoOption::Template => msg!("github-admin-option-template"),
        RepoOption::Merge => msg!("github-admin-option-merge"),
        RepoOption::Squash => msg!("github-admin-option-squash"),
        RepoOption::Rebase => msg!("github-admin-option-rebase"),
        RepoOption::AutoMerge => msg!("github-admin-option-autoMerge"),
        RepoOption::DeleteBranch => msg!("github-admin-option-deleteBranch"),
    }
}

/// The administration of a repository.
pub struct AdminDialog {
    github: GitHubService,
    project: String,
    part: Part,
    /// Read when first shown.
    people: Option<Entity<People>>,
    protection: Option<Entity<Protection>>,
    integrations: Option<Entity<Integrations>>,
    workflows: Option<Entity<Workflows>>,
    loaded: Loading<RepoAdmin>,
    /// The settings chosen; the texts are in the fields.
    draft: RepoSettings,
    name: Entity<TextField>,
    about: Entity<TextField>,
    site: Entity<TextField>,
    topics: Entity<TextField>,
    visibility: Entity<Select>,
    branch: Entity<Select>,
    new_owner: Entity<TextField>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    busy: bool,
    error: Option<AppError>,
    close: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for AdminDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<AdminClosed> for AdminDialog {}

fn visibilities(admin: &RepoAdmin) -> Vec<SelectOption> {
    let mut list = vec![
        SelectOption::new("public", msg!("github-visibility-public")),
        SelectOption::new("private", msg!("github-visibility-private")),
    ];
    // Only the organizations of an enterprise have it.
    if admin.settings.visibility == "internal" {
        list.push(SelectOption::new("internal", msg!("github-visibility-internal")));
    }
    list
}

impl AdminDialog {
    /// The administration of the repository of `project`, read in the
    /// background.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |label: Msg, hint: Text, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, hint, window, cx))
        };
        let name = field(msg!("github-admin-name"), Text::data(""), window, cx);
        let about = field(msg!("github-admin-description"), Text::data(""), window, cx);
        let site = field(msg!("github-admin-site"), Text::data("https://"), window, cx);
        let topics = field(
            msg!("github-admin-topics"),
            msg!("github-admin-topicsHint").into(),
            window,
            cx,
        );
        let new_owner = field(
            msg!("github-admin-newOwner"),
            msg!("github-admin-newOwner").into(),
            window,
            cx,
        );
        let visibility = cx.new(|cx| {
            Select::new(
                "github-admin-visibility",
                msg!("github-admin-visibility"),
                Vec::new(),
                None,
                cx,
            )
        });
        let branch = cx.new(|cx| {
            Select::new(
                "github-admin-branch",
                msg!("github-admin-branch"),
                Vec::new(),
                None,
                cx,
            )
            .searchable()
        });
        let mut subscriptions: Vec<Subscription> = [&name, &about, &site, &topics, &new_owner]
            .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
            .into();
        subscriptions.push(
            cx.subscribe(&visibility, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.draft.visibility = e.0.to_string();
                cx.notify();
            }),
        );
        subscriptions.push(
            cx.subscribe(&branch, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.draft.default_branch = e.0.to_string();
                cx.notify();
            }),
        );
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        window.focus(&close, cx);
        let mut this = Self {
            github,
            project,
            part: Part::General,
            people: None,
            protection: None,
            integrations: None,
            workflows: None,
            loaded: Loading::Busy,
            draft: RepoSettings::default(),
            name,
            about,
            site,
            topics,
            visibility,
            branch,
            new_owner,
            confirm: None,
            busy: false,
            error: None,
            close,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.loaded = Loading::Busy;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.repo_admin(&project) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(admin) => this.show(admin, window, cx),
                    Err(e) => this.loaded = Loading::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, admin: RepoAdmin, window: &mut Window, cx: &mut Context<Self>) {
        let s = admin.settings.clone();
        let topics = s.topics.join(" ");
        for (field, text) in [
            (&self.name, &s.name),
            (&self.about, &s.description),
            (&self.site, &s.site),
            (&self.topics, &topics),
        ] {
            field.update(cx, |f, cx| f.load_text(text, window, cx));
        }
        self.visibility.update(cx, |v, cx| {
            v.set_options(visibilities(&admin), cx);
            v.set_value(Some(s.visibility.clone().into()), cx);
            v.set_disabled(!admin.admin || admin.archived || admin.fork, cx);
        });
        self.branch.update(cx, |b, cx| {
            let names = admin.branches.iter();
            b.set_options(
                names
                    .map(|n| SelectOption::new(n.clone(), Text::data(n.clone())))
                    .collect(),
                cx,
            );
            let chosen = (!s.default_branch.is_empty()).then(|| SharedString::from(s.default_branch.clone()));
            b.set_value(chosen, cx);
            b.set_disabled(!admin.admin || admin.archived, cx);
        });
        self.draft = s;
        self.loaded = Loading::Ready(admin);
        if self.part == Part::General && window.focused(cx).is_none_or(|f| f == self.close) {
            window.focus(&self.name.focus_handle(cx), cx);
        }
    }

    /// The settings as they are in the form.
    fn typed(&self, cx: &Context<Self>) -> RepoSettings {
        let text = |f: &Entity<TextField>| f.read(cx).text(cx).trim().to_string();
        let mut topics: Vec<String> = Vec::new();
        for topic in text(&self.topics).to_lowercase().split([' ', ',']) {
            if !topic.is_empty() && !topics.iter().any(|t| t == topic) {
                topics.push(topic.to_string());
            }
        }
        RepoSettings {
            name: text(&self.name),
            description: text(&self.about),
            site: text(&self.site),
            topics,
            ..self.draft.clone()
        }
    }

    /// The field refused, when the form cannot be sent.
    fn refused(settings: &RepoSettings) -> Option<String> {
        let e = settings.validate().err()?;
        e.params().get("field").cloned()
    }

    /// Asks when the change has consequences elsewhere, then saves.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(admin) = &self.loaded else {
            return;
        };
        let now = self.typed(cx);
        let was = &admin.settings;
        let mut consequences: Vec<Text> = Vec::new();
        if now.name != was.name {
            consequences.push(msg!("github-admin-renameWhat", count = admin.clones.len()).into());
        }
        if now.visibility != was.visibility {
            consequences.push(if now.visibility == "public" {
                msg!("github-admin-publicWhat").into()
            } else {
                msg!("github-admin-privateWhat").into()
            });
        }
        if now.default_branch != was.default_branch {
            consequences.push(msg!("github-admin-branchWhat", branch = now.default_branch.clone()).into());
        }
        let action = Action::Save(Box::new(now));
        if consequences.is_empty() {
            self.send(action, window, cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!("github-admin-saveTitle", name = admin.full_name()),
            msg!("github-pulls-editSave"),
        );
        spec.consequences = consequences;
        spec.danger = false;
        self.ask(spec, action, window, cx);
    }

    fn ask(&mut self, spec: Confirmation, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirm.is_some() || self.busy {
            return;
        }
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut action = Some(action);
        let answered = cx.subscribe_in(
            &confirm,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(action) = action.take()
                {
                    this.send(action, window, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((confirm, answered));
        cx.notify();
    }

    fn send(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Loading::Ready(admin) = &self.loaded else {
            return;
        };
        self.busy = true;
        self.error = None;
        let was = admin.settings.clone();
        let name = admin.full_name();
        let done = match &action {
            Action::Save(_) => msg!("github-admin-saved"),
            Action::Archive(true) => msg!("github-admin-archived", name = name),
            Action::Archive(false) => msg!("github-admin-unarchived", name = name),
            Action::Transfer(to) => msg!("github-admin-transferred", name = name, owner = to.clone()),
            Action::Delete(_) => msg!("github-admin-deleted", name = name),
        };
        // Nothing is left to administer.
        let gone = matches!(action, Action::Delete(_) | Action::Transfer(_));
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move {
            match action {
                Action::Save(now) => github.edit_repo(&project, &was, &now),
                Action::Archive(on) => github.archive_repo(&project, on),
                Action::Transfer(to) => github.transfer_repo(&project, &to),
                Action::Delete(name) => github.delete_repo(&project, &name),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                // The button pressed may be disabled now: the keys would be
                // lost with it.
                window.focus(&this.close, cx);
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        if gone {
                            Self::close(window, cx);
                        } else {
                            this.load(window, cx);
                        }
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(AdminClosed);
    }

    fn options(
        &self,
        title: &Msg,
        options: &[RepoOption],
        locked: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let switches: Vec<Switch> = options
            .iter()
            .map(|&option| {
                let this = cx.entity().downgrade();
                Switch::new(
                    ("github-admin-option", option as usize),
                    option_label(option),
                    self.draft.has(option),
                )
                .disabled(locked)
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.draft.set(option, on);
                        cx.notify();
                    });
                })
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(t(title, cx)),
            )
            .children(switches)
    }

    fn general(&self, admin: &RepoAdmin, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let locked = !admin.admin || admin.archived;
        let refused = Self::refused(&self.typed(cx));
        let wrong =
            |field: &str, m: Msg| -> Option<Text> { (refused.as_deref() == Some(field)).then(|| m.into()) };
        let note = if admin.archived {
            Some(msg!("github-admin-isArchived"))
        } else {
            (!admin.admin).then(|| msg!("github-admin-notAdmin"))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .children(note.map(|m| notice(&m, theme, cx)))
            .child(
                Field::new(msg!("github-admin-name"), self.name.clone())
                    .error(wrong("name", msg!("github-admin-badName"))),
            )
            .child(
                Field::new(msg!("github-admin-description"), self.about.clone())
                    .error(wrong("description", msg!("github-admin-badDescription"))),
            )
            .child(
                Field::new(msg!("github-admin-site"), self.site.clone())
                    .error(wrong("site", msg!("github-admin-badSite"))),
            )
            .child(
                Field::new(msg!("github-admin-topics"), self.topics.clone())
                    .error(wrong("topics", msg!("github-admin-badTopics"))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(div().flex_1().min_w_0().child(Field::new(
                        msg!("github-admin-visibility"),
                        self.visibility.clone(),
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Field::new(msg!("github-admin-branch"), self.branch.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(32.0))
                    .pt(px(4.0))
                    .child(self.options(
                        &msg!("github-admin-features"),
                        &RepoOption::FEATURES,
                        locked,
                        theme,
                        cx,
                    ))
                    .child(self.options(
                        &msg!("github-admin-merges"),
                        &RepoOption::MERGES,
                        locked,
                        theme,
                        cx,
                    )),
            )
            .when(refused.as_deref() == Some("merge"), |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.danger)
                        .child(t(&msg!("github-admin-badMerge"), cx)),
                )
            })
            .into_any_element()
    }

    fn archive_line(&self, admin: &RepoAdmin, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let locked = !admin.admin || self.busy;
        let line = if admin.archived {
            danger_line(
                &msg!("github-admin-unarchive"),
                &msg!("github-admin-unarchiveHint"),
                theme,
                cx,
            )
        } else {
            danger_line(
                &msg!("github-admin-archive"),
                &msg!("github-admin-archiveHint"),
                theme,
                cx,
            )
        };
        let (archived, name) = (admin.archived, admin.full_name());
        line.child(
            Button::new(
                "github-admin-archive",
                if archived {
                    msg!("github-admin-unarchiveAction")
                } else {
                    msg!("github-admin-archiveAction")
                },
            )
            .variant(if archived {
                ButtonVariant::Secondary
            } else {
                ButtonVariant::Danger
            })
            .size(ButtonSize::Sm)
            .disabled(locked)
            .on_click(cx.listener(move |this, _, window, cx| {
                let (title, action) = if archived {
                    (
                        msg!("github-admin-unarchiveTitle", name = name.clone()),
                        msg!("github-admin-unarchiveAction"),
                    )
                } else {
                    (
                        msg!("github-admin-archiveTitle", name = name.clone()),
                        msg!("github-admin-archiveAction"),
                    )
                };
                let mut spec = Confirmation::new(title, action);
                spec.danger = !archived;
                spec.description = Some(if archived {
                    msg!("github-admin-unarchiveHint").into()
                } else {
                    msg!("github-admin-archiveHint").into()
                });
                this.ask(spec, Action::Archive(!archived), window, cx);
            })),
        )
    }

    fn transfer_line(&self, admin: &RepoAdmin, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let locked = !admin.admin || self.busy;
        let to = self.new_owner.read(cx).text(cx).trim().to_string();
        let name = admin.full_name();
        let target = to.clone();
        danger_line(
            &msg!("github-admin-transfer"),
            &msg!("github-admin-transferHint"),
            theme,
            cx,
        )
        .child(div().w(px(170.0)).flex_none().child(self.new_owner.clone()))
        .child(
            Button::new("github-admin-transfer", msg!("github-admin-transferAction"))
                .variant(ButtonVariant::Danger)
                .size(ButtonSize::Sm)
                .disabled(locked || valid_name(&to).is_err() || to.eq_ignore_ascii_case(&admin.owner))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let mut spec = Confirmation::new(
                        msg!(
                            "github-admin-transferTitle",
                            name = name.clone(),
                            owner = target.clone()
                        ),
                        msg!("github-admin-transferAction"),
                    );
                    spec.consequences = vec![
                        msg!("github-admin-transferWhat").into(),
                        msg!("github-admin-transferLinks").into(),
                    ];
                    spec.confirmation_text = Some(name.clone().into());
                    this.ask(spec, Action::Transfer(target.clone()), window, cx);
                })),
        )
    }

    fn delete_line(&self, admin: &RepoAdmin, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let locked = !admin.admin || self.busy;
        let (name, clones) = (admin.full_name(), admin.clones.clone());
        danger_line(
            &msg!("github-admin-delete"),
            &if admin.can_delete {
                msg!("github-admin-deleteHint")
            } else {
                msg!("github-admin-deleteScope")
            },
            theme,
            cx,
        )
        .child(
            Button::new("github-admin-delete", msg!("github-admin-deleteAction"))
                .variant(ButtonVariant::Danger)
                .size(ButtonSize::Sm)
                .disabled(locked || !admin.can_delete)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let mut spec = Confirmation::new(
                        msg!("github-admin-deleteTitle", name = name.clone()),
                        msg!("github-admin-deleteAction"),
                    );
                    spec.consequences = vec![
                        msg!("github-admin-deleteWhat").into(),
                        msg!("github-admin-deleteClones", count = clones.len()).into(),
                    ];
                    spec.consequences.extend(clones.iter().cloned().map(Text::data));
                    spec.confirmation_text = Some(name.clone().into());
                    this.ask(spec, Action::Delete(name.clone()), window, cx);
                })),
        )
    }

    fn danger(&self, admin: &RepoAdmin, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .children((!admin.admin).then(|| notice(&msg!("github-admin-notAdmin"), theme, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.danger)
                    .child(self.archive_line(admin, theme, cx))
                    .child(self.transfer_line(admin, theme, cx))
                    .child(self.delete_line(admin, theme, cx).border_b_0()),
            )
            .into_any_element()
    }

    fn choose(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.part = part;
        self.error = None;
        let (github, project, close) = (self.github.clone(), self.project.clone(), self.close.clone());
        match part {
            Part::People if self.people.is_none() => {
                self.people = Some(cx.new(|cx| People::new(github, project, close, window, cx)));
            }
            Part::Protection if self.protection.is_none() => {
                self.protection = Some(cx.new(|cx| Protection::new(github, project, close, window, cx)));
            }
            Part::Integrations if self.integrations.is_none() => {
                self.integrations = Some(cx.new(|cx| Integrations::new(github, project, close, window, cx)));
            }
            Part::Workflows if self.workflows.is_none() => {
                self.workflows = Some(cx.new(|cx| Workflows::new(github, project, close, window, cx)));
            }
            _ => {}
        }
        cx.notify();
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Tabs {
        let this = cx.entity().downgrade();
        Tabs::new(
            "github-admin-parts",
            msg!("github-admin-parts"),
            Part::ALL.map(|p| TabItem::new(p.key(), p.label())).to_vec(),
            self.part.key(),
        )
        .on_select(move |value, window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(part) = Part::ALL.into_iter().find(|p| p.key() == value.as_ref()) {
                    this.choose(part, window, cx);
                }
            });
        })
    }
}

/// A line of the danger zone: what it does, then its button.
fn danger_line(title: &Msg, hint: &Msg, theme: &Theme, cx: &gpui::App) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .p(px(12.0))
        .border_b_1()
        .border_color(theme.palette.border)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .text_size(text_px(text::SM.size))
                .child(t(title, cx))
                .child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(hint, cx)),
                ),
        )
}

impl Render for AdminDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let own = match (&self.loaded, self.part) {
            (_, Part::People | Part::Protection | Part::Integrations | Part::Workflows) => None,
            (Loading::Idle | Loading::Busy, _) => {
                Some(div().p(px(16.0)).child(Spinner::new()).into_any_element())
            }
            (Loading::Failed(e), _) => Some(
                ErrorState::new("github-admin-error", e)
                    .on_retry(cx.listener(|this, _, window, cx| this.load(window, cx)))
                    .into_any_element(),
            ),
            (Loading::Ready(admin), Part::General) => Some(self.general(admin, &theme, cx)),
            (Loading::Ready(admin), Part::Danger) => Some(self.danger(admin, &theme, cx)),
        };
        let can_save = match &self.loaded {
            Loading::Ready(admin) => {
                let now = self.typed(cx);
                let mut was = admin.settings.clone();
                // The order the options were turned on does not count.
                was.options.sort_by_key(|o| *o as usize);
                let mut same = now.clone();
                same.options.sort_by_key(|o| *o as usize);
                admin.admin && !admin.archived && same != was && Self::refused(&now).is_none()
            }
            _ => false,
        };
        let error = self.error.as_ref().map(|e| error_line(e, &theme, cx));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("github-admin-close", msg!("ui-dialog-close"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.close)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .when(self.part == Part::General, |d| {
                d.child(
                    Button::new("github-admin-save", msg!("github-pulls-editSave"))
                        .variant(ButtonVariant::Primary)
                        .disabled(!can_save || self.busy)
                        .loading(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                )
            });
        let title = match &self.loaded {
            Loading::Ready(admin) => msg!("github-admin-titleOf", name = admin.full_name()),
            _ => msg!("github-admin-title"),
        };
        let this = cx.entity().downgrade();
        let dialog = Dialog::new(title)
            .size(DialogSize::Lg)
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(self.tabs(cx))
                    .children(own.map(|content| {
                        div()
                            .id(("github-admin-part", self.part as usize))
                            .h(px(HEIGHT))
                            .overflow_y_scroll()
                            // Room for the scroll bar.
                            .pr(px(14.0))
                            .child(content)
                            .scrollbar()
                    }))
                    .children(self.people.clone().filter(|_| self.part == Part::People))
                    .children(self.protection.clone().filter(|_| self.part == Part::Protection))
                    .children(
                        self.integrations
                            .clone()
                            .filter(|_| self.part == Part::Integrations),
                    )
                    .children(self.workflows.clone().filter(|_| self.part == Part::Workflows))
                    .children(error),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if !this.busy && this.confirm.is_none() {
                        Self::close(window, cx);
                    }
                });
            });
        div()
            .child(dialog)
            .children(self.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}
