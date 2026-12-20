//! The Terminals tab of a project: its terminals, its profiles, its saved
//! and detected commands and their runs.

use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_terminal::store::{Command, HistoryEntry, Profile};
use nexora_terminal::suggest::Suggestion;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::IconName;
use nexora_widgets::button::{Button, ButtonSize, ButtonVariant, IconButton};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::Badge;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::area::TerminalArea;
use super::forms::{CommandForm, ProfileForm, Saved};
use super::workspace::{self, Surface, TerminalWorkspace};
use crate::startup::Services;
use crate::terminals::{Runnable, TerminalService};

/// Runs listed.
const HISTORY_SHOWN: i64 = 50;

/// A part of the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Terminals,
    Profiles,
    Commands,
}

impl Section {
    fn id(self) -> &'static str {
        match self {
            Section::Terminals => "terminals",
            Section::Profiles => "profiles",
            Section::Commands => "commands",
        }
    }
}

/// What the tab lists, read in the background.
#[derive(Clone, Debug, Default)]
struct Lists {
    profiles: Vec<Profile>,
    suggested: Vec<Profile>,
    commands: Vec<Command>,
    detected: Vec<Suggestion>,
    history: Vec<HistoryEntry>,
}

/// An open form or confirmation.
enum Overlay {
    Profile(Entity<ProfileForm>),
    Command(Entity<CommandForm>),
    Confirm(Entity<ConfirmDialog>),
}

/// The Terminals tab of a project.
pub struct ProjectTerminals {
    service: TerminalService,
    workspace: Entity<TerminalWorkspace>,
    area: Entity<TerminalArea>,
    project_id: String,
    surface: Surface,
    section: Section,
    lists: Option<Result<Lists, AppError>>,
    overlay: Option<Overlay>,
    overlay_subscription: Option<Subscription>,
    /// Terminals of the project, to show a new one when it opens.
    count: usize,
    _watch: Subscription,
}

impl std::fmt::Debug for ProjectTerminals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectTerminals")
            .field("project", &self.project_id)
            .finish_non_exhaustive()
    }
}

impl ProjectTerminals {
    /// The tab of `project`, opened on its terminals.
    pub fn new(
        services: &std::sync::Arc<Services>,
        project: uuid::Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let workspace = workspace::workspace(services, cx);
        let surface = Surface::Project(project);
        let area = cx.new(|cx| TerminalArea::new(workspace.clone(), surface, window, cx));
        let count = workspace.read(cx).tabs(surface).len();
        let watch = cx.observe(&workspace, move |this: &mut Self, workspace, cx| {
            let count = workspace.read(cx).tabs(surface).len();
            if count > this.count && this.section != Section::Terminals {
                this.section = Section::Terminals;
                cx.notify();
            }
            this.count = count;
        });
        let mut this = Self {
            service: services.terminal.clone(),
            workspace,
            area,
            project_id: project.to_string(),
            surface,
            section: Section::Terminals,
            lists: None,
            overlay: None,
            overlay_subscription: None,
            count,
            _watch: watch,
        };
        this.load(cx);
        this
    }

    /// The folder of new terminals.
    pub fn set_project_dir(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.area.update(cx, |a, _| a.set_project_dir(dir));
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let (service, id) = (self.service.clone(), self.project_id.clone());
        let task = cx.background_spawn(async move {
            Ok::<_, AppError>(Lists {
                profiles: service.store().profiles(&id)?,
                suggested: service.suggested_profiles(&id)?,
                commands: service.store().commands(&id)?,
                detected: service.suggested_commands(&id)?,
                history: service.store().history(&id, HISTORY_SHOWN)?,
            })
        });
        cx.spawn(async move |this, cx| {
            let lists = task.await;
            let _ = this.update(cx, |this, cx| {
                this.lists = Some(lists);
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs `work` in the background, then reloads the lists (or shows its
    /// error).
    fn act(
        &mut self,
        work: impl FnOnce(&TerminalService) -> Result<(), AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let service = self.service.clone();
        let task = cx.background_spawn(async move { work(&service) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = result {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
                this.load(cx);
            });
        })
        .detach();
    }

    fn edit_profile(&mut self, profile: Profile, window: &mut Window, cx: &mut Context<Self>) {
        let shells = self.service.shells();
        let service = self.service.clone();
        let form = cx.new(|cx| ProfileForm::new(service, profile, &shells, window, cx));
        self.overlay_subscription = Some(cx.subscribe(&form, |this: &mut Self, _, saved: &Saved, cx| {
            this.overlay = None;
            if saved.0 {
                this.load(cx);
            }
            cx.notify();
        }));
        self.overlay = Some(Overlay::Profile(form));
        cx.notify();
    }

    fn edit_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let profiles = self
            .lists
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .map_or_default(|l| l.profiles.clone());
        let service = self.service.clone();
        let form = cx.new(|cx| CommandForm::new(service, command, &profiles, window, cx));
        self.overlay_subscription = Some(cx.subscribe(&form, |this: &mut Self, _, saved: &Saved, cx| {
            this.overlay = None;
            if saved.0 {
                this.load(cx);
            }
            cx.notify();
        }));
        self.overlay = Some(Overlay::Command(form));
        cx.notify();
    }

    fn confirm(
        &mut self,
        spec: Confirmation,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut then = Some(then);
        self.overlay_subscription = Some(cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.overlay = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(then) = then.take()
                {
                    then(this, cx);
                }
                cx.notify();
            },
        ));
        self.overlay = Some(Overlay::Confirm(dialog));
        cx.notify();
    }

    /// Runs a command, asking first when needed; the terminals come in
    /// front.
    /// Runs a saved or detected command in this tab, after the consent.
    pub(crate) fn run(&mut self, what: Runnable, window: &mut Window, cx: &mut Context<Self>) {
        self.section = Section::Terminals;
        self.area.update(cx, TerminalArea::claim);
        let (surface, project) = (self.surface, self.project_id.clone());
        self.workspace
            .update(cx, |w, cx| w.ask_run(surface, what, project, window, cx));
        cx.notify();
    }

    fn open_profile(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.section = Section::Terminals;
        self.area.update(cx, TerminalArea::claim);
        let (surface, project) = (self.surface, self.project_id.clone());
        self.workspace
            .update(cx, |w, cx| w.open_profile(surface, id, &project, window, cx));
        cx.notify();
    }

    fn icon(
        id: impl Into<ElementId>,
        icon: IconName,
        label: Msg,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        IconButton::new(id, icon, label)
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Sm)
            .on_click(cx.listener(move |this, _, window, cx| on(this, window, cx)))
            .into_any_element()
    }

    fn heading(
        title: &Msg,
        help: Option<Msg>,
        action: Option<AnyElement>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_end()
            .gap(px(12.0))
            .pt(px(16.0))
            .pb(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .child(
                        div()
                            .id(SharedString::from(format!("heading-{}", title.key())))
                            .accessible(Role::Heading, t(title, cx))
                            .text_size(text_px(text::SM.size))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.palette.text)
                            .child(t(title, cx)),
                    )
                    .when_some(help, |d, help| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(t(&help, cx)),
                        )
                    }),
            )
            .when_some(action, ParentElement::child)
            .into_any_element()
    }

    fn row(id: impl Into<ElementId>, theme: &Theme) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .hover(|s| s.bg(theme.palette.surface_hover))
    }

    fn mono(value: &str, theme: &Theme) -> impl IntoElement {
        div()
            .truncate()
            .font(nexora_ui::fonts::mono())
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_muted)
            .child(value.to_string())
    }

    fn empty(message: &Msg, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        div()
            .px(px(12.0))
            .py(px(10.0))
            .text_size(text_px(text::SM.size))
            .text_color(theme.palette.text_faint)
            .child(t(message, cx))
            .into_any_element()
    }

    fn card(rows: Vec<AnyElement>, theme: &Theme) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_subtle)
            .overflow_hidden()
            .children(rows)
            .into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "one layout, read top to bottom")]
    fn profiles(&mut self, lists: &Lists, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let new = Button::new("profile-new", msg!("terminal-profiles-new"))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Secondary)
            .icon(IconName::Plus)
            .on_click(cx.listener({
                let project = self.project_id.clone();
                move |this, _, window, cx| {
                    let profile = Profile {
                        project_id: project.clone(),
                        kind: "general".into(),
                        dir_mode: "project".into(),
                        ..Profile::default()
                    };
                    this.edit_profile(profile, window, cx);
                }
            }))
            .into_any_element();
        let count = lists.profiles.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, p) in lists.profiles.iter().enumerate() {
            let kind = Msg::dynamic(nexora_i18n::msg_prefix!("terminal-profiles-kinds-"), &p.kind);
            let name = p.name.clone();
            let (open, edit, dup, del) = (p.id.clone(), p.clone(), p.id.clone(), p.clone());
            let ids: Vec<String> = lists.profiles.iter().map(|x| x.id.clone()).collect();
            let (up_ids, down_ids) = (ids.clone(), ids);
            let mut row = Self::row(("profile", i), theme).child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .truncate()
                                    .text_color(theme.palette.text)
                                    .child(name.clone()),
                            )
                            .child(Badge::new(kind))
                            .when(p.project_id.is_empty(), |d| {
                                d.child(Badge::new(msg!("terminal-commands-global")))
                            }),
                    )
                    .when(!p.startup.is_empty(), |d| d.child(Self::mono(&p.startup, theme))),
            );
            if !p.startup.is_empty() && !p.approved {
                let (id, startup, pname) = (p.id.clone(), p.startup.clone(), p.name.clone());
                row = row.child(
                    Button::new(("profile-approve", i), msg!("terminal-profiles-approve"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Secondary)
                        .icon(IconName::ShieldCheck)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let mut spec = Confirmation::new(
                                msg!("terminal-profiles-approveTitle", name = pname.clone()),
                                msg!("terminal-profiles-approve"),
                            );
                            spec.danger = false;
                            spec.description = Some(msg!("terminal-profiles-approveDescription").into());
                            spec.consequences = vec![Text::data(startup.clone())];
                            let id = id.clone();
                            this.confirm(
                                spec,
                                move |this, cx| this.act(move |s| s.store().approve_startup(&id), cx),
                                window,
                                cx,
                            );
                        })),
                );
            } else if p.approved {
                row = row.child(Badge::new(msg!("terminal-profiles-approved")));
            }
            row = row
                .child(Self::icon(
                    ("profile-open", i),
                    IconName::Play,
                    msg!("terminal-profiles-open", name = name.clone()),
                    cx,
                    move |this, window, cx| {
                        this.open_profile(&open, window, cx);
                    },
                ))
                .child(Self::icon(
                    ("profile-edit", i),
                    IconName::Pencil,
                    msg!("terminal-profiles-edit", name = name.clone()),
                    cx,
                    move |this, window, cx| {
                        this.edit_profile(edit.clone(), window, cx);
                    },
                ))
                .child(Self::icon(
                    ("profile-dup", i),
                    IconName::Copy,
                    msg!("terminal-profiles-duplicate", name = name.clone()),
                    cx,
                    {
                        let copy = name.clone();
                        move |this, _, cx| {
                            let (id, label) = (dup.clone(), copy.clone());
                            let copy_name =
                                t(&msg!("terminal-profiles-copyName", name = label), cx).to_string();
                            this.act(
                                move |s| s.store().duplicate_profile(&id, &copy_name).map(drop),
                                cx,
                            );
                        }
                    },
                ));
            if i > 0 {
                row = row.child(Self::icon(
                    ("profile-up", i),
                    IconName::ArrowUp,
                    msg!("terminal-profiles-up", name = name.clone()),
                    cx,
                    move |this, _, cx| {
                        let mut order = up_ids.clone();
                        order.swap(i, i - 1);
                        this.act(move |s| s.store().reorder_profiles(&order), cx);
                    },
                ));
            }
            if i + 1 < count {
                row = row.child(Self::icon(
                    ("profile-down", i),
                    IconName::ArrowDown,
                    msg!("terminal-profiles-down", name = name.clone()),
                    cx,
                    move |this, _, cx| {
                        let mut order = down_ids.clone();
                        order.swap(i, i + 1);
                        this.act(move |s| s.store().reorder_profiles(&order), cx);
                    },
                ));
            }
            row = row.child(Self::icon(
                ("profile-delete", i),
                IconName::Trash2,
                msg!("terminal-profiles-delete", name = name.clone()),
                cx,
                move |this, window, cx| {
                    let spec = Confirmation::new(
                        msg!("terminal-profiles-deleteTitle", name = del.name.clone()),
                        msg!("terminal-profiles-deleteConfirm"),
                    );
                    let id = del.id.clone();
                    this.confirm(
                        spec,
                        move |this, cx| this.act(move |s| s.store().delete_profile(&id), cx),
                        window,
                        cx,
                    );
                },
            ));
            rows.push(row.into_any_element());
        }
        if rows.is_empty() {
            rows.push(Self::empty(&msg!("terminal-profiles-none"), theme, cx));
        }
        let mut out = vec![
            Self::heading(&msg!("terminal-profiles-title"), None, Some(new), theme, cx),
            Self::card(rows, theme),
        ];
        if !lists.suggested.is_empty() {
            let suggested: Vec<AnyElement> = lists
                .suggested
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let p2 = p.clone();
                    Self::row(("profile-suggested", i), theme)
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(div().text_color(theme.palette.text).child(p.name.clone()))
                                .child(Badge::new(Msg::dynamic(
                                    nexora_i18n::msg_prefix!("terminal-profiles-kinds-"),
                                    &p.kind,
                                ))),
                        )
                        .child(
                            Button::new(("profile-add", i), msg!("terminal-profiles-add"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .icon(IconName::Plus)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let p = p2.clone();
                                    this.act(move |s| s.store().save_profile(p).map(drop), cx);
                                })),
                        )
                        .into_any_element()
                })
                .collect();
            out.push(Self::heading(
                &msg!("terminal-profiles-suggestions"),
                Some(msg!("terminal-profiles-suggestionsHelp")),
                None,
                theme,
                cx,
            ));
            out.push(Self::card(suggested, theme));
        }
        div().flex().flex_col().children(out).into_any_element()
    }

    #[allow(clippy::too_many_lines, reason = "one layout, read top to bottom")]
    fn commands(&mut self, lists: &Lists, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let new = Button::new("command-new", msg!("terminal-commands-new"))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Secondary)
            .icon(IconName::Plus)
            .on_click(cx.listener({
                let project = self.project_id.clone();
                move |this, _, window, cx| {
                    let command = Command {
                        project_id: project.clone(),
                        ..Command::default()
                    };
                    this.edit_command(command, window, cx);
                }
            }))
            .into_any_element();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, c) in lists.commands.iter().enumerate() {
            let name = c.name.clone();
            let (run, edit, del, fav) = (c.id.clone(), c.clone(), c.clone(), c.clone());
            let row = Self::row(("command", i), theme)
                .child(Self::icon(
                    ("command-fav", i),
                    IconName::Star,
                    msg!("terminal-commands-favorite"),
                    cx,
                    move |this, _, cx| {
                        let mut c = fav.clone();
                        c.favorite = !c.favorite;
                        this.act(move |s| s.store().save_command(c).map(drop), cx);
                    },
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .items_center()
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(if c.favorite {
                                            theme.palette.warning
                                        } else {
                                            theme.palette.text
                                        })
                                        .child(name.clone()),
                                )
                                .when(c.project_id.is_empty(), |d| {
                                    d.child(Badge::new(msg!("terminal-commands-global")))
                                })
                                .when(c.button, |d| {
                                    d.child(Badge::new(msg!("terminal-commands-launchers")))
                                })
                                .when(c.approved, |d| {
                                    d.child(Badge::new(msg!("terminal-commands-approved")))
                                }),
                        )
                        .child(Self::mono(&c.command, theme)),
                )
                .child(Self::icon(
                    ("command-run", i),
                    IconName::Play,
                    msg!("terminal-commands-run", name = name.clone()),
                    cx,
                    move |this, window, cx| {
                        this.run(Runnable::Saved(run.clone()), window, cx);
                    },
                ))
                .child(Self::icon(
                    ("command-edit", i),
                    IconName::Pencil,
                    msg!("terminal-commands-edit", name = name.clone()),
                    cx,
                    move |this, window, cx| {
                        this.edit_command(edit.clone(), window, cx);
                    },
                ))
                .child(Self::icon(
                    ("command-delete", i),
                    IconName::Trash2,
                    msg!("terminal-commands-delete", name = name.clone()),
                    cx,
                    move |this, window, cx| {
                        let spec = Confirmation::new(
                            msg!("terminal-commands-deleteTitle", name = del.name.clone()),
                            msg!("terminal-commands-deleteConfirm"),
                        );
                        let id = del.id.clone();
                        this.confirm(
                            spec,
                            move |this, cx| this.act(move |s| s.store().delete_command(&id), cx),
                            window,
                            cx,
                        );
                    },
                ));
            rows.push(row.into_any_element());
        }
        if rows.is_empty() {
            rows.push(Self::empty(&msg!("terminal-commands-none"), theme, cx));
        }
        let mut out = vec![
            Self::heading(&msg!("terminal-commands-title"), None, Some(new), theme, cx),
            Self::card(rows, theme),
        ];
        if !lists.detected.is_empty() {
            let project = self.project_id.clone();
            let detected: Vec<AnyElement> = lists
                .detected
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let (run, save) = (s.clone(), s.clone());
                    let project = project.clone();
                    Self::row(("detected", i), theme)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.0))
                                        .items_center()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_color(theme.palette.text)
                                                .child(s.name.clone()),
                                        )
                                        .child(Badge::new(Text::data(s.source.clone())))
                                        .when(!s.dir.is_empty(), |d| {
                                            d.child(Badge::new(Text::data(s.dir.clone())))
                                        }),
                                )
                                .child(Self::mono(&s.command, theme)),
                        )
                        .child(Self::icon(
                            ("detected-run", i),
                            IconName::Play,
                            msg!("terminal-commands-run", name = s.name.clone()),
                            cx,
                            move |this, window, cx| {
                                this.run(Runnable::Detected(run.clone()), window, cx);
                            },
                        ))
                        .child(Self::icon(
                            ("detected-save", i),
                            IconName::Plus,
                            msg!("terminal-commands-saveSuggestion", name = s.name.clone()),
                            cx,
                            move |this, window, cx| {
                                let command = Command {
                                    project_id: project.clone(),
                                    name: save.name.clone(),
                                    command: save.command.clone(),
                                    dir: save.dir.clone(),
                                    ..Command::default()
                                };
                                this.edit_command(command, window, cx);
                            },
                        ))
                        .into_any_element()
                })
                .collect();
            out.push(Self::heading(
                &msg!("terminal-commands-suggestions"),
                Some(msg!("terminal-commands-suggestionsHelp")),
                None,
                theme,
                cx,
            ));
            out.push(Self::card(detected, theme));
        }
        let format = Format::of(cx);
        let now = nexora_core::clock::unix_millis(std::time::SystemTime::now());
        let history: Vec<AnyElement> = if lists.history.is_empty() {
            vec![Self::empty(&msg!("terminal-history-none"), theme, cx)]
        } else {
            lists
                .history
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    let (label, colour) = match h.exit_code {
                        Some(0) => (msg!("terminal-history-exit", code = 0), theme.palette.success),
                        Some(code) => (msg!("terminal-history-exit", code = code), theme.palette.danger),
                        None => (msg!("terminal-history-typed"), theme.palette.text_faint),
                    };
                    Self::row(("history", i), theme)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(theme.palette.text)
                                        .child(h.name.clone()),
                                )
                                .child(Self::mono(&h.command, theme)),
                        )
                        .child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_faint)
                                .child(format.relative(h.ran_at, now)),
                        )
                        .child(
                            div()
                                .w(px(64.0))
                                .flex()
                                .justify_end()
                                .text_size(text_px(text::XS.size))
                                .text_color(colour)
                                .child(t(&label, cx)),
                        )
                        .into_any_element()
                })
                .collect()
        };
        out.push(Self::heading(
            &msg!("terminal-history-title"),
            None,
            None,
            theme,
            cx,
        ));
        out.push(Self::card(history, theme));
        div().flex().flex_col().children(out).into_any_element()
    }
}

impl ProjectTerminals {
    /// The saved commands shown as launch buttons.
    fn launchers(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let commands: Vec<Command> = self
            .lists
            .as_ref()
            .and_then(|l| l.as_ref().ok())
            .map_or_default(|l| l.commands.iter().filter(|c| c.button).cloned().collect());
        commands
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                Button::new(("launcher", i), Text::data(c.name.clone()))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .icon(IconName::Play)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.run(Runnable::Saved(c.id.clone()), window, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    }
}

impl Render for ProjectTerminals {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let switcher = SegmentedControl::new(
            "terminal-sections",
            msg!("terminal-project-sections"),
            vec![
                Choice::new("terminals", msg!("terminal-project-terminals")),
                Choice::new("profiles", msg!("terminal-project-profiles")),
                Choice::new("commands", msg!("terminal-project-commands")),
            ],
            self.section.id(),
        )
        .on_change(move |v: SharedString, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.section = match v.as_ref() {
                    "profiles" => Section::Profiles,
                    "commands" => Section::Commands,
                    _ => Section::Terminals,
                };
                if this.section != Section::Terminals {
                    this.load(cx);
                }
                cx.notify();
            });
        });
        let body: AnyElement = match self.section {
            Section::Terminals => div()
                .flex_1()
                .min_h_0()
                .child(self.area.clone())
                .into_any_element(),
            section => {
                let lists = match &self.lists {
                    None => None,
                    Some(Err(e)) => Some(Err(Msg::error(e))),
                    Some(Ok(l)) => Some(Ok(l.clone())),
                };
                let content = match lists {
                    None => div().into_any_element(),
                    Some(Err(e)) => Self::empty(&e, &theme, cx),
                    Some(Ok(lists)) => {
                        if section == Section::Profiles {
                            self.profiles(&lists, &theme, cx)
                        } else {
                            self.commands(&lists, &theme, cx)
                        }
                    }
                };
                div()
                    .id("terminal-project-lists")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.0))
                    .pb(px(24.0))
                    .child(div().max_w(px(960.0)).child(content))
                    .scrollbar()
                    .into_any_element()
            }
        };
        let launchers = self.launchers(cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(24.0))
                    .py(px(10.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(switcher)
                    .child(div().flex_1())
                    .when(!launchers.is_empty(), |d| {
                        d.child(
                            div()
                                .id("terminal-launchers")
                                .accessible(Role::Toolbar, t(&msg!("terminal-commands-launchers"), cx))
                                .flex()
                                .flex_wrap()
                                .gap(px(6.0))
                                .children(launchers),
                        )
                    }),
            )
            .child(body)
            .map(|d| match &self.overlay {
                Some(Overlay::Profile(f)) => d.child(f.clone()),
                Some(Overlay::Command(f)) => d.child(f.clone()),
                Some(Overlay::Confirm(c)) => d.child(c.clone()),
                None => d,
            })
    }
}
