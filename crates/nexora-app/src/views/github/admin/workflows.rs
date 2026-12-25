//! What the workflows of a repository are given: secrets, variables and
//! environments, and the caches they leave.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    PathPromptOptions, Render, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{
    Cache, DeployFrom, Environment, MAX_WAIT, Place, Variable, valid_name, valid_setting_name,
};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_secrets::Secret;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::conversation::Loading;
use super::super::section::{Section, State, group, line, notice};
use crate::github::{ActionsChange, GitHubService, RepoActions, read_secret_file};

/// The value of the places that are not an environment.
const REPOSITORY: &str = "repository";
const ORGANIZATION: &str = "organization";
const ENVIRONMENT: &str = "environment/";

/// What is being written.
enum Form {
    /// A secret, replaced when it has a name.
    Secret {
        was: Option<String>,
        /// Read from a file rather than typed.
        file: Option<Secret>,
    },
    /// A variable, changed when it has a name.
    Variable(Option<String>),
    /// An environment, and whether it exists.
    Environment(Environment, bool),
}

/// The settings of the workflows.
pub(super) struct Workflows {
    state: State<RepoActions, Place>,
    form: Option<Form>,
    place: Entity<Select>,
    name: Entity<TextField>,
    secret: Entity<TextField>,
    value: Entity<TextField>,
    approvers: Entity<TextField>,
    wait: Entity<NumberInput>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Workflows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workflows").finish_non_exhaustive()
    }
}

impl Section for Workflows {
    type Data = RepoActions;
    type Change = ActionsChange;
    type Query = Place;

    fn state(&self) -> &State<RepoActions, Place> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoActions, Place> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, place: &Place) -> Result<RepoActions, AppError> {
        github.repo_actions(project, place)
    }

    fn apply(github: &GitHubService, project: &str, change: ActionsChange) -> Result<(), AppError> {
        github.change_actions(project, &change)
    }

    fn arrived(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.state.ready() else {
            return;
        };
        let mut options = vec![SelectOption::new(REPOSITORY, msg!("github-workflows-repository"))];
        options.extend(data.environments.iter().map(|e| {
            SelectOption::new(
                format!("{ENVIRONMENT}{}", e.name),
                msg!("github-workflows-inEnvironment", name = e.name.clone()),
            )
        }));
        if data.organization {
            options.push(SelectOption::new(
                ORGANIZATION,
                msg!("github-workflows-organization"),
            ));
        }
        let now = place_value(&self.state.query);
        self.place.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value(Some(now.into()), cx);
        });
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
    }
}

fn place_value(place: &Place) -> String {
    match place {
        Place::Repository => REPOSITORY.into(),
        Place::Organization => ORGANIZATION.into(),
        Place::Environment(name) => format!("{ENVIRONMENT}{name}"),
    }
}

fn place_of(value: &str) -> Place {
    match value.strip_prefix(ENVIRONMENT) {
        Some(name) => Place::Environment(name.into()),
        None if value == ORGANIZATION => Place::Organization,
        None => Place::Repository,
    }
}

/// The accounts written, separated by commas or spaces.
fn logins(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for login in text.split([',', ' ']).map(|l| l.trim().trim_start_matches('@')) {
        if !login.is_empty() && !out.iter().any(|o| o == login) {
            out.push(login.into());
        }
    }
    out
}

impl Workflows {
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
        let name = field(msg!("github-workflows-name"), "", window, cx);
        let value = field(msg!("github-workflows-value"), "", window, cx);
        let approvers = field(msg!("github-workflows-approvers"), "ada, bob", window, cx);
        let secret =
            cx.new(|cx| TextField::masked(msg!("github-workflows-value"), Text::data(""), window, cx));
        let wait = cx.new(|cx| {
            NumberInput::new(msg!("github-workflows-wait"), Some(0.0), window, cx)
                .range(0.0, f64::from(MAX_WAIT))
        });
        let place = cx.new(|cx| {
            Select::new(
                "github-workflows-place",
                msg!("github-workflows-place"),
                Vec::new(),
                None,
                cx,
            )
        });
        let mut subscriptions: Vec<Subscription> = [&name, &value, &approvers, &secret]
            .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
            .into();
        subscriptions.push(cx.subscribe(&wait, |_: &mut Self, _, _: &NumberChanged, cx| cx.notify()));
        subscriptions.push(cx.subscribe_in(
            &place,
            window,
            |this: &mut Self, _, e: &SelectChanged, window, cx| {
                this.state.query = place_of(&e.0);
                this.state.data = Loading::Idle;
                this.load(window, cx);
            },
        ));
        let mut this = Self {
            state: State::new(github, project, home),
            form: None,
            place,
            name,
            secret,
            value,
            approvers,
            wait,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    /// Closes the form; what was typed does not stay in it.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.state.error = None;
        for field in [&self.name, &self.secret, &self.value, &self.approvers] {
            field.update(cx, |f, cx| f.load_text("", window, cx));
        }
        // The button pressed goes away with the form.
        window.focus(&self.state.home, cx);
        cx.notify();
    }

    fn open_secret(&mut self, was: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let first = if let Some(name) = &was {
            self.name.update(cx, |f, cx| f.load_text(name, window, cx));
            &self.secret
        } else {
            &self.name
        };
        window.focus(&first.focus_handle(cx), cx);
        self.form = Some(Form::Secret { was, file: None });
    }

    fn open_variable(&mut self, was: Option<Variable>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        if let Some(v) = &was {
            self.name.update(cx, |f, cx| f.load_text(&v.name, window, cx));
            self.value.update(cx, |f, cx| f.load_text(&v.value, window, cx));
        }
        window.focus(&self.name.focus_handle(cx), cx);
        self.form = Some(Form::Variable(was.map(|v| v.name)));
    }

    fn open_environment(&mut self, was: Option<Environment>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let exists = was.is_some();
        let env = was.unwrap_or_default();
        let people: Vec<&str> = env
            .approvers
            .iter()
            .filter(|a| !a.team)
            .map(|a| a.name.as_str())
            .collect();
        let people = people.join(", ");
        self.approvers
            .update(cx, |f, cx| f.load_text(&people, window, cx));
        self.wait
            .update(cx, |n, cx| n.set_value(Some(f64::from(env.wait)), window, cx));
        let first = if exists { &self.approvers } else { &self.name };
        window.focus(&first.focus_handle(cx), cx);
        self.form = Some(Form::Environment(env, exists));
    }

    /// Reads the value of a secret in a file: a key has several lines.
    fn pick_file(window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let read = cx.background_spawn(async move { read_secret_file(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                match read {
                    Ok(value) => {
                        this.state.error = None;
                        if let Some(Form::Secret { file, .. }) = &mut this.form {
                            *file = Some(value);
                        }
                    }
                    Err(e) => this.state.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The buttons of a form; `change` is what is sent.
    fn buttons(
        &self,
        ready: bool,
        change: impl Fn() -> (ActionsChange, Msg) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .child(
                Button::new("github-workflows-back", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
            )
            .child(
                Button::new("github-workflows-save", msg!("github-pulls-editSave"))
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

    fn name_field(&self, name: &str) -> Field {
        let wrong = !name.is_empty() && !valid_setting_name(name);
        Field::new(msg!("github-workflows-name"), self.name.clone())
            .description(msg!("github-workflows-nameHint"))
            .error(wrong.then(|| msg!("github-workflows-badName").into()))
    }

    fn secret_form(
        &self,
        was: Option<&String>,
        file: Option<&Secret>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self.name.read(cx).text(cx).trim().to_string();
        let name = was.cloned().unwrap_or(name);
        let value = file
            .cloned()
            .unwrap_or_else(|| Secret::new(self.secret.read(cx).text(cx)));
        let ready = valid_setting_name(&name) && !value.is_empty();
        let place = self.state.query.clone();
        let from_file = file.is_some();
        let value_field = if from_file {
            div().child(notice(&msg!("github-workflows-fromFile"), theme, cx))
        } else {
            div().child(self.secret.clone())
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(match was {
                Some(name) => notice(&msg!("github-workflows-replace", name = name.clone()), theme, cx)
                    .into_any_element(),
                None => self.name_field(&name).into_any_element(),
            })
            .child(
                Field::new(msg!("github-workflows-value"), value_field)
                    .description(msg!("github-workflows-secretHint")),
            )
            .child(
                div().flex().child(
                    Button::new("github-workflows-file", msg!("github-workflows-file"))
                        .icon(IconName::FileKey)
                        .size(ButtonSize::Sm)
                        .disabled(self.state.busy)
                        .on_click(cx.listener(|_, _, window, cx| Self::pick_file(window, cx))),
                ),
            )
            .child(self.buttons(
                ready,
                move || {
                    (
                        ActionsChange::Secret(place.clone(), name.clone(), value.clone()),
                        msg!("github-workflows-secretSaved", name = name.clone()),
                    )
                },
                cx,
            ))
            .into_any_element()
    }

    fn variable_form(&self, was: Option<&String>, cx: &mut Context<Self>) -> AnyElement {
        let variable = Variable {
            name: self.name.read(cx).text(cx).trim().to_string(),
            value: self.value.read(cx).text(cx).to_string(),
        };
        let ready = valid_setting_name(&variable.name) && !variable.value.is_empty();
        let (place, was) = (self.state.query.clone(), was.cloned());
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.name_field(&variable.name))
            .child(
                Field::new(msg!("github-workflows-value"), self.value.clone())
                    .description(msg!("github-workflows-variableHint")),
            )
            .child(self.buttons(
                ready,
                move || {
                    (
                        ActionsChange::Variable(place.clone(), was.clone(), variable.clone()),
                        msg!("github-workflows-variableSaved", name = variable.name.clone()),
                    )
                },
                cx,
            ))
            .into_any_element()
    }

    /// Changes the environment written, then draws it again.
    fn edit(this: &gpui::WeakEntity<Self>, change: impl FnOnce(&mut Environment), cx: &mut gpui::App) {
        let _ = this.update(cx, |this, cx| {
            if let Some(Form::Environment(env, _)) = &mut this.form {
                change(env);
                cx.notify();
            }
        });
    }

    fn environment_form(
        &self,
        env: &Environment,
        exists: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut typed = env.clone();
        if !exists {
            typed.name = self.name.read(cx).text(cx).trim().to_string();
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "kept between 0 and 43 200"
        )]
        if let Some(n) = self.wait.read(cx).value() {
            typed.wait = n.clamp(0.0, f64::from(MAX_WAIT)) as u32;
        }
        let people = logins(self.approvers.read(cx).text(cx));
        let good = people.iter().all(|l| valid_name(l).is_ok());
        let ready = good && !typed.name.is_empty();
        let teams: Vec<&str> = env
            .approvers
            .iter()
            .filter(|a| a.team)
            .map(|a| a.name.as_str())
            .collect();
        let teams = (!teams.is_empty()).then(|| msg!("github-workflows-teams", names = teams.join(", ")));
        let mut from = vec![
            Choice::new("any", msg!("github-workflows-anyBranch")),
            Choice::new("protected", msg!("github-workflows-protectedBranch")),
        ];
        if env.from == DeployFrom::Chosen {
            from.push(Choice::new("chosen", msg!("github-workflows-chosenBranch")));
        }
        let now = match env.from {
            DeployFrom::Any => "any",
            DeployFrom::Protected => "protected",
            DeployFrom::Chosen => "chosen",
        };
        let this = cx.entity().downgrade();
        let from = SegmentedControl::new("github-workflows-from", msg!("github-workflows-from"), from, now)
            .on_change(move |value, _, cx| {
                let from = match value.as_ref() {
                    "protected" => DeployFrom::Protected,
                    "chosen" => DeployFrom::Chosen,
                    _ => DeployFrom::Any,
                };
                Self::edit(&this, |env| env.from = from, cx);
            });
        let this = cx.entity().downgrade();
        let review = Switch::new(
            "github-workflows-selfReview",
            msg!("github-workflows-selfReview"),
            env.no_self_review,
        )
        .on_change(move |on, _, cx| Self::edit(&this, |env| env.no_self_review = on, cx));
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(if exists {
                notice(
                    &msg!("github-workflows-inEnvironment", name = env.name.clone()),
                    theme,
                    cx,
                )
                .into_any_element()
            } else {
                Field::new(msg!("github-workflows-name"), self.name.clone()).into_any_element()
            })
            .child(
                Field::new(msg!("github-workflows-approvers"), self.approvers.clone())
                    .description(teams.unwrap_or_else(|| msg!("github-workflows-approversHint")))
                    .error((!good).then(|| msg!("github-workflows-badApprovers").into())),
            )
            .child(review)
            .child(Field::new(
                msg!("github-workflows-wait"),
                div().w(px(140.0)).child(self.wait.clone()),
            ))
            .child(Field::new(msg!("github-workflows-from"), from))
            .when(!exists, |d| {
                d.child(notice(&msg!("github-workflows-environmentHint"), theme, cx))
            })
            .child(self.buttons(
                ready,
                move || {
                    (
                        ActionsChange::Environment(typed.clone(), people.clone()),
                        msg!("github-workflows-environmentSaved", name = typed.name.clone()),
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

    /// The button that deletes `name`, after a confirmation.
    fn delete(
        &self,
        id: (&'static str, usize),
        name: &str,
        what: Msg,
        change: ActionsChange,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let name = name.to_string();
        let label = msg!("github-workflows-delete", name = name.clone());
        Self::small(id, IconName::Trash2, label, self.state.busy).on_click(cx.listener(
            move |this, _, window, cx| {
                let mut spec = Confirmation::new(
                    msg!("github-workflows-deleteTitle", name = name.clone()),
                    msg!("github-integration-deleteAction"),
                );
                spec.consequences = vec![what.clone().into()];
                let done = msg!("github-workflows-deleted", name = name.clone());
                this.ask(spec, change.clone(), done, window, cx);
            },
        ))
    }

    fn secrets(&self, data: &RepoActions, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let place = &self.state.query;
        data.secrets
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let name = s.name.clone();
                let at = RelativeTime::new(("github-secret-at", i), s.at).into_any_element();
                line(s.name.clone(), Some(at), theme)
                    .when(data.can_write, |d| {
                        d.child(
                            Self::small(
                                ("github-secret-edit", i),
                                IconName::Pencil,
                                msg!("github-workflows-replaceAction", name = s.name.clone()),
                                self.state.busy,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_secret(Some(name.clone()), window, cx);
                            })),
                        )
                        .child(self.delete(
                            ("github-secret-delete", i),
                            &s.name,
                            msg!("github-workflows-deleteSetting"),
                            ActionsChange::DeleteSetting(place.clone(), s.name.clone(), true),
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn variables(&self, data: &RepoActions, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let place = &self.state.query;
        data.variables
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let opened = v.clone();
                let value = div().truncate().child(v.value.replace(['\n', '\r'], " "));
                line(v.name.clone(), Some(value.into_any_element()), theme)
                    .when(data.can_write, |d| {
                        d.child(
                            Self::small(
                                ("github-variable-edit", i),
                                IconName::Pencil,
                                msg!("github-workflows-edit", name = v.name.clone()),
                                self.state.busy,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_variable(Some(opened.clone()), window, cx);
                            })),
                        )
                        .child(self.delete(
                            ("github-variable-delete", i),
                            &v.name,
                            msg!("github-workflows-deleteSetting"),
                            ActionsChange::DeleteSetting(place.clone(), v.name.clone(), false),
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn environments(&self, data: &RepoActions, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        data.environments
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let opened = e.clone();
                let about = protection(e, cx);
                line(e.name.clone(), Some(about.into_any_element()), theme)
                    .when(data.admin, |d| {
                        d.child(
                            Self::small(
                                ("github-environment-edit", i),
                                IconName::Pencil,
                                msg!("github-workflows-edit", name = e.name.clone()),
                                self.state.busy,
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_environment(Some(opened.clone()), window, cx);
                            })),
                        )
                        .child(self.delete(
                            ("github-environment-delete", i),
                            &e.name,
                            msg!("github-workflows-deleteEnvironment"),
                            ActionsChange::DeleteEnvironment(e.name.clone()),
                            cx,
                        ))
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn cache(
        &self,
        i: usize,
        c: &Cache,
        can_write: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let size = format::bytes(c.size, language(cx));
        let about = div()
            .flex()
            .gap(px(6.0))
            .child(format!("{} · {size} ·", c.branch()))
            .child(RelativeTime::new(("github-cache-at", i), c.used_millis()));
        line(c.key.clone(), Some(about.into_any_element()), theme)
            .when(can_write, |d| {
                d.child(self.delete(
                    ("github-cache-delete", i),
                    &c.key,
                    msg!("github-workflows-deleteCache"),
                    ActionsChange::DeleteCache(c.id),
                    cx,
                ))
            })
            .into_any_element()
    }

    fn list(&self, data: &RepoActions, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !data.can_write {
            return notice(&msg!("github-workflows-noAccess"), theme, cx).into_any_element();
        }
        let here = self.state.query == Place::Repository;
        let secrets = self.secrets(data, theme, cx);
        let variables = self.variables(data, theme, cx);
        let environments = self.environments(data, theme, cx);
        let caches: Vec<AnyElement> = data
            .caches
            .iter()
            .enumerate()
            .map(|(i, c)| self.cache(i, c, data.can_write, theme, cx))
            .collect();
        let button = |id: &'static str, label: Msg| {
            Button::new(id, label)
                .icon(IconName::Plus)
                .size(ButtonSize::Sm)
                .disabled(self.state.busy)
        };
        let none = msg!("github-workflows-none");
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(Field::new(msg!("github-workflows-place"), self.place.clone()))
            .child(
                group(&msg!("github-workflows-secrets"), &none, secrets, theme, cx).child(
                    div().flex().child(
                        button("github-secret-new", msg!("github-workflows-addSecret"))
                            .on_click(cx.listener(|this, _, window, cx| this.open_secret(None, window, cx))),
                    ),
                ),
            )
            .child(
                group(&msg!("github-workflows-variables"), &none, variables, theme, cx).child(
                    div().flex().child(
                        button("github-variable-new", msg!("github-workflows-addVariable")).on_click(
                            cx.listener(|this, _, window, cx| this.open_variable(None, window, cx)),
                        ),
                    ),
                ),
            )
            .when(here, |d| {
                let list = group(
                    &msg!("github-workflows-environments"),
                    &none,
                    environments,
                    theme,
                    cx,
                );
                d.child(list.when(data.admin, |d| {
                    d.child(div().flex().child(
                        button("github-environment-new", msg!("github-workflows-addEnvironment")).on_click(
                            cx.listener(|this, _, window, cx| this.open_environment(None, window, cx)),
                        ),
                    ))
                }))
                .child(group(&msg!("github-workflows-caches"), &none, caches, theme, cx))
            })
            .into_any_element()
    }
}

/// What protects an environment, in a few words.
fn protection(e: &Environment, cx: &gpui::App) -> String {
    let mut out: Vec<String> = Vec::new();
    if !e.approvers.is_empty() {
        let names: Vec<&str> = e.approvers.iter().map(|a| a.name.as_str()).collect();
        out.push(t(&msg!("github-workflows-approvedBy", names = names.join(", ")), cx).to_string());
    }
    if e.wait > 0 {
        out.push(t(&msg!("github-workflows-waits", count = e.wait), cx).to_string());
    }
    match e.from {
        DeployFrom::Any => {}
        DeployFrom::Protected => out.push(t(&msg!("github-workflows-protectedBranch"), cx).to_string()),
        DeployFrom::Chosen => out.push(t(&msg!("github-workflows-chosenBranch"), cx).to_string()),
    }
    if out.is_empty() {
        out.push(t(&msg!("github-workflows-unprotected"), cx).to_string());
    }
    out.join(" · ")
}

impl Render for Workflows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = match (&self.form, self.state.ready()) {
            (Some(Form::Secret { was, file }), _) => {
                Some(self.secret_form(was.as_ref(), file.as_ref(), &theme, cx))
            }
            (Some(Form::Variable(was)), _) => Some(self.variable_form(was.as_ref(), cx)),
            (Some(Form::Environment(env, exists)), _) => {
                Some(self.environment_form(env, *exists, &theme, cx))
            }
            (None, Some(data)) => Some(self.list(data, &theme, cx)),
            _ => None,
        };
        // Each starts at its top.
        let id = if self.form.is_some() {
            "github-admin-workflow"
        } else {
            "github-admin-workflows"
        };
        self.frame(id, content, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_survives_the_list() {
        for place in [
            Place::Repository,
            Place::Organization,
            Place::Environment("organization".into()),
        ] {
            assert_eq!(place_of(&place_value(&place)), place);
        }
    }

    #[test]
    fn accounts_are_split() {
        assert_eq!(logins("@ada, bob ada"), ["ada", "bob"]);
    }
}
