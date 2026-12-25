//! What was chosen: a repository, a file, a conversation or someone.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_github::{CodeHit, Member, OrgInvitation, OrgMember, time_millis};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tag, Tone};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::super::conversation::{Loading, Message};
use super::super::section::{group, line, notice};
use super::{Detail, ExploreView, Place, count};
use crate::github::{OrgChange, OrgInside, PersonPage, RemoteRepository, RemoteSubject};
use crate::views::github::repositories::OpenHere;
use crate::views::github::stars::CloneUrl;

/// A fact with its icon.
fn fact(icon: IconName, text: SharedString, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .text_color(theme.palette.text_muted)
        .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
        .child(text)
}

fn ghost(id: impl Into<gpui::ElementId>, icon: IconName, label: Msg) -> IconButton {
    IconButton::new(id, icon, label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
}

/// The button that opens the page on GitHub.
fn outside(url: &str) -> IconButton {
    let url = url.to_string();
    ghost(
        "github-explore-outside",
        IconName::ExternalLink,
        msg!("github-pulls-openOnGitHub"),
    )
    .on_click(move |_, _, cx| super::super::external::open(&url, cx))
}

impl ExploreView {
    pub(super) fn main(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (title, buttons, content) = match &self.detail {
            Loading::Idle => {
                return div()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new(IconName::Search, msg!("github-explore-pick"))
                            .description(msg!("github-explore-pickHint")),
                    )
                    .into_any_element();
            }
            Loading::Busy => (
                String::new(),
                Vec::new(),
                div().child(Spinner::new()).into_any_element(),
            ),
            Loading::Failed(e) => (
                String::new(),
                Vec::new(),
                ErrorState::new("github-explore-detail-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load_detail(cx)))
                    .into_any_element(),
            ),
            Loading::Ready(Detail::Repository(page, readme)) => (
                page.repository.full_name.clone(),
                self.repository_buttons(page, theme, cx),
                Self::repository_page(page, readme.clone().map(IntoElement::into_any_element), theme, cx),
            ),
            Loading::Ready(Detail::File(file, code, cut)) => (
                file.path.clone(),
                Self::file_buttons(file, cx),
                Self::file_page(code.clone().map(IntoElement::into_any_element), *cut, theme, cx),
            ),
            Loading::Ready(Detail::Subject(repo, subject, texts)) => (
                format!("{} #{}", subject.issue.title, subject.issue.number),
                Self::subject_buttons(repo, subject, cx),
                Self::subject_page(repo, subject, texts, theme, cx),
            ),
            Loading::Ready(Detail::Person(page)) => (
                if page.person.name.is_empty() {
                    page.person.login.clone()
                } else {
                    page.person.name.clone()
                },
                vec![outside(&page.person.url).into_any_element()],
                self.person_page(page, theme, cx),
            ),
        };
        // Each place is read from its start.
        let id = SharedString::from(format!("github-explore-place-{}", self.detail_reading));
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        ghost(
                            "github-explore-back",
                            IconName::ArrowLeft,
                            msg!("github-explore-back"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(buttons),
            )
            .child(
                div()
                    .id(id)
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(16.0))
                    .p(px(16.0))
                    .overflow_y_scroll()
                    .child(content)
                    .scrollbar(),
            )
            .into_any_element()
    }

    /// A button that leads to another place.
    fn leads(id: &'static str, label: impl Into<Text>, place: Place, cx: &mut Context<Self>) -> AnyElement {
        Button::new(id, label)
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .on_click(cx.listener(move |this, _, _, cx| this.open(place.clone(), cx)))
            .into_any_element()
    }

    fn repository_buttons(
        &self,
        page: &RemoteRepository,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let repo = &page.repository;
        let owner = repo.owner.login.clone();
        let mut out = vec![Self::leads(
            "github-explore-owner",
            Text::data(owner.clone()),
            Place::Person(owner),
            cx,
        )];
        if let Some(a) = &page.attention {
            let (id, on) = (a.id.clone(), !a.starred);
            let star = ghost(
                "github-explore-star",
                IconName::Star,
                if a.starred {
                    msg!("github-star-remove")
                } else {
                    msg!("github-gists-star")
                },
            )
            .pressed(a.starred)
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                let (id, sent) = (id.clone(), id.clone());
                this.send(
                    move |github| github.star(&sent, on),
                    None,
                    move |this, (), _| {
                        if let Loading::Ready(Detail::Repository(page, _)) = &mut this.detail
                            && let Some(a) = &mut page.attention
                            && a.id == id
                        {
                            a.starred = on;
                        }
                    },
                    cx,
                );
            }));
            out.push(if a.starred {
                star.color(theme.palette.warning.into()).into_any_element()
            } else {
                star.into_any_element()
            });
        }
        let name = repo.full_name.clone();
        out.push(
            ghost(
                "github-explore-fork",
                IconName::GitFork,
                msg!("github-explore-fork"),
            )
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                let name = name.clone();
                this.send(
                    move |github| github.fork_remote(&name),
                    Some(msg!("github-explore-forked")),
                    |this, fork, cx| {
                        this.home = Loading::Idle;
                        this.open(Place::Repository(fork), cx);
                    },
                    cx,
                );
            }))
            .into_any_element(),
        );
        out.push(outside(&repo.html_url).into_any_element());
        out.push(if let Some(project) = page.project.clone() {
            Button::new("github-explore-project", msg!("github-explore-openHere"))
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(OpenHere(project.clone()))))
                .into_any_element()
        } else {
            let url = repo.clone_url.clone();
            Button::new("github-explore-clone", msg!("github-page-clone"))
                .icon(IconName::FolderPlus)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CloneUrl(url.clone()))))
                .into_any_element()
        });
        out
    }

    fn repository_page(
        page: &RemoteRepository,
        readme: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let repo = &page.repository;
        let described = repo.description.clone().filter(|d| !d.trim().is_empty());
        let licence = repo.license.as_ref().map(|l| {
            l.spdx_id
                .clone()
                .filter(|id| !id.is_empty() && id != "NOASSERTION")
                .unwrap_or_else(|| l.name.clone())
        });
        let parent = repo.parent.as_ref().map(|f| f.full_name.clone());
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(described.map(|d| div().child(d)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .text_size(text_px(text::SM.size))
                    .child(Badge::new(Msg::dynamic(
                        nexora_i18n::msg_prefix!("github-visibility-"),
                        repo.visibility(),
                    )))
                    .when(repo.archived, |d| {
                        d.child(Badge::new(msg!("github-code-archived")).tone(Tone::Warning))
                    })
                    .child(fact(
                        IconName::Star,
                        t(&msg!("github-code-stars", count = count(repo.stars, cx)), cx),
                        theme,
                    ))
                    .child(fact(
                        IconName::GitFork,
                        t(&msg!("github-code-forks", count = count(repo.forks, cx)), cx),
                        theme,
                    ))
                    .children(licence.map(|l| fact(IconName::ShieldCheck, l.into(), theme))),
            )
            .children(parent.map(|parent| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(p.text_muted)
                    .child(t(&msg!("github-explore-forkOf"), cx))
                    .child(Self::leads(
                        "github-explore-parent",
                        Text::data(parent.clone()),
                        Place::Repository(parent),
                        cx,
                    ))
            }))
            .when(!repo.topics.is_empty(), |d| {
                d.child(
                    div().flex().flex_wrap().gap(px(4.0)).children(
                        repo.topics.iter().enumerate().map(|(i, topic)| {
                            Tag::new(("github-explore-topic", i), Text::data(topic.clone()))
                        }),
                    ),
                )
            })
            .child(
                div()
                    .pt(px(12.0))
                    .border_t_1()
                    .border_color(p.border)
                    .child(readme.unwrap_or_else(|| {
                        div()
                            .text_color(p.text_muted)
                            .child(t(&msg!("github-code-noReadme"), cx))
                            .into_any_element()
                    })),
            )
            .into_any_element()
    }

    fn file_buttons(file: &CodeHit, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            Self::leads(
                "github-explore-repository",
                Text::data(file.repository.clone()),
                Place::Repository(file.repository.clone()),
                cx,
            ),
            outside(&file.url).into_any_element(),
        ]
    }

    fn file_page(code: Option<AnyElement>, cut: bool, theme: &Theme, cx: &gpui::App) -> AnyElement {
        let faint = |m: Msg| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(t(&m, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(code.unwrap_or_else(|| faint(msg!("github-explore-binary")).into_any_element()))
            .when(cut, |d| d.child(faint(msg!("github-explore-cut"))))
            .into_any_element()
    }

    fn subject_buttons(repo: &str, subject: &RemoteSubject, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            Self::leads(
                "github-explore-repository",
                Text::data(repo.to_string()),
                Place::Repository(repo.to_string()),
                cx,
            ),
            outside(&subject.issue.html_url).into_any_element(),
        ]
    }

    fn subject_page(
        repo: &str,
        subject: &RemoteSubject,
        texts: &[Option<gpui::Entity<nexora_widgets::markdown::Markdown>>],
        theme: &Theme,
        cx: &gpui::App,
    ) -> AnyElement {
        let issue = &subject.issue;
        let first = (issue.user.login.clone(), issue.created_at.as_str());
        let others = subject.comments.iter();
        let others = others.map(|c| (c.user.login.clone(), c.created_at.as_str()));
        let messages = std::iter::once(first).chain(others).enumerate();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(if issue.state == "closed" {
                        Badge::new(msg!("github-explore-closed"))
                    } else {
                        Badge::new(msg!("github-explore-open")).tone(Tone::Success)
                    })
                    .child(repo.to_string()),
            )
            .children(messages.map(|(i, (author, at))| {
                Message {
                    id: ("github-explore-message", i),
                    author,
                    label: None,
                    at: time_millis(at),
                    body: texts.get(i).cloned().flatten(),
                    empty: msg!("github-pulls-noDescription"),
                    reactions: None,
                }
                .render(theme, cx)
            }))
            .into_any_element()
    }

    fn person_page(&self, page: &PersonPage, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let who = &page.person;
        let muted = |text: SharedString| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(theme.palette.text_muted)
                .child(text)
        };
        let facts: Vec<String> = [&who.company, &who.location, &who.site]
            .into_iter()
            .filter(|f| !f.is_empty())
            .cloned()
            .collect();
        let repositories: Vec<AnyElement> = page
            .repositories
            .iter()
            .enumerate()
            .map(|(i, r)| self.repository(("github-explore-theirs", i), r, false, theme, cx))
            .collect();
        let head = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(muted(format!("@{}", who.login).into()))
                    .when(who.organization, |d| {
                        d.child(Badge::new(msg!("github-explore-organization")))
                    }),
            )
            .when(!who.bio.is_empty(), |d| d.child(who.bio.clone()))
            .when(!facts.is_empty(), |d| d.child(muted(facts.join(" · ").into())))
            .child(muted(t(
                &msg!("github-explore-followers", count = who.followers),
                cx,
            )));
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(head)
            .children(
                page.inside
                    .as_ref()
                    .map(|inside| self.inside(&who.login, inside, theme, cx)),
            )
            .child(group(
                &msg!("github-explore-repositories", count = who.repos),
                &msg!("github-explore-noRepository"),
                repositories,
                theme,
                cx,
            ))
            .into_any_element()
    }

    fn member(
        &self,
        org: &str,
        i: usize,
        m: &OrgMember,
        manage: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (org, login) = (org.to_string(), m.login.clone());
        line(m.login.clone(), None, theme)
            .when(m.admin, |d| d.child(Badge::new(msg!("github-org-admin"))))
            .child(Self::see(i, &m.login, cx))
            .when(manage, |d| {
                d.child(
                    ghost(
                        ("github-org-remove", i),
                        IconName::Trash2,
                        msg!("github-org-remove", name = login.clone()),
                    )
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut spec = Confirmation::new(
                            msg!("github-org-removeTitle", name = login.clone(), org = org.clone()),
                            msg!("github-org-removeAction"),
                        );
                        spec.consequences = vec![msg!("github-org-removeWhat").into()];
                        let done = msg!("github-org-removed", name = login.clone());
                        let change = OrgChange::Remove(login.clone());
                        this.ask_org(spec, org.clone(), change, done, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn see(i: usize, login: &str, cx: &mut Context<Self>) -> IconButton {
        let place = Place::Person(login.to_string());
        ghost(
            ("github-org-see", i),
            IconName::ArrowRight,
            msg!("github-org-see", name = login.to_string()),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.open(place.clone(), cx)))
    }

    fn invitation(
        &self,
        org: &str,
        i: usize,
        invited: &OrgInvitation,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (org, id, who) = (org.to_string(), invited.id, invited.who.clone());
        line(invited.who.clone(), None, theme)
            .when(invited.admin, |d| d.child(Badge::new(msg!("github-org-admin"))))
            .child(
                Button::new(("github-org-cancel", i), msg!("github-org-cancel"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let done = msg!("github-org-canceled", name = who.clone());
                        this.change_org(org.clone(), OrgChange::CancelInvitation(id), done, cx);
                    })),
            )
            .into_any_element()
    }

    /// The people and the teams of an organization the account is in.
    fn inside(&self, org: &str, inside: &OrgInside, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let manage = inside.can_manage;
        let members = inside.members.iter().enumerate();
        let members: Vec<AnyElement> = members
            .map(|(i, m)| self.member(org, i, m, manage, theme, cx))
            .collect();
        let team = |m: &Member| line(m.name.clone(), None, theme).into_any_element();
        let teams: Vec<AnyElement> = inside.teams.iter().map(team).collect();
        let invited: Option<Vec<AnyElement>> = inside.invitations.as_ref().map(|list| {
            let list = list.iter().enumerate();
            list.map(|(i, v)| self.invitation(org, i, v, theme, cx)).collect()
        });
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(group(
                &msg!("github-org-members"),
                &msg!("github-org-noMember"),
                members,
                theme,
                cx,
            ))
            .child(group(
                &msg!("github-org-teams"),
                &msg!("github-org-noTeam"),
                teams,
                theme,
                cx,
            ))
            .children(invited.map(|invited| {
                group(
                    &msg!("github-org-invitations"),
                    &msg!("github-org-noInvitation"),
                    invited,
                    theme,
                    cx,
                )
                .child(self.invite(org, cx))
            }))
            .when(inside.admin && !manage, |d| {
                d.child(notice(
                    &msg!("github-account-scope", scope = "admin:org"),
                    theme,
                    cx,
                ))
            })
    }

    fn invite(&self, org: &str, cx: &mut Context<Self>) -> Div {
        let login = self.invite.read(cx).text(cx).trim().to_string();
        let (org, admin) = (org.to_string(), self.invite_admin);
        let this = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().w(px(260.0)).child(self.invite.clone()))
            .child(
                Checkbox::new("github-org-invite-admin", msg!("github-org-asAdmin"), admin).on_change(
                    move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.invite_admin = on;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                Button::new("github-org-invite", msg!("github-org-invite"))
                    .size(ButtonSize::Sm)
                    .disabled(self.busy || login.is_empty())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let done = msg!("github-org-inviteSent", name = login.clone());
                        this.invite.update(cx, |f, cx| f.set_text("", window, cx));
                        this.invite_admin = false;
                        this.change_org(org.clone(), OrgChange::Invite(login.clone(), admin), done, cx);
                    })),
            )
    }
}
