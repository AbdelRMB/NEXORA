//! What answers a message without a word: its reactions, given and taken
//! back, and the issues and pull requests that mention it. The people and
//! the issues completed in a comment as it is written.

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_github::{CrossReference, Echoes, Reaction, Reactions};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::fonts;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::markdown_editor::{EditorEvent, MarkdownEditor};
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::external;
use crate::github::GitHubService;

/// The name of a reaction.
const fn name(reaction: Reaction) -> Msg {
    match reaction {
        Reaction::Up => msg!("github-reaction-up"),
        Reaction::Down => msg!("github-reaction-down"),
        Reaction::Laugh => msg!("github-reaction-laugh"),
        Reaction::Hooray => msg!("github-reaction-hooray"),
        Reaction::Confused => msg!("github-reaction-confused"),
        Reaction::Heart => msg!("github-reaction-heart"),
        Reaction::Rocket => msg!("github-reaction-rocket"),
        Reaction::Eyes => msg!("github-reaction-eyes"),
    }
}

/// The menu of the reactions, and the message it is opened for.
pub(super) struct Reacting {
    menu: Entity<Menu>,
    subject: String,
    _chosen: Subscription,
}

/// A view that shows messages people react to.
pub(super) trait Reacts: Sized + 'static {
    /// The service.
    fn github(&self) -> &GitHubService;
    /// The menu.
    fn reacting(&mut self) -> &mut Reacting;
    /// The reactions shown.
    fn echoes(&mut self) -> Option<&mut Echoes>;
}

impl Reacting {
    pub(super) fn new<V: Reacts>(cx: &mut Context<V>) -> Self {
        let entries = Reaction::ALL
            .into_iter()
            .map(|r| MenuEntry::Item(MenuItem::new(r.as_str(), name(r)).emoji(r.emoji())))
            .collect();
        let menu = cx.new(|cx| Menu::new(msg!("github-reaction-add"), entries, cx));
        let chosen = cx.subscribe(&menu, |this: &mut V, _, chosen: &MenuChosen, cx| {
            let subject = this.reacting().subject.clone();
            let reaction = Reaction::ALL
                .into_iter()
                .find(|r| r.as_str() == chosen.0.as_ref());
            if let Some(reaction) = reaction {
                react(this, subject, reaction, cx);
            }
        });
        Self {
            menu,
            subject: String::new(),
            _chosen: chosen,
        }
    }

    /// The menu, to draw in the view.
    pub(super) fn menu(&self) -> Entity<Menu> {
        self.menu.clone()
    }
}

fn toggle<V: Reacts>(this: &mut V, subject: &str, reaction: Reaction) -> Option<bool> {
    let reactions = this.echoes()?.of_mut(subject)?;
    reactions.toggle(reaction);
    Some(reactions.mine(reaction))
}

/// Gives a reaction or takes it back: shown at once, undone when GitHub
/// refuses.
fn react<V: Reacts>(this: &mut V, subject: String, reaction: Reaction, cx: &mut Context<V>) {
    let Some(on) = toggle(this, &subject, reaction) else {
        return;
    };
    let github = this.github().clone();
    let sent = subject.clone();
    let task = cx.background_spawn(async move { github.react(&sent, reaction, on) });
    cx.spawn(async move |this, cx| {
        let result = task.await;
        let _ = this.update(cx, |this, cx| {
            if let Err(e) = result {
                toggle(this, &subject, reaction);
                Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                cx.notify();
            }
        });
    })
    .detach();
    cx.notify();
}

/// The reactions under a message; none while they are not known.
pub(super) fn reactions<V: Reacts>(
    index: usize,
    reactions: Option<&Reactions>,
    theme: &Theme,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let reactions = reactions.filter(|r| !r.subject.is_empty())?;
    let p = theme.palette;
    let chips = reactions.counts.iter().map(|c| {
        let (subject, reaction) = (reactions.subject.clone(), c.reaction);
        let label = t(
            &msg!(
                "github-reaction-count",
                count = c.count,
                name = t(&name(reaction), cx).to_string()
            ),
            cx,
        );
        div()
            .id((reaction.as_str(), index))
            .accessible(Role::Button, label)
            .aria_toggled(if c.mine {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(24.0))
            .px(px(8.0))
            .rounded_full()
            .border_1()
            .border_color(if c.mine { theme.accent.color } else { p.border })
            .when(c.mine, |d| d.bg(p.surface_hover))
            .hover(|s| s.bg(p.surface_hover))
            .focus_visible(|s| s.border_color(theme.focus_ring()))
            .cursor_pointer()
            .text_size(text_px(text::XS.size))
            .child(div().font_family(fonts::EMOJI).child(reaction.emoji()))
            .child(c.count.to_string())
            .on_click(cx.listener(move |this, _, _, cx| react(this, subject.clone(), reaction, cx)))
    });
    let subject = reactions.subject.clone();
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .children(chips)
        .child(
            IconButton::new(
                ("github-react", index),
                IconName::Smile,
                msg!("github-reaction-add"),
            )
            .size(ButtonSize::Xs)
            .variant(ButtonVariant::Ghost)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let reacting = this.reacting();
                reacting.subject.clone_from(&subject);
                let menu = reacting.menu.clone();
                menu.update(cx, |m, cx| m.open_at(event.position(), window, cx));
            })),
        );
    Some(row.into_any_element())
}

/// A line of a conversation that is not a message: what happened.
pub(super) fn event_line(
    id: usize,
    icon: IconName,
    line: impl IntoElement,
    at: i64,
    theme: &Theme,
) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .text_size(text_px(text::SM.size))
        .text_color(theme.palette.text_muted)
        .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
        .child(line)
        .when(at > 0, |d| {
            d.child(
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(RelativeTime::new(("github-event", id), at)),
            )
        })
}

/// What mentions the conversation of `page` (its address): who, and a link
/// to it.
pub(super) fn reference(index: usize, r: &CrossReference, page: &str, theme: &Theme, cx: &App) -> AnyElement {
    let p = theme.palette;
    // Its repository is only said when it is another one.
    let target = if page.contains(&format!("/{}/", r.repository)) {
        format!("#{}", r.number)
    } else {
        format!("{}#{}", r.repository, r.number)
    };
    let label = format!("{} {target}", r.title);
    let said = if r.closes {
        msg!("github-reference-closes", actor = r.actor.clone())
    } else {
        msg!("github-reference-mentions", actor = r.actor.clone())
    };
    let url = r.url.clone();
    let line = div()
        .flex()
        .flex_wrap()
        .min_w_0()
        .gap_x(px(5.0))
        .child(t(&said, cx))
        .child(
            div()
                .id(("github-reference", index))
                .accessible(Role::Link, label)
                .tab_index(0)
                .flex()
                .min_w_0()
                .gap(px(5.0))
                .cursor_pointer()
                .rounded(px(3.0))
                .hover(Styled::underline)
                .focus_visible(|s| s.bg(p.surface_hover))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(p.text)
                        .child(r.title.clone()),
                )
                .child(div().flex_none().text_color(p.text_faint).child(target))
                .on_click(move |_, _, cx| external::open(&url, cx)),
        );
    let icon = if r.pull {
        IconName::GitPullRequest
    } else {
        IconName::CircleDot
    };
    event_line(index, icon, line, r.at, theme).into_any_element()
}

/// The people of a conversation, the last to speak first.
pub(super) fn people_of(author: &str, comments: &[nexora_github::Comment]) -> Vec<SharedString> {
    let mut people: Vec<SharedString> = Vec::new();
    let said = comments.iter().rev().map(|c| c.user.login.as_str());
    for login in said.chain([author]) {
        if !login.is_empty() && !people.iter().any(|p| p.as_ref() == login) {
            people.push(login.to_string().into());
        }
    }
    people
}

/// A field of `rows` lines of Markdown that completes the people (`@`) and
/// the issues and pull requests (`#`) of the repository of `project`.
pub(super) fn writing<V: 'static>(
    github: &GitHubService,
    project: &str,
    (name, hint): (Msg, Msg),
    rows: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<MarkdownEditor> {
    let field = cx.new(|cx| MarkdownEditor::framed(name, hint, rows, window, cx));
    let (github, project) = (github.clone(), project.to_string());
    cx.subscribe(&field, move |_, field, event: &EditorEvent, cx| {
        if *event != EditorEvent::Mentioning {
            return;
        }
        let (github, project) = (github.clone(), project.clone());
        let task = cx.background_spawn(async move { github.mentions(&project) });
        let field = field.downgrade();
        cx.spawn(async move |_, cx| {
            let found = task.await;
            let _ = field.update(cx, |f, cx| f.set_mentions(found, cx));
        })
        .detach();
    })
    .detach();
    field
}
