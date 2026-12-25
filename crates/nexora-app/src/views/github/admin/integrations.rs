//! What a repository is connected to: its webhooks, its deploy keys and
//! its site (GitHub Pages).

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{
    DeployKey, EVERY_EVENT, HOOK_EVENTS, Pages, PagesDraft, PagesSource, Webhook, WebhookDraft,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Checkbox, Choice, SegmentedControl, Switch};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::section::{Section, State, group, line, notice};
use crate::github::{GitHubService, IntegrationChange, RepoIntegrations};

/// What is being written.
enum Form {
    /// A webhook, or a new one.
    Hook(Option<i64>, WebhookDraft),
    /// A new key, which can push or not.
    Key { write: bool },
    /// The site.
    Pages(PagesDraft),
}

/// The integrations of a repository.
pub(super) struct Integrations {
    state: State<RepoIntegrations>,
    form: Option<Form>,
    url: Entity<TextField>,
    secret: Entity<TextField>,
    title: Entity<TextField>,
    key: Entity<TextField>,
    domain: Entity<TextField>,
    branch: Entity<Select>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Integrations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Integrations").finish_non_exhaustive()
    }
}

impl Section for Integrations {
    type Data = RepoIntegrations;
    type Change = IntegrationChange;
    type Query = ();

    fn state(&self) -> &State<RepoIntegrations> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoIntegrations> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, (): &()) -> Result<RepoIntegrations, AppError> {
        github.repo_integrations(project)
    }

    fn apply(github: &GitHubService, project: &str, change: IntegrationChange) -> Result<(), AppError> {
        github.change_integrations(project, &change)
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
    }
}

/// An event, in words.
fn event_label(event: &str) -> Text {
    match event {
        EVERY_EVENT => msg!("github-hook-event-all").into(),
        "push" => msg!("github-hook-event-push").into(),
        "pull_request" => msg!("github-hook-event-pullRequest").into(),
        "issues" => msg!("github-hook-event-issues").into(),
        "issue_comment" => msg!("github-hook-event-comments").into(),
        "pull_request_review" => msg!("github-hook-event-reviews").into(),
        "release" => msg!("github-hook-event-releases").into(),
        "create" => msg!("github-hook-event-create").into(),
        "delete" => msg!("github-hook-event-delete").into(),
        "workflow_run" => msg!("github-hook-event-workflows").into(),
        "deployment_status" => msg!("github-hook-event-deployments").into(),
        other => Text::data(other.to_string()),
    }
}

impl Integrations {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |label: Msg, hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, Text::data(hint), window, cx))
        };
        let url = field(msg!("github-hook-url"), "https://", window, cx);
        let title = field(msg!("github-key-title"), "", window, cx);
        let key = field(msg!("github-key-key"), "ssh-ed25519 AAAA…", window, cx);
        let domain = field(msg!("github-pages-domain"), "docs.example.com", window, cx);
        let secret = cx.new(|cx| TextField::masked(msg!("github-hook-secret"), Text::data(""), window, cx));
        let branch = cx.new(|cx| {
            Select::new(
                "github-pages-branch",
                msg!("github-pages-branch"),
                Vec::new(),
                None,
                cx,
            )
            .searchable()
        });
        let mut subscriptions: Vec<Subscription> = [&url, &secret, &title, &key, &domain]
            .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
            .into();
        subscriptions.push(
            cx.subscribe(&branch, |this: &mut Self, _, e: &SelectChanged, cx| {
                if let Some(Form::Pages(draft)) = &mut this.form
                    && let PagesSource::Branch(branch, _) = &mut draft.source
                {
                    *branch = e.0.to_string();
                    cx.notify();
                }
            }),
        );
        let mut this = Self {
            state: State::new(github, project, home),
            form: None,
            url,
            secret,
            title,
            key,
            domain,
            branch,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    /// Closes the form; the secret typed does not stay in it.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.state.error = None;
        for field in [&self.secret, &self.key, &self.title] {
            field.update(cx, |f, cx| f.load_text("", window, cx));
        }
        // The button pressed goes away with the form.
        window.focus(&self.state.home, cx);
        cx.notify();
    }

    fn open_hook(&mut self, hook: Option<&Webhook>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let draft = hook.map_or_else(
            || WebhookDraft {
                active: true,
                events: vec!["push".into()],
                ..WebhookDraft::default()
            },
            |h| WebhookDraft {
                url: h.url.clone(),
                active: h.active,
                events: h.events.clone(),
                secret: String::new(),
            },
        );
        self.url.update(cx, |f, cx| f.load_text(&draft.url, window, cx));
        self.form = Some(Form::Hook(hook.map(|h| h.id), draft));
        window.focus(&self.url.focus_handle(cx), cx);
    }

    fn open_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        self.form = Some(Form::Key { write: false });
        window.focus(&self.title.focus_handle(cx), cx);
    }

    fn open_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let Some(data) = self.state.ready() else {
            return;
        };
        let draft = data.pages.as_ref().map_or_else(
            || PagesDraft {
                source: PagesSource::Branch(data.default_branch.clone(), "/".into()),
                https: true,
                ..PagesDraft::default()
            },
            |p| PagesDraft {
                source: p.source.clone(),
                domain: p.domain.clone(),
                https: p.https,
            },
        );
        let chosen = match &draft.source {
            PagesSource::Branch(branch, _) => branch.clone(),
            PagesSource::Workflow => data.default_branch.clone(),
        };
        let options = data.branches.iter();
        let options = options
            .map(|b| SelectOption::new(b.clone(), Text::data(b.clone())))
            .collect();
        self.branch.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value((!chosen.is_empty()).then(|| SharedString::from(chosen)), cx);
        });
        self.domain
            .update(cx, |f, cx| f.load_text(&draft.domain, window, cx));
        window.focus(&self.domain.focus_handle(cx), cx);
        self.form = Some(Form::Pages(draft));
    }

    /// The buttons of a form; `change` is what is sent.
    fn buttons(
        &self,
        label: Msg,
        ready: bool,
        change: impl Fn() -> (IntegrationChange, Msg) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .child(
                Button::new("github-integration-back", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
            )
            .child(
                Button::new("github-integration-save", label)
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .loading(self.state.busy)
                    .disabled(self.state.busy || !ready)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let (change, done) = change();
                        this.send(change, done, window, cx);
                    })),
            )
    }

    /// Changes the form open, then draws it again.
    fn edit(this: &gpui::WeakEntity<Self>, change: impl FnOnce(&mut Form), cx: &mut gpui::App) {
        let _ = this.update(cx, |this, cx| {
            if let Some(form) = &mut this.form {
                change(form);
                cx.notify();
            }
        });
    }

    /// The events a webhook can send, those chosen checked.
    fn events(draft: &WebhookDraft, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // Those NEXORA does not offer stay, as they are.
        let mut offered: Vec<String> = std::iter::once(EVERY_EVENT)
            .chain(HOOK_EVENTS)
            .map(String::from)
            .collect();
        offered.extend(
            draft
                .events
                .iter()
                .filter(|e| !offered.contains(e))
                .cloned()
                .collect::<Vec<_>>(),
        );
        let every = draft.events.iter().any(|e| e == EVERY_EVENT);
        offered
            .into_iter()
            .enumerate()
            .map(|(i, event)| {
                let this = cx.entity().downgrade();
                let on = draft.events.contains(&event);
                let all = event == EVERY_EVENT;
                div()
                    .w(px(300.0))
                    .child(
                        Checkbox::new(("github-hook-event", i), event_label(&event), on || every)
                            .disabled(every && !all)
                            .on_change(move |on, _, cx| {
                                Self::edit(
                                    &this,
                                    |form| {
                                        if let Form::Hook(_, draft) = form {
                                            draft.events.retain(|e| *e != event && *e != EVERY_EVENT);
                                            if all {
                                                draft.events.clear();
                                            }
                                            if on {
                                                draft.events.push(event.clone());
                                            }
                                        }
                                    },
                                    cx,
                                );
                            }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn hook_form(
        &self,
        id: Option<i64>,
        draft: &WebhookDraft,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut typed = draft.clone();
        typed.url = self.url.read(cx).text(cx).trim().to_string();
        typed.secret = self.secret.read(cx).text(cx).to_string();
        let refused = typed
            .validate()
            .err()
            .and_then(|e| e.params().get("field").cloned());
        let wrong =
            |field: &str, m: Msg| -> Option<Text> { (refused.as_deref() == Some(field)).then(|| m.into()) };
        let this = cx.entity().downgrade();
        let active = Switch::new("github-hook-active", msg!("github-hook-active"), draft.active).on_change(
            move |on, _, cx| {
                Self::edit(
                    &this,
                    |form| {
                        if let Form::Hook(_, draft) = form {
                            draft.active = on;
                        }
                    },
                    cx,
                );
            },
        );
        let label = if id.is_some() {
            msg!("github-pulls-editSave")
        } else {
            msg!("github-hook-add")
        };
        let ready = refused.is_none();
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                Field::new(msg!("github-hook-url"), self.url.clone())
                    .error(wrong("url", msg!("github-hook-badUrl")).filter(|_| !typed.url.is_empty())),
            )
            .child(
                Field::new(msg!("github-hook-secret"), self.secret.clone())
                    .description(if id.is_some() {
                        msg!("github-hook-secretKept")
                    } else {
                        msg!("github-hook-secretHint")
                    })
                    .error(wrong("secret", msg!("github-hook-badSecret"))),
            )
            .child(active)
            .child(Field::new(
                msg!("github-hook-events"),
                div()
                    .flex()
                    .flex_wrap()
                    .gap_y(px(8.0))
                    .children(Self::events(draft, cx)),
            ))
            .when(refused.as_deref() == Some("events"), |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.danger)
                        .child(t(&msg!("github-hook-badEvents"), cx)),
                )
            })
            .child(self.buttons(
                label,
                ready,
                move || {
                    (
                        IntegrationChange::SaveHook(id, typed.clone()),
                        msg!("github-hook-saved"),
                    )
                },
                cx,
            ))
            .into_any_element()
    }

    fn key_form(&self, write: bool, cx: &mut Context<Self>) -> AnyElement {
        let title = self.title.read(cx).text(cx).trim().to_string();
        let key = self.key.read(cx).text(cx).trim().to_string();
        let good = nexora_github::valid_public_key(&key);
        let this = cx.entity().downgrade();
        let ready = good && !title.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(Field::new(msg!("github-key-title"), self.title.clone()))
            .child(
                Field::new(msg!("github-key-key"), self.key.clone())
                    .description(msg!("github-key-hint"))
                    .error((!key.is_empty() && !good).then(|| msg!("github-key-bad").into())),
            )
            .child(
                Switch::new("github-key-write", msg!("github-key-write"), write)
                    .description(msg!("github-key-writeHint"))
                    .on_change(move |on, _, cx| {
                        Self::edit(
                            &this,
                            |form| {
                                if let Form::Key { write } = form {
                                    *write = on;
                                }
                            },
                            cx,
                        );
                    }),
            )
            .child(self.buttons(
                msg!("github-key-add"),
                ready,
                move || {
                    (
                        IntegrationChange::AddKey {
                            title: title.clone(),
                            key: key.clone(),
                            read_only: !write,
                        },
                        msg!("github-key-added", name = title.clone()),
                    )
                },
                cx,
            ))
            .into_any_element()
    }

    /// What the site is built from, and the folder of the branch.
    fn source(&self, draft: &PagesDraft, cx: &mut Context<Self>) -> (SegmentedControl, SegmentedControl) {
        let from_branch = matches!(draft.source, PagesSource::Branch(..));
        let folder = match &draft.source {
            PagesSource::Branch(_, folder) => folder.clone(),
            PagesSource::Workflow => "/".into(),
        };
        let (this, chosen) = (cx.entity().downgrade(), self.branch.clone());
        let source = SegmentedControl::new(
            "github-pages-source",
            msg!("github-pages-source"),
            vec![
                Choice::new("branch", msg!("github-pages-fromBranch")),
                Choice::new("workflow", msg!("github-pages-fromWorkflow")),
            ],
            if from_branch { "branch" } else { "workflow" },
        )
        .on_change(move |value, _, cx| {
            let branch = chosen.read(cx).value().map_or_default(ToString::to_string);
            Self::edit(
                &this,
                |form| {
                    if let Form::Pages(draft) = form {
                        draft.source = if value.as_ref() == "workflow" {
                            PagesSource::Workflow
                        } else {
                            PagesSource::Branch(branch, "/".into())
                        };
                    }
                },
                cx,
            );
        });
        let this = cx.entity().downgrade();
        let folder = SegmentedControl::new(
            "github-pages-folder",
            msg!("github-pages-folder"),
            vec![
                Choice::new("/", msg!("github-pages-root")),
                Choice::new("/docs", Text::data("/docs")),
            ],
            folder,
        )
        .on_change(move |value, _, cx| {
            Self::edit(
                &this,
                |form| {
                    if let Form::Pages(PagesDraft {
                        source: PagesSource::Branch(_, folder),
                        ..
                    }) = form
                    {
                        *folder = value.to_string();
                    }
                },
                cx,
            );
        });
        (source, folder)
    }

    fn pages_form(
        &self,
        draft: &PagesDraft,
        exists: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut typed = draft.clone();
        typed.domain = self.domain.read(cx).text(cx).trim().to_lowercase();
        let refused = typed
            .validate()
            .err()
            .and_then(|e| e.params().get("field").cloned());
        let from_branch = matches!(draft.source, PagesSource::Branch(..));
        let (source, folder) = self.source(draft, cx);
        let this = cx.entity().downgrade();
        let https = Switch::new("github-pages-https", msg!("github-pages-https"), draft.https).on_change(
            move |on, _, cx| {
                Self::edit(
                    &this,
                    |form| {
                        if let Form::Pages(draft) = form {
                            draft.https = on;
                        }
                    },
                    cx,
                );
            },
        );
        let bad_domain = refused.as_deref() == Some("domain");
        let ready = refused.is_none();
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .when(!exists, |d| {
                d.child(notice(&msg!("github-pages-publicHint"), theme, cx))
            })
            .child(Field::new(msg!("github-pages-source"), source))
            .when(from_branch, |d| {
                d.child(Field::new(msg!("github-pages-branch"), self.branch.clone()))
                    .child(Field::new(msg!("github-pages-folder"), folder))
            })
            .child(
                Field::new(msg!("github-pages-domain"), self.domain.clone())
                    .description(msg!("github-pages-domainHint"))
                    .error(bad_domain.then(|| msg!("github-pages-badDomain").into())),
            )
            .when(exists, |d| d.child(https))
            .child(self.buttons(
                if exists {
                    msg!("github-pulls-editSave")
                } else {
                    msg!("github-pages-publish")
                },
                ready,
                move || {
                    (
                        IntegrationChange::SavePages(typed.clone()),
                        msg!("github-pages-saved"),
                    )
                },
                cx,
            ))
            .into_any_element()
    }

    fn small(id: (&'static str, usize), icon: IconName, label: Msg, busy: bool) -> IconButton {
        IconButton::new(id, icon, label)
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .disabled(busy)
    }

    fn hook(&self, i: usize, h: &Webhook, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let events: Vec<String> = h
            .events
            .iter()
            .map(|e| nexora_widgets::style::tr(&event_label(e), cx).to_string())
            .collect();
        let state = if h.active {
            match h.last {
                Some(200..=299) => Badge::new(msg!("github-hook-works")).tone(Tone::Success),
                Some(code) if code > 0 => {
                    Badge::new(msg!("github-hook-failed", code = i64::from(code))).tone(Tone::Danger)
                }
                _ => Badge::new(msg!("github-hook-waiting")),
            }
        } else {
            Badge::new(msg!("github-hook-paused"))
        };
        let (id, url, edited, busy) = (h.id, h.url.clone(), h.clone(), self.state.busy);
        line(
            h.url.clone(),
            Some(div().truncate().child(events.join(" · ")).into_any_element()),
            theme,
        )
        .child(state)
        .child(
            Self::small(
                ("github-hook-ping", i),
                IconName::Play,
                msg!("github-hook-ping"),
                busy,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.send(
                    IntegrationChange::PingHook(id),
                    msg!("github-hook-pinged"),
                    window,
                    cx,
                );
            })),
        )
        .child(
            Self::small(
                ("github-hook-edit", i),
                IconName::Pencil,
                msg!("github-hook-edit"),
                busy,
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open_hook(Some(&edited), window, cx))),
        )
        .child(
            Self::small(
                ("github-hook-delete", i),
                IconName::Trash2,
                msg!("github-hook-delete"),
                busy,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                let mut spec = Confirmation::new(
                    msg!("github-hook-deleteTitle"),
                    msg!("github-integration-deleteAction"),
                );
                spec.description = Some(Text::data(url.clone()));
                spec.consequences = vec![msg!("github-hook-deleteWhat").into()];
                this.ask(
                    spec,
                    IntegrationChange::DeleteHook(id),
                    msg!("github-hook-deleted"),
                    window,
                    cx,
                );
            })),
        )
        .into_any_element()
    }

    fn key(&self, i: usize, k: &DeployKey, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (id, name) = (k.id, k.title.clone());
        let at = RelativeTime::new(("github-key-at", i), k.at);
        line(k.title.clone(), Some(at.into_any_element()), theme)
            .child(if k.read_only {
                Badge::new(msg!("github-key-readOnly"))
            } else {
                Badge::new(msg!("github-key-canPush")).tone(Tone::Warning)
            })
            .child(
                Self::small(
                    ("github-key-delete", i),
                    IconName::Trash2,
                    msg!("github-key-delete", name = name.clone()),
                    self.state.busy,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    let mut spec = Confirmation::new(
                        msg!("github-key-deleteTitle", name = name.clone()),
                        msg!("github-integration-deleteAction"),
                    );
                    spec.consequences = vec![msg!("github-key-deleteWhat").into()];
                    let done = msg!("github-key-deleted", name = name.clone());
                    this.ask(spec, IntegrationChange::DeleteKey(id), done, window, cx);
                })),
            )
            .into_any_element()
    }

    fn site(&self, p: &Pages, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let from = match &p.source {
            PagesSource::Workflow => t(&msg!("github-pages-fromWorkflow"), cx).to_string(),
            PagesSource::Branch(branch, folder) => format!("{branch} · {folder}"),
        };
        let about = if p.error.is_empty() {
            from
        } else {
            format!("{from} · {}", p.error)
        };
        let state = match p.status.as_str() {
            "built" => Some(Badge::new(msg!("github-pages-built")).tone(Tone::Success)),
            "errored" => Some(Badge::new(msg!("github-pages-errored")).tone(Tone::Danger)),
            "building" | "queued" => Some(Badge::new(msg!("github-pages-building"))),
            _ => None,
        };
        let busy = self.state.busy;
        line(
            p.url.clone(),
            Some(div().truncate().child(about).into_any_element()),
            theme,
        )
        .children(state)
        .child(
            Self::small(
                ("github-pages-edit", 0),
                IconName::Pencil,
                msg!("github-pages-edit"),
                busy,
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_pages(window, cx))),
        )
        .child(
            Self::small(
                ("github-pages-delete", 0),
                IconName::Trash2,
                msg!("github-pages-delete"),
                busy,
            )
            .on_click(cx.listener(|this, _, window, cx| {
                let mut spec = Confirmation::new(
                    msg!("github-pages-deleteTitle"),
                    msg!("github-pages-deleteAction"),
                );
                spec.consequences = vec![msg!("github-pages-deleteWhat").into()];
                this.ask(
                    spec,
                    IntegrationChange::DeletePages,
                    msg!("github-pages-deleted"),
                    window,
                    cx,
                );
            })),
        )
        .into_any_element()
    }

    fn list(&self, data: &RepoIntegrations, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !data.admin {
            return notice(&msg!("github-integration-admin"), theme, cx).into_any_element();
        }
        let hooks = data.hooks.iter().enumerate();
        let hooks: Vec<AnyElement> = hooks.map(|(i, h)| self.hook(i, h, theme, cx)).collect();
        let keys = data.keys.iter().enumerate();
        let keys: Vec<AnyElement> = keys.map(|(i, k)| self.key(i, k, theme, cx)).collect();
        let site: Vec<AnyElement> = data.pages.iter().map(|p| self.site(p, theme, cx)).collect();
        let add = |id: &'static str, label: Msg| {
            Button::new(id, label)
                .icon(IconName::Plus)
                .size(ButtonSize::Sm)
                .disabled(self.state.busy)
        };
        let part = |content: gpui::Div, button: Option<Button>| {
            content.when_some(button, |d, b| d.child(div().flex().child(b)))
        };
        let publish = data.pages.is_none().then(|| {
            add("github-pages-new", msg!("github-pages-publish"))
                .on_click(cx.listener(|this, _, window, cx| this.open_pages(window, cx)))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(part(
                group(
                    &msg!("github-hook-title"),
                    &msg!("github-hook-none"),
                    hooks,
                    theme,
                    cx,
                ),
                Some(
                    add("github-hook-new", msg!("github-hook-add"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_hook(None, window, cx))),
                ),
            ))
            .child(part(
                group(
                    &msg!("github-key-keys"),
                    &msg!("github-key-none"),
                    keys,
                    theme,
                    cx,
                ),
                Some(
                    add("github-key-new", msg!("github-key-add"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_key(window, cx))),
                ),
            ))
            .child(part(
                group(
                    &msg!("github-pages-title"),
                    &msg!("github-pages-none"),
                    site,
                    theme,
                    cx,
                ),
                publish,
            ))
            .into_any_element()
    }
}

impl Render for Integrations {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let exists = self.state.ready().is_some_and(|d| d.pages.is_some());
        let content = match (&self.form, self.state.ready()) {
            (Some(Form::Hook(id, draft)), _) => Some(self.hook_form(*id, draft, &theme, cx)),
            (Some(Form::Key { write }), _) => Some(self.key_form(*write, cx)),
            (Some(Form::Pages(draft)), _) => Some(self.pages_form(draft, exists, &theme, cx)),
            (None, Some(data)) => Some(self.list(data, &theme, cx)),
            _ => None,
        };
        self.frame("github-admin-integrations", content, cx)
    }
}
