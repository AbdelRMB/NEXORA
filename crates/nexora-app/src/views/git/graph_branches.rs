//! Which branches the graph of the history shows: a search and one box per
//! branch.

use std::collections::BTreeSet;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_git::{Branch, MAX_LOG_REFERENCES};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible as _;
use nexora_ui::i18n::t;
use nexora_ui::scale::px;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::Theme;
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonVariant};

use crate::git::GitService;

/// Most branches listed: a search finds the others.
const MAX_ROWS: usize = 200;

/// The dialog closed, with the branches chosen when it was confirmed.
#[derive(Clone, Debug)]
pub(super) struct Chosen(pub(super) Option<Vec<String>>);

/// The choice of the branches.
pub(super) struct GraphBranches {
    search: Entity<SearchInput>,
    text: String,
    branches: Option<Vec<Branch>>,
    chosen: BTreeSet<String>,
    error: Option<Msg>,
    answered: bool,
    _changed: Subscription,
}

impl EventEmitter<Chosen> for GraphBranches {}

impl GraphBranches {
    /// The branches of the repository `id`, those of `chosen` ticked.
    pub(super) fn new(
        service: GitService,
        id: String,
        chosen: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search =
            cx.new(|cx| SearchInput::new(msg!("git-graph-search"), msg!("git-graph-search"), window, cx));
        let changed = cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
            this.text = e.0.trim().to_lowercase();
            cx.notify();
        });
        let first = search.focus_handle(cx);
        dialog::open(vec![first.clone(), cx.focus_handle()], window, cx);
        window.focus(&first, cx);
        let task = cx.background_spawn(async move { service.branches(&id) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                match found {
                    Ok(list) => {
                        // A branch deleted since is no longer chosen.
                        this.chosen.retain(|name| list.iter().any(|b| b.name == *name));
                        if this.chosen.is_empty() {
                            this.chosen
                                .extend(list.iter().filter(|b| b.current).map(|b| b.name.clone()));
                        }
                        this.branches = Some(list);
                    }
                    Err(e) => {
                        this.error = Some(Msg::error(&e));
                        this.branches = Some(Vec::new());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            search,
            text: String::new(),
            branches: None,
            chosen: chosen.iter().cloned().collect(),
            error: None,
            answered: false,
            _changed: changed,
        }
    }

    fn close(&mut self, chosen: Option<Vec<String>>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(Chosen(chosen));
    }

    fn list(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let Some(branches) = &self.branches else {
            return div().child(Spinner::new()).into_any_element();
        };
        let kept: Vec<&Branch> = branches
            .iter()
            .filter(|b| b.name.to_lowercase().contains(&self.text))
            .take(MAX_ROWS)
            .collect();
        if kept.is_empty() {
            return div()
                .text_color(theme.palette.text_muted)
                .child(t(&msg!("git-picker-empty"), cx))
                .into_any_element();
        }
        let this = cx.entity().downgrade();
        let rows = kept.into_iter().map(|b| {
            let (name, this) = (b.name.clone(), this.clone());
            Checkbox::new(
                SharedString::from(format!("git-graph-branch-{name}")),
                Text::data(name.clone()),
                self.chosen.contains(&name),
            )
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if on {
                        this.chosen.insert(name.clone());
                    } else {
                        this.chosen.remove(&name);
                    }
                    cx.notify();
                });
            })
        });
        div()
            .id("git-graph-branches")
            .accessible(Role::List, t(&msg!("git-graph-title"), cx))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .max_h(px(320.0))
            .overflow_y_scroll()
            .children(rows)
            .scrollbar()
            .into_any_element()
    }
}

impl Render for GraphBranches {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let close = cx.entity().downgrade();
        let many = self.chosen.len() > MAX_LOG_REFERENCES;
        let said = self
            .error
            .clone()
            .or_else(|| many.then(|| msg!("git-graph-tooMany", count = MAX_LOG_REFERENCES)));
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("git-graph-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.close(None, window, cx))),
            )
            .child(
                Button::new(
                    "git-graph-show",
                    msg!("git-graph-show", count = self.chosen.len()),
                )
                .variant(ButtonVariant::Primary)
                .disabled(self.chosen.is_empty() || many)
                .on_click(cx.listener(|this, _, window, cx| {
                    let chosen = this.chosen.iter().cloned().collect();
                    this.close(Some(chosen), window, cx);
                })),
            );
        Dialog::new(msg!("git-graph-title"))
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(self.search.clone())
                    .child(self.list(&theme, cx))
                    .children(said.map(|m| div().text_color(theme.palette.danger).child(t(&m, cx)))),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = close.update(cx, |this, cx| this.close(None, window, cx));
            })
    }
}
