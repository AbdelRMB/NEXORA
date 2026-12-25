//! Who has access to a repository: collaborators, invitations and teams,
//! their roles, and new ones.

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Entity, FocusHandle, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Invitation, Member, Role, valid_name};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::section::{Section, State, group, line, read_only};
use crate::github::{GitHubService, PeopleChange, RepoPeople};

/// Whose role is being chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Member(String),
    Invitation(i64, String),
    Team(String),
    /// Of the next invitation, or the next team.
    Next,
}

/// The people of a repository.
pub(super) struct People {
    state: State<RepoPeople>,
    login: Entity<TextField>,
    team: Entity<Select>,
    chosen_team: String,
    /// The role given to who is added.
    next: Role,
    roles: Entity<Menu>,
    choosing: Target,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for People {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("People").finish_non_exhaustive()
    }
}

const fn role_label(role: Role) -> Msg {
    match role {
        Role::Read => msg!("github-role-read"),
        Role::Triage => msg!("github-role-triage"),
        Role::Write => msg!("github-role-write"),
        Role::Maintain => msg!("github-role-maintain"),
        Role::Admin => msg!("github-role-admin"),
    }
}

/// A role as GitHub names it, in the language of the application when it
/// is one of its own.
fn role_text(name: &str) -> Text {
    Role::parse(name).map_or_else(|| Text::data(name.to_string()), |r| role_label(r).into())
}

impl Section for People {
    type Data = RepoPeople;
    type Change = PeopleChange;
    type Query = ();

    fn state(&self) -> &State<RepoPeople> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoPeople> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, (): &()) -> Result<RepoPeople, AppError> {
        github.repo_people(project)
    }

    fn apply(github: &GitHubService, project: &str, change: PeopleChange) -> Result<(), AppError> {
        github.change_people(project, &change)
    }

    fn arrived(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(people) = self.state.ready() else {
            return;
        };
        let options: Vec<SelectOption> = people
            .addable_teams()
            .map(|m| SelectOption::new(m.id.clone(), Text::data(m.name.clone())))
            .collect();
        self.chosen_team.clear();
        self.team.update(cx, |s, cx| {
            s.set_options(options, cx);
            s.set_value(None, cx);
        });
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.login.update(cx, |f, cx| f.set_text("", window, cx));
    }
}

impl People {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let login = cx.new(|cx| {
            TextField::new(
                msg!("github-people-login"),
                msg!("github-people-login"),
                window,
                cx,
            )
        });
        let team = cx.new(|cx| {
            Select::new(
                "github-people-team",
                msg!("github-people-team"),
                Vec::new(),
                None,
                cx,
            )
            .placeholder(msg!("github-people-team"))
            .searchable()
        });
        let roles = cx.new(|cx| Menu::new(msg!("github-people-role"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&login, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&team, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.chosen_team = e.0.to_string();
                cx.notify();
            }),
            cx.subscribe_in(
                &roles,
                window,
                |this: &mut Self, _, e: &MenuChosen, window, cx| {
                    if let Some(role) = Role::parse(&e.0) {
                        this.give(role, window, cx);
                    }
                },
            ),
        ];
        let mut this = Self {
            state: State::new(github, project, home),
            login,
            team,
            chosen_team: String::new(),
            next: Role::Write,
            roles,
            choosing: Target::Next,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    /// Gives the role chosen to whom the menu was opened for.
    fn give(&mut self, role: Role, window: &mut Window, cx: &mut Context<Self>) {
        let (change, name) = match self.choosing.clone() {
            Target::Next => {
                self.next = role;
                cx.notify();
                return;
            }
            Target::Member(login) => (PeopleChange::Member(login.clone(), Some(role)), login),
            Target::Invitation(id, login) => (PeopleChange::Invitation(id, Some(role)), login),
            Target::Team(team) => (PeopleChange::Team(team.clone(), Some(role)), team),
        };
        let role = t(&role_label(role), cx).to_string();
        self.send(
            change,
            msg!("github-people-changed", name = name, role = role),
            window,
            cx,
        );
    }

    /// The button that shows a role, and changes it when it can be.
    fn role(&self, i: usize, now: &str, target: Target, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        if locked {
            return Badge::new(role_text(now)).into_any_element();
        }
        let current = Role::parse(now);
        Button::new(("github-people-role", i), role_text(now))
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Secondary)
            .icon(IconName::ChevronDown)
            .disabled(self.state.busy)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.choosing = target.clone();
                let entries = Role::ALL.map(|r| {
                    let item = MenuItem::new(r.as_str(), role_label(r));
                    MenuEntry::Item(if Some(r) == current {
                        item.icon(IconName::Check)
                    } else {
                        item
                    })
                });
                this.roles.update(cx, |m, cx| {
                    m.set_entries(entries.into(), cx);
                    m.open_at(event.position(), window, cx);
                });
            }))
            .into_any_element()
    }

    /// The button that takes an access back.
    fn remove(
        &self,
        i: usize,
        label: Msg,
        spec: impl Fn() -> (Confirmation, PeopleChange, Msg) + 'static,
        cx: &mut Context<Self>,
    ) -> IconButton {
        IconButton::new(("github-people-remove", i), IconName::Trash2, label)
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .disabled(self.state.busy)
            .on_click(cx.listener(move |this, _, window, cx| {
                let (spec, change, done) = spec();
                this.ask(spec, change, done, window, cx);
            }))
    }

    fn member(
        &self,
        i: usize,
        m: &Member,
        people: &RepoPeople,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let owner = m.id.eq_ignore_ascii_case(&people.owner);
        let about = if owner {
            Some(msg!("github-people-owner"))
        } else if m.id == people.me {
            Some(msg!("github-people-you"))
        } else {
            None
        };
        let about = about.map(|m| t(&m, cx).into_any_element());
        let fixed = owner || !people.admin;
        let login = m.id.clone();
        let mine = m.id == people.me;
        line(m.name.clone(), about, theme)
            .child(self.role(
                i,
                &m.role,
                Target::Member(m.id.clone()),
                fixed || !people.organization,
                cx,
            ))
            .when(!fixed, |d| {
                d.child(self.remove(
                    i,
                    msg!("github-people-remove", name = login.clone()),
                    move || {
                        let mut spec = Confirmation::new(
                            msg!("github-people-removeTitle", name = login.clone()),
                            msg!("github-people-removeAction"),
                        );
                        spec.consequences = vec![if mine {
                            msg!("github-people-removeMe").into()
                        } else {
                            msg!("github-people-removeWhat").into()
                        }];
                        (
                            spec,
                            PeopleChange::Member(login.clone(), None),
                            msg!("github-people-removed", name = login.clone()),
                        )
                    },
                    cx,
                ))
            })
            .into_any_element()
    }

    fn invitation(
        &self,
        i: usize,
        v: &Invitation,
        people: &RepoPeople,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, login) = (v.id, v.login.clone());
        let target = Target::Invitation(v.id, v.login.clone());
        line(
            v.login.clone(),
            Some(RelativeTime::new(("github-people-invited", i), v.at).into_any_element()),
            theme,
        )
        .when(v.expired, |d| {
            d.child(Badge::new(msg!("github-people-expired")).tone(Tone::Warning))
        })
        .child(self.role(i, &v.role, target, !people.admin || !people.organization, cx))
        .when(people.admin, |d| {
            d.child(self.remove(
                i,
                msg!("github-people-cancel", name = login.clone()),
                move || {
                    (
                        Confirmation::new(
                            msg!("github-people-cancelTitle", name = login.clone()),
                            msg!("github-people-cancelAction"),
                        ),
                        PeopleChange::Invitation(id, None),
                        msg!("github-people-cancelled", name = login.clone()),
                    )
                },
                cx,
            ))
        })
        .into_any_element()
    }

    fn team_line(
        &self,
        i: usize,
        m: &Member,
        people: &RepoPeople,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, name) = (m.id.clone(), m.name.clone());
        line(
            m.name.clone(),
            Some(format!("@{}/{}", people.owner, m.id).into_any_element()),
            theme,
        )
        .child(self.role(i, &m.role, Target::Team(m.id.clone()), !people.admin, cx))
        .when(people.admin, |d| {
            d.child(self.remove(
                i,
                msg!("github-people-remove", name = name.clone()),
                move || {
                    let mut spec = Confirmation::new(
                        msg!("github-people-removeTitle", name = name.clone()),
                        msg!("github-people-removeAction"),
                    );
                    spec.consequences = vec![msg!("github-people-removeTeam").into()];
                    (
                        spec,
                        PeopleChange::Team(id.clone(), None),
                        msg!("github-people-removed", name = name.clone()),
                    )
                },
                cx,
            ))
        })
        .into_any_element()
    }

    /// The fields that give access to someone, or to a team.
    fn add(&self, people: &RepoPeople, cx: &mut Context<Self>) -> gpui::Div {
        let login = self
            .login
            .read(cx)
            .text(cx)
            .trim()
            .trim_start_matches('@')
            .to_string();
        let role = people.organization.then_some(self.next);
        let team = self.chosen_team.clone();
        let known = people.members.iter().any(|m| m.id.eq_ignore_ascii_case(&login));
        let invite = Button::new("github-people-invite", msg!("github-people-invite"))
            .variant(ButtonVariant::Primary)
            .size(ButtonSize::Sm)
            .loading(self.state.busy)
            .disabled(self.state.busy || known || valid_name(&login).is_err())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.send(
                    PeopleChange::Invite(login.clone(), role),
                    msg!("github-people-invited", name = login.clone()),
                    window,
                    cx,
                );
            }));
        let teams = people.addable_teams().next().is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(self.login.clone()))
                    .when(people.organization, |d| {
                        d.child(self.role(usize::MAX, self.next.as_str(), Target::Next, false, cx))
                    })
                    .child(invite),
            )
            .when(teams, |d| {
                let next = self.next;
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().min_w_0().child(self.team.clone()))
                        .child(
                            Button::new("github-people-addTeam", msg!("github-people-addTeam"))
                                .size(ButtonSize::Sm)
                                .disabled(self.state.busy || team.is_empty())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.send(
                                        PeopleChange::Team(team.clone(), Some(next)),
                                        msg!("github-people-teamAdded", name = team.clone()),
                                        window,
                                        cx,
                                    );
                                })),
                        ),
                )
            })
    }

    fn content(&self, people: &RepoPeople, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let members = people.members.iter().enumerate();
        let members: Vec<AnyElement> = members
            .map(|(i, m)| self.member(i, m, people, theme, cx))
            .collect();
        // Each line has its own numbers, for its buttons.
        let from = members.len();
        let invitations = people.invitations.iter().enumerate();
        let invitations: Vec<AnyElement> = invitations
            .map(|(i, v)| self.invitation(from + i, v, people, theme, cx))
            .collect();
        let from = from + invitations.len();
        let teams = people.teams.iter().enumerate();
        let teams: Vec<AnyElement> = teams
            .map(|(i, m)| self.team_line(from + i, m, people, theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .children((!people.admin).then(|| read_only(theme, cx)))
            .when(people.admin, |d| d.child(self.add(people, cx)))
            .child(group(
                &msg!("github-people-members"),
                &msg!("github-people-noMember"),
                members,
                theme,
                cx,
            ))
            .when(!invitations.is_empty(), |d| {
                d.child(group(
                    &msg!("github-people-invitations"),
                    &msg!("github-people-noMember"),
                    invitations,
                    theme,
                    cx,
                ))
            })
            .when(people.organization, |d| {
                d.child(group(
                    &msg!("github-people-teams"),
                    &msg!("github-people-noTeam"),
                    teams,
                    theme,
                    cx,
                ))
            })
            .into_any_element()
    }
}

impl Render for People {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let people = self.state.ready().cloned();
        let content = people.map(|p| self.content(&p, &theme, cx));
        self.frame("github-admin-people", content, cx)
            .child(self.roles.clone())
    }
}
