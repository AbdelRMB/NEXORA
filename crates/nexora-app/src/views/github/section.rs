//! What the pages that manage something on GitHub share: reading in the background,
//! a change sent (confirmed first when it takes something away) then the
//! whole read again, and the error shown below.

use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{ErrorState, Spinner};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::conversation::Loading;
use crate::github::GitHubService;

/// Height of the content: the same for every part, so the dialog does not
/// jump.
pub(super) const HEIGHT: f32 = 460.0;

/// The state of a part.
pub(super) struct State<D, Q = ()> {
    pub(super) github: GitHubService,
    pub(super) project: String,
    /// Which part of the data is read.
    pub(super) query: Q,
    pub(super) data: Loading<D>,
    pub(super) confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    pub(super) busy: bool,
    pub(super) error: Option<AppError>,
    /// Gets the focus once a change is done: the button pressed may be
    /// disabled or gone, and the keys lost with it.
    pub(super) home: FocusHandle,
}

impl<D, Q: Default> State<D, Q> {
    pub(super) fn new(github: GitHubService, project: String, home: FocusHandle) -> Self {
        Self {
            github,
            project,
            query: Q::default(),
            data: Loading::Idle,
            confirm: None,
            busy: false,
            error: None,
            home,
        }
    }

    /// The data, once read.
    pub(super) const fn ready(&self) -> Option<&D> {
        match &self.data {
            Loading::Ready(data) => Some(data),
            _ => None,
        }
    }
}

/// A part of the administration.
pub(super) trait Section: Render + Sized + 'static {
    /// What it shows.
    type Data: Send + 'static;
    /// What it changes.
    type Change: Send + 'static;
    /// Which part of the data is read; nothing when it is read whole.
    type Query: Clone + Default + PartialEq + Send + Sync + 'static;

    fn state(&self) -> &State<Self::Data, Self::Query>;
    fn state_mut(&mut self) -> &mut State<Self::Data, Self::Query>;
    fn read(github: &GitHubService, project: &str, query: &Self::Query) -> Result<Self::Data, AppError>;
    fn apply(github: &GitHubService, project: &str, change: Self::Change) -> Result<(), AppError>;
    /// The data was just read.
    fn arrived(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    /// A change was just done: its form can be emptied.
    fn done(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    /// A change was just refused.
    fn failed(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// Reads the data; what is shown stays until then.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state_mut();
        let first = state.ready().is_none();
        if first {
            state.data = Loading::Busy;
        }
        let (github, project) = (state.github.clone(), state.project.clone());
        let query = state.query.clone();
        let asked = query.clone();
        crate::views::instant::github_in(
            self,
            &github,
            first,
            window,
            cx,
            move |github| Self::read(github, &project, &query),
            move |this, result, window, cx| {
                // Something else was asked since.
                if this.state().query != asked {
                    return;
                }
                match result {
                    Ok(data) => {
                        this.state_mut().data = Loading::Ready(data);
                        this.arrived(window, cx);
                    }
                    Err(e) => this.state_mut().data = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Sends a change, says `done`, then reads the data again.
    fn send(&mut self, change: Self::Change, done: Msg, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state_mut();
        if state.busy {
            return;
        }
        state.busy = true;
        state.error = None;
        let (github, project) = (state.github.clone(), state.project.clone());
        let task = cx.background_spawn(async move { Self::apply(&github, &project, change) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let state = this.state_mut();
                state.busy = false;
                let home = state.home.clone();
                window.focus(&home, cx);
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        this.done(window, cx);
                        this.load(window, cx);
                    }
                    Err(e) => {
                        this.state_mut().error = Some(e);
                        this.failed(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks before sending a change.
    fn ask(
        &mut self,
        spec: Confirmation,
        change: Self::Change,
        done: Msg,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state().confirm.is_some() || self.state().busy {
            return;
        }
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut change = Some((change, done));
        let answered = cx.subscribe_in(
            &confirm,
            window,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, window, cx| {
                this.state_mut().confirm = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some((change, done)) = change.take()
                {
                    this.send(change, done, window, cx);
                }
                cx.notify();
            },
        );
        self.state_mut().confirm = Some((confirm, answered));
        cx.notify();
    }

    /// What is shown while there is no data: it is coming, or why it is not.
    fn waiting(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.state().data {
            Loading::Failed(e) => ErrorState::new("github-admin-part-error", e)
                .on_retry(cx.listener(|this, _, window, cx| this.load(window, cx)))
                .into_any_element(),
            _ => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
        }
    }

    /// A page of the window: `content` once the data is read, in a scrolled
    /// area that fills it, then the confirmation.
    fn whole(&self, id: &'static str, content: Option<AnyElement>, cx: &mut Context<Self>) -> Div {
        let content = content.unwrap_or_else(|| self.waiting(cx));
        let confirm = self.state().confirm.as_ref().map(|(c, _)| c.clone());
        let body = div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .child(content)
            .scrollbar();
        div().size_full().min_h_0().child(body).children(confirm)
    }

    /// The part: `content` once the data is read, in a scrolled area of the
    /// common height, then the error and the confirmation.
    fn frame(&self, id: &'static str, content: Option<AnyElement>, cx: &mut Context<Self>) -> Div {
        let state = self.state();
        let theme = cx.global::<Theme>().clone();
        let content = content.unwrap_or_else(|| self.waiting(cx));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .id(id)
                    .h(px(HEIGHT))
                    .overflow_y_scroll()
                    // Room for the scroll bar.
                    .pr(px(14.0))
                    .child(content)
                    .scrollbar(),
            )
            .children(state.error.as_ref().map(|e| error_line(e, &theme, cx)));
        // Apart: what floats takes no room below the content.
        div()
            .child(body)
            .children(state.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}

/// Why GitHub refused.
pub(super) fn error_line(e: &AppError, theme: &Theme, cx: &App) -> Div {
    div()
        .text_size(text_px(text::SM.size))
        .text_color(theme.palette.danger)
        .child(t(&Msg::error(e), cx))
}

/// What prevents the changes.
pub(super) fn notice(m: &Msg, theme: &Theme, cx: &App) -> Div {
    div()
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(radius::MD))
        .bg(theme.palette.surface)
        .text_size(text_px(text::SM.size))
        .text_color(theme.palette.text_muted)
        .child(t(m, cx))
}

/// A titled list of lines, or what to say when it is empty.
pub(super) fn group(title: &Msg, empty: &Msg, lines: Vec<AnyElement>, theme: &Theme, cx: &App) -> Div {
    let p = theme.palette;
    let last = lines.len().saturating_sub(1);
    let body = if lines.is_empty() {
        div()
            .text_size(text_px(text::SM.size))
            .text_color(p.text_faint)
            .child(t(empty, cx))
    } else {
        div()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(p.border)
            .children(lines.into_iter().enumerate().map(|(i, line)| {
                let row = div().child(line);
                if i == last {
                    row
                } else {
                    row.border_b_1().border_color(p.border)
                }
            }))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .text_size(text_px(text::SM.size))
                .text_color(p.text_muted)
                .child(t(title, cx)),
        )
        .child(body)
}

/// A line of a group: a name, something about it if any, then its buttons.
pub(super) fn line(name: impl Into<SharedString>, about: Option<AnyElement>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(44.0))
        .px(px(12.0))
        .py(px(6.0))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.0))
                .text_size(text_px(text::SM.size))
                .child(div().truncate().child(name.into()))
                .children(about.map(|about| {
                    div()
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(about)
                })),
        )
}

/// The account does not administer the repository.
pub(super) fn read_only(theme: &Theme, cx: &App) -> Div {
    notice(&msg!("github-admin-notAdmin"), theme, cx)
}
