//! The environment of a project: in Overview, the versions it expects and
//! how the installed tools meet them; in Settings, its profiles and
//! variables (secrets in the vault, shown on demand), and the import of a
//! `.env` file.

use gpui::{
    AppContext, ClipboardItem, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, EventName};
use nexora_environments::envvars::masked;
use nexora_environments::{Fit, Profile, Var};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Submitted;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::input::TextField;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::environments::{Check, ENVIRONMENTS_CHANGED, EnvService};

const RELOAD_ON: &[EventName] = &[ENVIRONMENTS_CHANGED];

/// Which part is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Versions expected and gaps (Overview).
    Versions,
    /// Profiles and variables (Settings).
    Variables,
}

/// The environment of a project.
pub struct ProjectEnvironment {
    service: EnvService,
    project: String,
    part: Part,
    checks: Option<Vec<Check>>,
    profiles: Vec<Profile>,
    /// The profile shown.
    profile: Option<String>,
    vars: Vec<Var>,
    /// Secrets shown in clear, by name.
    revealed: Vec<(String, String)>,
    dotenv: Vec<String>,
    key: Entity<TextField>,
    value: Entity<TextField>,
    secret: bool,
    new_profile: Entity<TextField>,
    error: Option<AppError>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProjectEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectEnvironment")
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

/// How a check is shown.
fn fit_badge(fit: Fit) -> (Tone, Msg) {
    match fit {
        Fit::Compatible => (Tone::Success, msg!("views-environments-fit-compatible")),
        Fit::Incompatible => (Tone::Danger, msg!("views-environments-fit-incompatible")),
        Fit::Missing => (Tone::Warning, msg!("views-environments-fit-missing")),
        Fit::Unknown => (Tone::Neutral, msg!("views-environments-fit-unknown")),
    }
}

fn tool_name(id: &str) -> String {
    nexora_environments::catalog::tool(id).map_or_else(|| id.to_string(), |t| t.name.to_string())
}

impl ProjectEnvironment {
    /// The `part` of the environment of `project`.
    pub fn new(
        service: EnvService,
        project: String,
        part: Part,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let key = cx.new(|cx| {
            TextField::new(
                msg!("views-environments-key"),
                msg!("views-environments-keyHint"),
                window,
                cx,
            )
        });
        let value = cx.new(|cx| TextField::new(msg!("views-environments-value"), Text::data(""), window, cx));
        let new_profile = cx.new(|cx| {
            TextField::new(
                msg!("views-environments-newProfile"),
                msg!("views-environments-profileHint"),
                window,
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe_in(&value, window, |this: &mut Self, _, _: &Submitted, window, cx| {
                this.add_var(window, cx);
            }),
            cx.subscribe_in(
                &new_profile,
                window,
                |this: &mut Self, _, _: &Submitted, window, cx| {
                    this.add_profile(window, cx);
                },
            ),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &nexora_core::Event, cx| {
            this.load(cx);
        });
        let mut this = Self {
            service,
            project,
            part,
            checks: None,
            profiles: Vec::new(),
            profile: None,
            vars: Vec::new(),
            revealed: Vec::new(),
            dotenv: Vec::new(),
            key,
            value,
            secret: false,
            new_profile,
            error: None,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let project = self.project.clone();
        let part = self.part;
        let shown = self.profile.clone();
        let task = cx.background_spawn(async move {
            match part {
                Part::Versions => {
                    let tools = service.tools()?;
                    Ok((
                        Some(service.checks(&project, &tools)?),
                        Vec::new(),
                        None,
                        Vec::new(),
                        Vec::new(),
                    ))
                }
                Part::Variables => {
                    let profiles = service.profiles(&project)?;
                    let profile = shown
                        .filter(|id| profiles.iter().any(|p| &p.id == id))
                        .or_else(|| profiles.first().map(|p| p.id.clone()));
                    let vars = match &profile {
                        Some(id) => service.vars(id)?,
                        None => Vec::new(),
                    };
                    let dotenv = service.dotenv_files(&project);
                    Ok::<_, AppError>((None, profiles, profile, vars, dotenv))
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((checks, profiles, profile, vars, dotenv)) => {
                        if checks.is_some() {
                            this.checks = checks;
                        }
                        if this.part == Part::Variables {
                            this.profiles = profiles;
                            this.profile = profile;
                            this.vars = vars;
                            this.dotenv = dotenv;
                        }
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs `work` in the background; an error is shown, a success reloads
    /// (through the event of the service).
    fn act(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&EnvService) -> Result<(), AppError> + Send + 'static,
    ) {
        let service = self.service.clone();
        let task = cx.background_spawn(async move { work(&service) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.load(cx),
                Err(e) => {
                    this.error = Some(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn add_var(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let key = self.key.read(cx).text(cx).trim().to_string();
        let value = self.value.read(cx).text(cx).to_string();
        if key.is_empty() {
            return;
        }
        let secret = self.secret;
        self.key.update(cx, |f, cx| f.set_text("", window, cx));
        self.value.update(cx, |f, cx| f.set_text("", window, cx));
        self.secret = false;
        self.act(cx, move |s| s.set_var(&profile, &key, &value, secret));
    }

    fn add_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_profile.read(cx).text(cx).trim().to_string();
        if name.is_empty() {
            return;
        }
        self.new_profile.update(cx, |f, cx| f.set_text("", window, cx));
        let project = self.project.clone();
        self.act(cx, move |s| s.add_profile(&project, &name).map(drop));
    }

    fn reveal(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(i) = self.revealed.iter().position(|(k, _)| k == key) {
            self.revealed.remove(i);
            cx.notify();
            return;
        }
        let Some(profile) = self.profile.clone() else {
            return;
        };
        match self.service.reveal(&profile, key) {
            Ok(secret) => self.revealed.push((key.to_string(), secret.reveal().to_string())),
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn copy(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            return;
        };
        match self.service.reveal(&profile, key) {
            Ok(secret) => {
                cx.write_to_clipboard(ClipboardItem::new_string(secret.reveal().to_string()));
                Toasts::success(msg!("views-environments-copied"), ToastOptions::default(), cx);
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }

    fn import(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let (project, name) = (self.project.clone(), name.to_string());
        let service = self.service.clone();
        let task = cx.background_spawn(async move {
            let parsed = service.read_dotenv(&project, &name)?;
            let marked: Vec<_> = parsed
                .into_iter()
                .map(|p| {
                    let secret = p.secret;
                    (p, secret)
                })
                .collect();
            service.import(&profile, &marked)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(count) => {
                        this.load(cx);
                        Toasts::success(
                            msg!("views-environments-imported", count = count),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn versions(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let p = cx.global::<Theme>().palette;
        let Some(checks) = &self.checks else {
            return div()
                .text_size(text_px(text::SM.size))
                .text_color(p.text_faint)
                .child(t(&msg!("views-environments-reading"), cx))
                .into_any_element();
        };
        if checks.is_empty() {
            return div()
                .text_size(text_px(text::SM.size))
                .text_color(p.text_faint)
                .child(t(&msg!("views-environments-noExpected"), cx))
                .into_any_element();
        }
        let warnings: Vec<Msg> = checks
            .iter()
            .filter(|c| c.fit == Fit::Incompatible)
            .map(|c| {
                msg!(
                    "views-environments-mismatch",
                    tool = tool_name(&c.expected.tool),
                    expected = c.expected.constraint.clone(),
                    installed = c.installed.clone().unwrap_or_default()
                )
            })
            .collect();
        div()
            .id("project-environment")
            .accessible(Role::List, t(&msg!("views-environments-expected"), cx))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .children(warnings.into_iter().enumerate().map(|(i, m)| {
                div()
                    .id(("env-mismatch", i))
                    .accessible(Role::Alert, t(&m, cx))
                    .text_size(text_px(text::SM.size))
                    .text_color(p.danger)
                    .child(t(&m, cx))
            }))
            .children(checks.iter().map(|c| {
                let (tone, label) = fit_badge(c.fit);
                let name = tool_name(&c.expected.tool);
                let installed = c.installed.clone().unwrap_or_else(|| "—".into());
                let row = format!("{name} {} {installed}", c.expected.constraint);
                div()
                    .id(SharedString::from(format!("env-check-{}", c.expected.tool)))
                    .accessible(Role::ListItem, row)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(text_px(text::SM.size))
                    .child(div().w(px(80.0)).flex_none().truncate().child(name))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("{} → {installed}", c.expected.constraint)),
                    )
                    .child(Badge::new(label).tone(tone))
            }))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(t(&msg!("views-environments-sources"), cx)),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "the profiles, the variables and their form")]
    fn variables(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = cx.global::<Theme>().palette;
        let weak = cx.entity().downgrade();
        let profiles =
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .children(self.profiles.iter().map(|profile| {
                    let id = profile.id.clone();
                    let shown = self.profile.as_ref() == Some(&profile.id);
                    let label: Text = if profile.is_default {
                        msg!("views-environments-profileDefault", name = profile.name.clone()).into()
                    } else {
                        Text::data(profile.name.clone())
                    };
                    Button::new(SharedString::from(format!("env-profile-{}", profile.id)), label)
                        .size(ButtonSize::Sm)
                        .variant(if shown {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.profile = Some(id.clone());
                            this.revealed.clear();
                            this.load(cx);
                        }))
                }));
        let current = self
            .profiles
            .iter()
            .find(|p| Some(&p.id) == self.profile.as_ref())
            .cloned();
        let profile_actions = current.map(|profile| {
            let (project, id) = (self.project.clone(), profile.id.clone());
            let (project2, id2) = (project.clone(), id.clone());
            div().flex().gap(px(6.0)).when(!profile.is_default, |d| {
                d.child(
                    Button::new("env-profile-default", msg!("views-environments-makeDefault"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let (project, id) = (project.clone(), id.clone());
                            this.act(cx, move |s| s.set_default(&project, &id));
                        })),
                )
                .child(
                    Button::new("env-profile-delete", msg!("views-environments-deleteProfile"))
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let (project, id) = (project2.clone(), id2.clone());
                            this.profile = None;
                            this.act(cx, move |s| s.delete_profile(&project, &id));
                        })),
                )
            })
        });
        let rows = self.vars.iter().map(|var| {
            let key = var.key.clone();
            let shown = self
                .revealed
                .iter()
                .find(|(k, _)| k == &var.key)
                .map(|(_, v)| v.clone());
            let value = if var.secret {
                shown.clone().unwrap_or_else(|| masked("secret"))
            } else {
                var.value.clone()
            };
            let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
            let label = if var.secret {
                format!("{key} {}", masked("x"))
            } else {
                format!("{key}={value}")
            };
            div()
                .id(SharedString::from(format!("env-var-{key}")))
                .accessible(Role::ListItem, label)
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(text_px(text::SM.size))
                .child(
                    div()
                        .w(px(180.0))
                        .flex_none()
                        .truncate()
                        .font_family(nexora_ui::fonts::MONO)
                        .child(key.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(nexora_ui::fonts::MONO)
                        .text_color(if var.secret && shown.is_none() {
                            p.text_muted
                        } else {
                            p.text
                        })
                        .child(value),
                )
                .when(var.secret, |d| {
                    d.child(Badge::new(msg!("views-environments-secret")).tone(Tone::Info))
                        .child(
                            IconButton::new(
                                SharedString::from(format!("env-reveal-{key}")),
                                if shown.is_some() {
                                    IconName::EyeOff
                                } else {
                                    IconName::Eye
                                },
                                msg!("views-environments-reveal"),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.reveal(&k1, cx))),
                        )
                })
                .child(
                    IconButton::new(
                        SharedString::from(format!("env-copy-{key}")),
                        IconName::Copy,
                        msg!("views-environments-copy"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.copy(&k2, cx))),
                )
                .child(
                    IconButton::new(
                        SharedString::from(format!("env-delete-{key}")),
                        IconName::Trash2,
                        msg!("views-environments-deleteVar"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(profile) = this.profile.clone() else {
                            return;
                        };
                        let key = k3.clone();
                        this.revealed.retain(|(k, _)| k != &key);
                        this.act(cx, move |s| s.delete_var(&profile, &key));
                    })),
                )
        });
        let secret = self.secret;
        let form = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(180.0)).child(self.key.clone()))
            .child(div().flex_1().min_w(px(160.0)).child(self.value.clone()))
            .child(
                Checkbox::new("env-secret", msg!("views-environments-secret"), secret).on_change(
                    move |on, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.secret = on;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                Button::new("env-add", msg!("views-environments-add"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.add_var(window, cx))),
            );
        let imports = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .children(self.dotenv.iter().map(|name| {
                let file = name.clone();
                Button::new(
                    SharedString::from(format!("env-import-{name}")),
                    msg!("views-environments-import", file = name.clone()),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Secondary)
                .icon(IconName::FilePlus)
                .on_click(cx.listener(move |this, _, _, cx| this.import(&file, cx)))
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(profiles)
            .children(profile_actions)
            .child(
                div()
                    .id("env-vars")
                    .accessible(Role::List, t(&msg!("views-environments-variables"), cx))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .when(self.vars.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(text_px(text::SM.size))
                                .text_color(p.text_faint)
                                .child(t(&msg!("views-environments-noVars"), cx)),
                        )
                    })
                    .children(rows),
            )
            .child(form)
            .when(!self.dotenv.is_empty(), |d| d.child(imports))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().w(px(180.0)).child(self.new_profile.clone()))
                    .child(
                        Button::new("env-add-profile", msg!("views-environments-addProfile"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .on_click(cx.listener(|this, _, window, cx| this.add_profile(window, cx))),
                    ),
            )
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(t(&msg!("views-environments-variablesHint"), cx)),
            )
            .into_any_element()
    }
}

impl Render for ProjectEnvironment {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let danger = cx.global::<Theme>().palette.danger;
        let error = self.error.as_ref().map(|e| t(&Msg::error(e), cx));
        let body = match self.part {
            Part::Versions => self.versions(cx),
            Part::Variables => self.variables(cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .when_some(error, |d, e| {
                d.child(
                    div()
                        .id("env-project-error")
                        .accessible(Role::Alert, e.clone())
                        .text_size(text_px(text::SM.size))
                        .text_color(danger)
                        .child(e),
                )
            })
            .child(body)
    }
}
