//! The releases of the current repository: the list on the left, the
//! release chosen on the right with its notes and its files. Making,
//! changing and deleting a release, and its files, go through a form or a
//! confirmation.

use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, Release};
use nexora_i18n::{Msg, format, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::markdown::Markdown;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use self::form::{ReleaseDialog, ReleaseSaved};
use super::conversation::{Loading, markdown};
use super::live::Live;
use crate::github::GitHubService;

pub mod form;

/// A release was chosen in the list.
#[derive(Clone, Debug)]
pub struct ReleaseSelected(pub Release);

/// A new release is asked for.
#[derive(Clone, Copy, Debug)]
pub struct NewReleaseRequested;

/// A release changed on GitHub.
#[derive(Clone, Copy, Debug)]
pub struct ReleaseChanged;

/// The badges of a release; `latest`: the latest published one.
fn badges(release: &Release, latest: bool) -> Vec<Badge> {
    let mut out = Vec::new();
    if release.draft {
        out.push(Badge::new(msg!("github-releases-draft")).tone(Tone::Neutral));
    }
    if release.prerelease {
        out.push(Badge::new(msg!("github-releases-prerelease")).tone(Tone::Warning));
    }
    if latest {
        out.push(Badge::new(msg!("github-releases-latest")).tone(Tone::Success));
    }
    out
}

/// The identifier of the latest published release: neither a draft nor a
/// pre-release.
fn latest_of(list: &[Release]) -> Option<u64> {
    list.iter()
        .filter(|r| !r.draft && !r.prerelease)
        .max_by_key(|r| r.at())
        .map(|r| r.id)
}

/// The list of releases.
pub struct ReleaseList {
    github: GitHubService,
    project: String,
    releases: Loading<Vec<Release>>,
    reading: u64,
    next: Option<gpui::Task<()>>,
    selected: Option<u64>,
}

impl std::fmt::Debug for ReleaseList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReleaseList")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ReleaseSelected> for ReleaseList {}

impl Live for ReleaseList {
    fn next(&mut self) -> &mut Option<gpui::Task<()>> {
        &mut self.next
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        self.load(true, cx);
    }
}

impl EventEmitter<NewReleaseRequested> for ReleaseList {}

impl ReleaseList {
    /// The releases of `project`, read when first shown.
    pub fn new(github: GitHubService, project: String, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.releases = Loading::Idle;
            cx.notify();
        });
        Self {
            github,
            project,
            releases: Loading::Idle,
            reading: 0,
            next: None,
            selected: None,
        }
    }

    /// Reads the releases again (`force`: past the cache).
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.releases, Loading::Ready(_)) {
            self.releases = Loading::Busy;
        }
        self.reading += 1;
        let reading = self.reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.releases, Loading::Ready(_)),
            cx,
            move |github| github.releases(&project, force),
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                if let Ok(list) = &result
                    && let Some(id) = this.selected
                {
                    // The release shown follows what GitHub says of it.
                    if let Some(r) = list.iter().find(|r| r.id == id) {
                        cx.emit(ReleaseSelected(r.clone()));
                    }
                }
                this.releases = match result {
                    Ok(list) => Loading::Ready(list),
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Shows the release `id`, in a list read again.
    pub fn open(&mut self, id: u64, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.load(true, cx);
    }

    fn row(
        &self,
        release: &Release,
        latest: bool,
        i: usize,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picked = release.clone();
        let id = release.id;
        div()
            .id(("github-release", i))
            .accessible(Role::ListItem, release.title().to_string())
            .aria_selected(self.selected == Some(id))
            .tab_index(0)
            .focus_visible(|s| s.bg(theme.palette.surface_hover))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(self.selected == Some(id), |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .cursor_pointer()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        Icon::new(IconName::Tag)
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(release.title().to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_muted)
                    .child(release.tag_name.clone())
                    .child(RelativeTime::new(("github-release-at", i), release.at()))
                    .children(badges(release, latest)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.selected = Some(id);
                cx.emit(ReleaseSelected(picked.clone()));
                cx.notify();
            }))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match &self.releases {
            Loading::Idle | Loading::Busy => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => ErrorState::new("github-releases-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                .into_any_element(),
            Loading::Ready(list) if list.is_empty() => div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::Tag, msg!("github-releases-empty")))
                .into_any_element(),
            Loading::Ready(list) => {
                let latest = latest_of(list);
                let rows: Vec<AnyElement> = list
                    .iter()
                    .enumerate()
                    .map(|(i, r)| self.row(r, latest == Some(r.id), i, theme, cx))
                    .collect();
                div()
                    .id("github-releases-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .scrollbar()
                    .into_any_element()
            }
        }
    }
}

impl Render for ReleaseList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.releases, Loading::Idle) {
            self.load(false, cx);
        }
        self.keep_fresh(window, cx);
        let theme = cx.global::<Theme>().clone();
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div().flex_1().child(
                            Button::new("github-releases-new", msg!("github-releases-new"))
                                .icon(IconName::Plus)
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(NewReleaseRequested))),
                        ),
                    )
                    .child(
                        IconButton::new(
                            "github-releases-refresh",
                            IconName::RefreshCw,
                            msg!("github-pulls-refresh"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                    ),
            )
            .child(body)
    }
}

/// What is sent to GitHub from the release shown.
enum Action {
    Delete(u64),
    DeleteAsset(u64),
    Upload(u64, std::path::PathBuf),
}

/// The release chosen.
pub struct ReleaseView {
    github: GitHubService,
    project: String,
    release: Option<Release>,
    notes: Option<Entity<Markdown>>,
    sending: bool,
    dialog: Option<(AnyView, Subscription)>,
}

impl std::fmt::Debug for ReleaseView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReleaseView")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<ReleaseChanged> for ReleaseView {}

impl ReleaseView {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.release = None;
            this.notes = None;
            cx.notify();
        });
        Self {
            github,
            project,
            release: None,
            notes: None,
            sending: false,
            dialog: None,
        }
    }

    /// Shows `release`.
    pub fn show(&mut self, release: Release, cx: &mut Context<Self>) {
        let same = self.release.as_ref().is_some_and(|r| r.body == release.body);
        if !same {
            self.notes = markdown(release.body.as_deref().unwrap_or_default(), cx);
        }
        self.release = Some(release);
        cx.notify();
    }

    /// Opens the form of a new release.
    pub fn open_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_form(None, window, cx);
    }

    fn open_form(&mut self, release: Option<&Release>, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| ReleaseDialog::new(github, project, release, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, saved: &ReleaseSaved, cx| {
            this.dialog = None;
            if let Some(release) = saved.0.clone() {
                Toasts::success(
                    msg!("github-releases-saved", tag = release.tag_name.clone()),
                    ToastOptions::default(),
                    cx,
                );
                this.show(release, cx);
                cx.emit(ReleaseChanged);
            }
            cx.notify();
        });
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    fn ask(
        &mut self,
        title: Msg,
        confirm: Msg,
        what: Msg,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let mut spec = Confirmation::new(title, confirm);
        spec.consequences = vec![what.into()];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let mut action = Some(action);
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(action) = action.take()
                {
                    this.send(action, cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog.into(), done));
        cx.notify();
    }

    fn pick_file(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.release.as_ref().map(|r| r.id) else {
            return;
        };
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| this.send(Action::Upload(id, path), cx));
        })
        .detach();
    }

    fn send(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(release) = self.release.clone() else {
            return;
        };
        self.sending = true;
        let (github, project) = (self.github.clone(), self.project.clone());
        let done = match &action {
            Action::Delete(_) => msg!("github-releases-deleted", tag = release.tag_name.clone()),
            Action::DeleteAsset(_) => msg!("github-releases-assetDeleted"),
            Action::Upload(_, path) => msg!(
                "github-releases-uploaded",
                name = path
                    .file_name()
                    .map_or_default(|n| n.to_string_lossy().into_owned())
            ),
        };
        let deleted = matches!(action, Action::Delete(_));
        let task = cx.background_spawn(async move {
            match action {
                Action::Delete(id) => github.delete_release(&project, id),
                Action::DeleteAsset(id) => github.delete_asset(&project, id),
                Action::Upload(id, path) => github.upload_asset(&project, id, &path).map(drop),
            }
        });
        cx.spawn(async move |this, cx| {
            let result: Result<(), AppError> = task.await;
            let _ = this.update(cx, |this, cx| {
                this.sending = false;
                match result {
                    Ok(()) => {
                        Toasts::success(done, ToastOptions::default(), cx);
                        if deleted {
                            this.release = None;
                            this.notes = None;
                        }
                        cx.emit(ReleaseChanged);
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

    #[allow(clippy::too_many_lines, reason = "the header, the notes, then the files")]
    fn release(&self, release: &Release, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let url = release.html_url.clone();
        let (id, tag) = (release.id, release.tag_name.clone());
        let edit = release.clone();
        let header = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(16.0))
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::LG.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(release.title().to_string()),
                    )
                    .child(
                        Button::new("github-release-edit", msg!("github-releases-edit"))
                            .icon(IconName::Pencil)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_form(Some(&edit), window, cx);
                            })),
                    )
                    .child(
                        Button::new("github-release-delete", msg!("github-releases-delete"))
                            .icon(IconName::Trash2)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(self.sending)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask(
                                    msg!("github-releases-deleteTitle", tag = tag.clone()),
                                    msg!("github-releases-delete"),
                                    msg!("github-releases-deleteWhat"),
                                    Action::Delete(id),
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .when(!url.is_empty(), |d| {
                        d.child(
                            IconButton::new(
                                "github-release-web",
                                IconName::ExternalLink,
                                msg!("github-pulls-openOnGitHub"),
                            )
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .on_click(move |_, _, cx| super::external::open(&url, cx)),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(p.text_muted)
                    .child(t(
                        &msg!(
                            "github-releases-by",
                            tag = release.tag_name.clone(),
                            author = release.author.login.clone()
                        ),
                        cx,
                    ))
                    .child(RelativeTime::new("github-release-when", release.at()))
                    .children(badges(release, false)),
            );
        let notes = match &self.notes {
            Some(notes) => notes.clone().into_any_element(),
            None => div()
                .text_color(p.text_muted)
                .child(t(&msg!("github-releases-noNotes"), cx))
                .into_any_element(),
        };
        let assets = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(t(
                        &msg!(
                            "github-releases-assets",
                            count = i64::try_from(release.assets.len()).unwrap_or(0)
                        ),
                        cx,
                    )))
                    .child(
                        Button::new("github-release-upload", msg!("github-releases-upload"))
                            .icon(IconName::Upload)
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .disabled(self.sending)
                            .on_click(cx.listener(|this, _, _, cx| this.pick_file(cx))),
                    ),
            )
            .when(self.sending, |d| d.child(Spinner::new()))
            .children(release.assets.iter().enumerate().map(|(i, a)| {
                let url = a.browser_download_url.clone();
                let (asset, name) = (a.id, a.name.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .py(px(4.0))
                    .border_b_1()
                    .border_color(p.border)
                    .text_size(text_px(text::SM.size))
                    .child(Icon::new(IconName::File).size(IconSize::Sm).color(p.text_muted))
                    .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
                    .child(
                        div()
                            .text_color(p.text_muted)
                            .child(format::bytes(a.size, language(cx))),
                    )
                    .child(div().text_color(p.text_faint).child(t(
                        &msg!(
                            "github-releases-downloads",
                            count = i64::try_from(a.download_count).unwrap_or(0)
                        ),
                        cx,
                    )))
                    .child(
                        IconButton::new(
                            ("github-asset-download", i),
                            IconName::CloudDownload,
                            msg!("github-releases-download"),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| super::external::open(&url, cx)),
                    )
                    .child(
                        IconButton::new(
                            ("github-asset-delete", i),
                            IconName::Trash2,
                            msg!("github-releases-assetDelete"),
                        )
                        .size(ButtonSize::Xs)
                        .variant(ButtonVariant::Ghost)
                        .disabled(self.sending)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.ask(
                                msg!("github-releases-assetDeleteTitle", name = name.clone()),
                                msg!("github-releases-assetDelete"),
                                msg!("github-releases-assetDeleteWhat"),
                                Action::DeleteAsset(asset),
                                window,
                                cx,
                            );
                        })),
                    )
            }));
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(header)
            .child(
                div()
                    .id("github-release-body")
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .p(px(16.0))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(notes)
                    .child(assets)
                    .scrollbar(),
            )
            .into_any_element()
    }
}

impl Render for ReleaseView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = match self.release.clone() {
            Some(release) => self.release(&release, &theme, cx),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::Tag, msg!("github-releases-pick")))
                .into_any_element(),
        };
        div()
            .size_full()
            .min_h_0()
            .child(body)
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_release_is_neither_a_draft_nor_a_prerelease() {
        let r = |id: u64, at: &str, draft: bool, pre: bool| Release {
            id,
            published_at: Some(at.into()),
            draft,
            prerelease: pre,
            ..Release::default()
        };
        let list = [
            r(1, "2026-01-03T00:00:00Z", true, false),
            r(2, "2026-01-02T00:00:00Z", false, true),
            r(3, "2026-01-01T00:00:00Z", false, false),
        ];
        assert_eq!(latest_of(&list), Some(3));
    }
}
