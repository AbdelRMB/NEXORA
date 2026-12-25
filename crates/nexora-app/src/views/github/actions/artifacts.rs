//! The artifacts of the run chosen: downloaded where one wants, or deleted.

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::Artifact;
use nexora_i18n::{Msg, format, msg};
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use crate::github::GitHubService;

/// The artifacts of a run; nothing is shown when there is none.
pub struct Artifacts {
    github: GitHubService,
    project: String,
    run: u64,
    list: Vec<Artifact>,
    /// Why the list could not be read.
    error: Option<AppError>,
    /// The artifact downloaded or deleted.
    busy: Option<u64>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
}

impl std::fmt::Debug for Artifacts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Artifacts")
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl Artifacts {
    /// Nothing chosen yet.
    #[must_use]
    pub const fn new(github: GitHubService, project: String) -> Self {
        Self {
            github,
            project,
            run: 0,
            list: Vec::new(),
            error: None,
            busy: None,
            confirm: None,
        }
    }

    /// Shows those of `run`; what is shown of the same run stays until the
    /// answer.
    pub fn show(&mut self, run: u64, force: bool, cx: &mut Context<Self>) {
        if self.run != run {
            self.run = run;
            self.list.clear();
            self.error = None;
            self.confirm = None;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.artifacts(&project, run, force) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.run != run {
                    return;
                }
                match result {
                    Ok(list) => {
                        this.list = list;
                        this.error = None;
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Does `work` in the background, then says `done` or why not.
    fn send(
        &mut self,
        id: u64,
        work: impl FnOnce(&GitHubService, &str) -> Result<(), AppError> + Send + 'static,
        done: Msg,
        cx: &mut Context<Self>,
    ) {
        self.busy = Some(id);
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { work(&github, &project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        this.show(this.run, true, cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Asks where to write the archive, then downloads it.
    fn download(artifact: &Artifact, cx: &mut Context<Self>) {
        let (id, name) = (artifact.id, artifact.name.clone());
        let folder = std::env::var_os("USERPROFILE")
            .map_or_default(|home| std::path::PathBuf::from(home).join("Downloads"));
        let chosen = cx.prompt_for_new_path(&folder, Some(&format!("{name}.zip")));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(target))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let done = msg!("github-code-downloaded", name = name);
                this.send(
                    id,
                    move |github, project| github.download_artifact(project, id, &target),
                    done,
                    cx,
                );
            });
        })
        .detach();
    }

    fn ask_delete(&mut self, artifact: &Artifact, window: &mut Window, cx: &mut Context<Self>) {
        let (id, name) = (artifact.id, artifact.name.clone());
        let mut spec = Confirmation::new(
            msg!("github-artifact-deleteTitle", name = name.clone()),
            msg!("github-integration-deleteAction"),
        );
        spec.consequences = vec![msg!("github-artifact-deleteWhat").into()];
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    let done = msg!("github-artifact-deleted", name = name.clone());
                    this.send(
                        id,
                        move |github, project| github.delete_artifact(project, id),
                        done,
                        cx,
                    );
                }
                cx.notify();
            },
        );
        self.confirm = Some((confirm, answered));
        cx.notify();
    }

    fn row(&self, i: usize, a: &Artifact, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let size = format::bytes(a.size, language(cx));
        let gone = a.expired || a.expires_millis().is_some_and(|at| at < now_millis());
        let about = div()
            .flex()
            .gap(px(4.0))
            .text_size(text_px(text::XS.size))
            .text_color(p.text_muted)
            .child(size)
            .child("·")
            .map(|d| match a.expires_millis() {
                _ if gone => d.child(t(&msg!("github-artifact-expired"), cx)),
                Some(at) => d
                    .child(t(&msg!("github-artifact-expires"), cx))
                    .child(RelativeTime::new(("github-artifact-at", i), at)),
                None => d.child(t(&msg!("github-artifact-kept"), cx)),
            });
        let (saved, deleted) = (a.clone(), a.clone());
        let mine = self.busy == Some(a.id);
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .child(
                Icon::new(IconName::Archive)
                    .size(IconSize::Sm)
                    .color(p.text_muted),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(a.name.clone()))
                    .child(about),
            )
            .child(
                IconButton::new(
                    ("github-artifact-get", i),
                    IconName::Download,
                    msg!("github-artifact-download", name = a.name.clone()),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .loading(mine)
                .disabled(gone || self.busy.is_some())
                .on_click(cx.listener(move |_, _, _, cx| Self::download(&saved, cx))),
            )
            .child(
                IconButton::new(
                    ("github-artifact-delete", i),
                    IconName::Trash2,
                    msg!("github-artifact-delete", name = a.name.clone()),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(self.busy.is_some())
                .on_click(cx.listener(move |this, _, window, cx| this.ask_delete(&deleted, window, cx))),
            )
            .into_any_element()
    }
}

impl Render for Artifacts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        if let Some(e) = &self.error {
            return div()
                .pt(px(8.0))
                .text_size(text_px(text::SM.size))
                .text_color(p.text_muted)
                .child(t(&Msg::error(e), cx));
        }
        if self.list.is_empty() {
            return div();
        }
        let list = self.list.clone();
        let rows: Vec<AnyElement> = list
            .iter()
            .enumerate()
            .map(|(i, a)| self.row(i, a, &theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .pt(px(8.0))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(&msg!("github-artifact-title"), cx)),
            )
            .child(
                div()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(p.border)
                    .children(rows.into_iter().enumerate().map(|(i, row)| {
                        div()
                            .when(i > 0, |d| d.border_t_1().border_color(p.border))
                            .child(row)
                    })),
            )
            .children(self.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}
