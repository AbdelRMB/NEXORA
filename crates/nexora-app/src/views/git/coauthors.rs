//! What GitHub adds to the commit form, when the view is shown in the
//! GitHub section: co-authors chosen among the collaborators, and a warning
//! when the commits would not be credited to the connected account.

use std::collections::BTreeSet;

use gpui::{
    AnyElement, AppContext, Context, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder,
};
use nexora_git::Identity;
use nexora_github::ACCOUNT_CHANGED;
use nexora_i18n::msg;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::{GitView, faint, notify};
use crate::github::{Attribution, CoAuthor, GitHubService, Level, REPOSITORIES_CHANGED};

/// The Git trailer GitHub reads to credit the co-authors of a commit.
const CO_AUTHOR_TRAILER: &str = "Co-authored-by";
/// Most collaborators offered.
const MAX_SHOWN: usize = 30;

/// The trailer lines of the chosen co-authors.
pub(crate) fn co_author_lines(people: &[CoAuthor], chosen: &BTreeSet<String>) -> Vec<String> {
    people
        .iter()
        .filter(|p| chosen.contains(&p.login))
        .map(|p| format!("{CO_AUTHOR_TRAILER}: {} <{}>", p.login, p.email))
        .collect()
}

/// A commit message with its trailers, after a blank line.
pub(crate) fn with_trailers(message: String, lines: &[String]) -> String {
    if lines.is_empty() {
        message
    } else {
        format!("{message}\n\n{}", lines.join("\n"))
    }
}

/// What the GitHub additions remember.
pub(super) struct Extras {
    github: GitHubService,
    people: Vec<CoAuthor>,
    chosen: BTreeSet<String>,
    attribution: Option<Attribution>,
}

impl GitView {
    /// Adds the GitHub additions to the commit form.
    pub fn with_github(&mut self, github: GitHubService, cx: &mut Context<Self>) {
        self.extras = Some(Extras {
            github,
            people: Vec::new(),
            chosen: BTreeSet::new(),
            attribution: None,
        });
        // A repository is accessible once verified, after the connection.
        observe_events(
            cx,
            &[ACCOUNT_CHANGED, REPOSITORIES_CHANGED],
            |this: &mut Self, _, cx| this.load_extras(cx),
        );
        self.load_extras(cx);
    }

    fn load_extras(&mut self, cx: &mut Context<Self>) {
        let Some(extras) = &self.extras else {
            return;
        };
        let (github, id) = (extras.github.clone(), self.id.clone());
        let task = cx.background_spawn(async move {
            let linked =
                github.connected() && github.project(&id).is_ok_and(|r| r.level == Level::Accessible);
            if !linked {
                return (Vec::new(), None);
            }
            (
                github.co_authors(&id).unwrap_or_default(),
                github.attribution(&id).ok(),
            )
        });
        cx.spawn(async move |this, cx| {
            let (people, attribution) = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(extras) = &mut this.extras {
                    extras.people = people;
                    extras.attribution = attribution;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The trailers to add to the commit message.
    pub(super) fn trailers(&self) -> Vec<String> {
        self.extras
            .as_ref()
            .map_or_else(Vec::new, |e| co_author_lines(&e.people, &e.chosen))
    }

    /// Forgets the co-authors once the commit is made.
    pub(super) fn clear_co_authors(&mut self) {
        if let Some(extras) = &mut self.extras {
            extras.chosen.clear();
        }
    }

    fn use_no_reply(&mut self, email: String, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let name = self
            .details
            .ready()
            .map_or_else(String::new, |d| d.identity.name.clone());
        self.work(
            window,
            cx,
            move |s, id| s.set_identity(id, &Identity { name, email }, false),
            |this, result, _, cx| {
                notify(result, None, cx);
                this.load_extras(cx);
            },
        );
    }

    /// The co-authors and the attribution warning, when there are some.
    pub(super) fn render_extras(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let extras = self.extras.as_ref()?;
        let people: Vec<AnyElement> = extras
            .people
            .iter()
            .take(MAX_SHOWN)
            .map(|p| {
                let login = p.login.clone();
                let this = cx.entity().downgrade();
                Checkbox::new(
                    gpui::SharedString::from(format!("git-co-author-{login}")),
                    nexora_i18n::Text::data(login.clone()),
                    extras.chosen.contains(&login),
                )
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(extras) = &mut this.extras {
                            if on {
                                extras.chosen.insert(login.clone());
                            } else {
                                extras.chosen.remove(&login);
                            }
                        }
                        cx.notify();
                    });
                })
                .into_any_element()
            })
            .collect();
        let warning = extras
            .attribution
            .as_ref()
            .filter(|a| a.connected && !a.matches && !a.identity_email.is_empty());
        if people.is_empty() && warning.is_none() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .when(!people.is_empty(), |d| {
                    d.child(faint(t(&msg!("github-commit-coAuthors"), cx), theme))
                        .child(div().flex().flex_wrap().gap(px(8.0)).children(people))
                })
                .when_some(warning.cloned(), |d, a| {
                    let email = a.no_reply.clone();
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.warning)
                            .child(Icon::new(IconName::AlertTriangle).size(IconSize::Xs))
                            .child(div().flex_1().min_w_0().child(t(
                                &msg!("github-commit-notAttributed", email = a.identity_email),
                                cx,
                            ))),
                    )
                    .child(
                        Button::new(
                            "git-use-no-reply",
                            msg!("github-commit-useNoReply", email = a.no_reply),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.use_no_reply(email.clone(), window, cx);
                        })),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{co_author_lines, with_trailers};
    use crate::github::CoAuthor;

    #[test]
    fn the_chosen_co_authors_become_trailers() {
        let people = vec![
            CoAuthor {
                login: "octo".into(),
                email: "1+octo@users.noreply.github.com".into(),
            },
            CoAuthor {
                login: "cat".into(),
                email: "2+cat@users.noreply.github.com".into(),
            },
        ];
        let chosen = BTreeSet::from(["cat".to_string()]);
        let lines = co_author_lines(&people, &chosen);
        assert_eq!(lines, ["Co-authored-by: cat <2+cat@users.noreply.github.com>"]);
        assert_eq!(
            with_trailers("fix".into(), &lines),
            format!("fix\n\n{}", lines[0])
        );
        assert_eq!(with_trailers("fix".into(), &[]), "fix");
    }
}
