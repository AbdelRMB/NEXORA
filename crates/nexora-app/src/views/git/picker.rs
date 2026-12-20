//! The branch picker (Ctrl+Shift+B) of a project: a fuzzy search over its
//! local and remote branches; Enter switches, or creates the branch typed.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Render, Role, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_git::Branch;
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, TextInput};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::IconName;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog;
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable as _;

use crate::commands::rank;
use crate::dialogs::scrim;
use crate::git::GitService;

/// What was chosen.
#[derive(Clone, Debug)]
pub enum Pick {
    /// Switch to this branch.
    Switch(Branch),
    /// Create a branch with this name.
    Create(String),
}

/// The picker closed, with the choice when one was made.
#[derive(Clone, Debug)]
pub struct Picked(pub Option<Pick>);

/// The picker.
pub struct BranchPicker {
    input: Entity<TextInput>,
    branches: Vec<Branch>,
    results: Vec<usize>,
    active: usize,
    scroll: ScrollHandle,
    answered: bool,
    /// Drawn as a drop-down at this point (window coordinates) instead of a
    /// centred dialog.
    anchor: Option<Point<Pixels>>,
    _changed: Subscription,
}

impl std::fmt::Debug for BranchPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BranchPicker")
            .field("branches", &self.branches.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Picked> for BranchPicker {}

impl BranchPicker {
    /// Opens the picker of the repository `id`, the focus in its search
    /// field; the branches are read in the background.
    pub fn new(service: GitService, id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new(msg!("git-picker-label"), msg!("git-picker-placeholder"), cx));
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| this.refilter(cx));
        dialog::open(vec![input.focus_handle(cx)], window, cx);
        let task = cx.background_spawn(async move { service.branches(&id) });
        cx.spawn(async move |this, cx| {
            let branches = task.await;
            let _ = this.update(cx, |this, cx| {
                match branches {
                    Ok(list) => this.branches = list,
                    Err(e) => tracing::warn!(error = %e, "cannot list the branches"),
                }
                this.refilter(cx);
            });
        })
        .detach();
        Self {
            input,
            branches: Vec::new(),
            results: Vec::new(),
            active: 0,
            scroll: ScrollHandle::new(),
            answered: false,
            anchor: None,
            _changed: changed,
        }
    }

    /// Drawn as a drop-down whose top left corner is at `anchor` (window
    /// coordinates), as the branch menu of GitHub Desktop.
    #[must_use]
    pub fn anchored_at(mut self, anchor: Point<Pixels>) -> Self {
        self.anchor = Some(anchor);
        self
    }

    fn query(&self, cx: &gpui::App) -> String {
        self.input.read(cx).text().trim().to_string()
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let names: Vec<String> = self.branches.iter().map(|b| b.name.clone()).collect();
        self.results = rank(&names, &self.query(cx));
        self.active = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// The rows: the branches found, then "create" when a name is typed.
    fn count(&self, cx: &gpui::App) -> usize {
        self.results.len() + usize::from(!self.query(cx).is_empty())
    }

    fn answer(&mut self, pick: Option<Pick>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        cx.emit(Picked(pick));
    }

    fn choose(&mut self, position: usize, window: &mut Window, cx: &mut Context<Self>) {
        let pick = match self.results.get(position) {
            Some(&i) => self.branches.get(i).cloned().map(Pick::Switch),
            None if position == self.results.len() => {
                let name = self.query(cx).replace(' ', "-");
                (!name.is_empty()).then_some(Pick::Create(name))
            }
            None => None,
        };
        if pick.is_some() {
            self.answer(pick, window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.count(cx);
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active = (self.active + 1) % count,
            "up" if count > 0 => self.active = (self.active + count - 1) % count,
            "pagedown" => self.active = (self.active + 8).min(count.saturating_sub(1)),
            "pageup" => self.active = self.active.saturating_sub(8),
            "enter" => {
                cx.stop_propagation();
                self.choose(self.active, window, cx);
                return;
            }
            "escape" => {
                cx.stop_propagation();
                self.answer(None, window, cx);
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        self.scroll.scroll_to_item(self.active);
        cx.notify();
    }

    fn row(
        &self,
        position: usize,
        branch: Option<&Branch>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = position == self.active;
        let (icon, title) = match branch {
            Some(b) => (
                if b.remote {
                    IconName::Cloud
                } else {
                    IconName::GitBranch
                },
                b.name.clone(),
            ),
            None => (IconName::Plus, t(&msg!("git-picker-create"), cx).to_string()),
        };
        div()
            .id(("branch", position))
            .accessible(Role::ListBoxOption, title.clone())
            .aria_selected(active)
            .when(active, StatefulInteractiveElement::aria_active_descendant)
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(36.0))
            .px(px(8.0))
            .rounded(px(radius::MD))
            .when(active, |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .child(Icon::new(icon).size(IconSize::Sm).color(theme.palette.text_muted))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(branch.is_some(), |d| d.font_weight(FontWeight::MEDIUM))
                    .child(title),
            )
            .when(branch.is_some_and(|b| b.current), |d| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.accent.color)
                        .child(t(&msg!("git-branches-current"), cx)),
                )
            })
            .child(div().flex_1())
            .when_some(branch.filter(|b| b.date > 0), |d, b| {
                d.child(
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_faint)
                        .child(RelativeTime::new(
                            ("branch-date", position),
                            b.date.saturating_mul(1000),
                        )),
                )
            })
            .on_click(cx.listener(move |this, _, window, cx| this.choose(position, window, cx)))
            .into_any_element()
    }
}

impl Render for BranchPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let label = t(&msg!("git-picker-label"), cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (position, &index) in self.results.clone().iter().enumerate() {
            let branch = self.branches.get(index).cloned();
            rows.push(self.row(position, branch.as_ref(), &theme, cx));
        }
        let creating = !self.query(cx).is_empty();
        if creating {
            rows.push(self.row(self.results.len(), None, &theme, cx));
        }
        let empty = self.results.is_empty();
        let anchor = self.anchor;
        let panel = div()
            .id("branch-picker")
            .accessible(Role::Dialog, label.clone())
            .occlude()
            .self_start()
            .when(anchor.is_none(), |d| d.mt(px(72.0)).w(px(640.0)))
            .when(anchor.is_some(), |d| {
                d.w(px(380.0)).on_mouse_down_out(
                    cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| this.answer(None, window, cx)),
                )
            })
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(radius::LG))
            .border_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.bg_elevated)
            .shadow_xl()
            .text_color(theme.palette.text)
            .text_size(text_px(text::SM.size))
            .capture_key_down(cx.listener(Self::on_key))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .text_size(text_px(text::BASE.size))
                    .child(
                        Icon::new(IconName::Search)
                            .size(IconSize::Md)
                            .color(theme.palette.text_faint),
                    )
                    .child(div().flex_1().child(self.input.clone())),
            )
            .child(
                div()
                    .id("branch-picker-list")
                    .accessible(Role::ListBox, label)
                    .overflow_y_scroll()
                    .max_h(px(420.0))
                    .p(px(4.0))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(16.0))
                                .flex()
                                .justify_center()
                                .text_color(theme.palette.text_faint)
                                .child(t(&msg!("git-picker-empty"), cx)),
                        )
                    })
                    .children(rows)
                    .scrollbar_for(&self.scroll),
            );
        match anchor {
            Some(position) => nexora_ui::layers::floating(
                nexora_ui::layers::Layer::Dropdown,
                position,
                gpui::Anchor::TopLeft,
                panel,
            )
            .into_any_element(),
            None => nexora_ui::layers::modal(window, scrim(&theme), panel).into_any_element(),
        }
    }
}
