//! The gists of the account: its own or those it starred on the left, the
//! one chosen on the right with its files. A gist is written in place of
//! what is shown, cloned, or kept as snippets.

mod form;

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{ACCOUNT_CHANGED, Gist, GistFile};
use nexora_i18n::{Msg, format, msg};
use nexora_snippets::{Draft, language::known};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::form::{GistForm, Written};
use super::conversation::Loading;
use super::stars::CloneUrl;
use crate::github::{GistList, GitHubService};
use crate::snippets::Snippets;

/// Width of the list.
const LIST_WIDTH: f32 = 340.0;
/// Lines shown of a file at most; it is always copied whole.
const MAX_LINES: usize = 400;

/// The end of a file name, which tells its language.
fn extension(name: &str) -> &str {
    name.rsplit_once('.').map_or("", |(_, end)| end)
}

/// What a confirmation is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Delete,
    /// Leave the form without saving.
    Leave,
}

/// The gists.
pub struct GistsView {
    github: GitHubService,
    snippets: Snippets,
    list: Loading<GistList>,
    starred: bool,
    search: Entity<SearchInput>,
    filter: String,
    chosen: Option<String>,
    /// The gist chosen, and whether it is starred.
    detail: Loading<(Gist, bool)>,
    codes: Vec<Entity<CodeBlock>>,
    form: Option<(Entity<GistForm>, Subscription)>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    detail_reading: u64,
    busy: bool,
    _search: Subscription,
}

impl std::fmt::Debug for GistsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GistsView").finish_non_exhaustive()
    }
}

impl EventEmitter<CloneUrl> for GistsView {}

impl GistsView {
    /// The view, read when first shown.
    pub fn new(
        github: GitHubService,
        snippets: Snippets,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.list = Loading::Idle;
            this.detail = Loading::Idle;
            this.chosen = None;
            this.form = None;
            this.confirm = None;
            this.reading += 1;
            this.detail_reading += 1;
            cx.notify();
        });
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("github-gists-filter"),
                msg!("github-gists-filter"),
                window,
                cx,
            )
        });
        let typed = cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
            this.filter = e.0.trim().to_lowercase();
            cx.notify();
        });
        Self {
            github,
            snippets,
            list: Loading::Idle,
            starred: false,
            search,
            filter: String::new(),
            chosen: None,
            detail: Loading::Idle,
            codes: Vec::new(),
            form: None,
            confirm: None,
            reading: 0,
            detail_reading: 0,
            busy: false,
            _search: typed,
        }
    }

    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.list, Loading::Ready(_)) {
            self.list = Loading::Busy;
        }
        self.reading += 1;
        let (reading, github, starred) = (self.reading, self.github.clone(), self.starred);
        let task = cx.background_spawn(async move { github.gists(starred, force) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.reading == reading {
                    this.list = match result {
                        Ok(list) => Loading::Ready(list),
                        Err(e) => Loading::Failed(e),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows a gist of the list; what is being written is not lost without
    /// asking.
    fn pick(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.as_ref().is_some_and(|(f, _)| f.read(cx).dirty(cx)) {
            self.ask(Asked::Leave, window, cx);
            return;
        }
        self.form = None;
        self.open(id, cx);
    }

    fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.chosen = Some(id.clone());
        self.detail = Loading::Busy;
        self.detail_reading += 1;
        let (reading, github) = (self.detail_reading, self.github.clone());
        let task = cx.background_spawn(async move { github.gist(&id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.detail_reading != reading {
                    return;
                }
                match result {
                    Ok((gist, starred)) => this.show(gist, starred, cx),
                    Err(e) => this.detail = Loading::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, gist: Gist, starred: bool, cx: &mut Context<Self>) {
        self.codes = gist
            .files()
            .map(|f| {
                let code = f.content.as_deref().unwrap_or_default();
                let shown = if code.lines().count() > MAX_LINES {
                    code.lines().take(MAX_LINES).collect::<Vec<_>>().join("\n")
                } else {
                    code.to_string()
                };
                let language = extension(&f.filename).to_string();
                cx.new(|cx| CodeBlock::new(shown, language, cx).no_copy())
            })
            .collect();
        self.detail = Loading::Ready((gist, starred));
    }

    /// The gist shown, once read.
    const fn shown(&self) -> Option<&(Gist, bool)> {
        match &self.detail {
            Loading::Ready(gist) => Some(gist),
            _ => None,
        }
    }

    fn write(&mut self, was: Option<Gist>, window: &mut Window, cx: &mut Context<Self>) {
        let github = self.github.clone();
        let form = cx.new(|cx| GistForm::new(github, was, window, cx));
        let done = cx.subscribe_in(
            &form,
            window,
            |this: &mut Self, form, written: &Written, window, cx| {
                match &written.0 {
                    Some(gist) => {
                        this.form = None;
                        // GitHub gives the text of the files back.
                        this.open(gist.id.clone(), cx);
                        this.load(true, cx);
                    }
                    None if form.read(cx).dirty(cx) => this.ask(Asked::Leave, window, cx),
                    None => this.form = None,
                }
                cx.notify();
            },
        );
        self.form = Some((form, done));
        cx.notify();
    }

    fn ask(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = match asked {
            Asked::Delete => Confirmation::new(
                msg!("github-gists-deleteTitle"),
                msg!("github-integration-deleteAction"),
            ),
            Asked::Leave => {
                Confirmation::new(msg!("github-gists-leaveTitle"), msg!("github-gists-leaveAction"))
            }
        };
        spec.consequences = vec![match asked {
            Asked::Delete => msg!("github-gists-deleteWhat").into(),
            Asked::Leave => msg!("github-gists-leaveWhat").into(),
        }];
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe(
            &confirm,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match asked {
                        Asked::Delete => this.delete(cx),
                        Asked::Leave => this.form = None,
                    }
                }
                cx.notify();
            },
        );
        self.confirm = Some((confirm, answered));
        cx.notify();
    }

    /// Sends a change in the background, then does `after` with the view.
    fn send(
        &mut self,
        work: impl FnOnce(&GitHubService) -> Result<(), AppError> + Send + 'static,
        after: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        let github = self.github.clone();
        let task = cx.background_spawn(async move { work(&github) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => after(this, cx),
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

    fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.shown().map(|(g, _)| g.id.clone()) else {
            return;
        };
        self.send(
            move |github| github.delete_gist(&id),
            |this, cx| {
                this.chosen = None;
                this.detail = Loading::Idle;
                Toasts::success(msg!("github-gists-deleted"), ToastOptions::default(), cx);
                this.load(true, cx);
            },
            cx,
        );
    }

    fn star(&mut self, cx: &mut Context<Self>) {
        let Some((id, on)) = self.shown().map(|(g, starred)| (g.id.clone(), !starred)) else {
            return;
        };
        let sent = id.clone();
        self.send(
            move |github| github.star_gist(&sent, on),
            move |this, cx| {
                if let Loading::Ready((gist, starred)) = &mut this.detail
                    && gist.id == id
                {
                    *starred = on;
                }
                if this.starred {
                    this.load(true, cx);
                }
            },
            cx,
        );
    }

    /// Keeps each file of the gist as a snippet.
    fn keep(&self, cx: &mut Context<Self>) {
        let Some((gist, _)) = self.shown() else { return };
        let count = gist.files().count();
        let drafts: Vec<Draft> = gist
            .files()
            .map(|f| Draft {
                title: f.filename.clone(),
                language: known(f.language.as_deref().unwrap_or_default())
                    .or_else(|| known(extension(&f.filename)))
                    .unwrap_or_default()
                    .to_string(),
                description: gist.description.clone().unwrap_or_default(),
                code: f.content.clone().unwrap_or_default(),
                ..Draft::default()
            })
            .collect();
        let snippets = self.snippets.clone();
        let task = cx.background_spawn(async move {
            drafts
                .iter()
                .try_for_each(|draft| snippets.put(None, draft).map(drop))
        });
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    let done = msg!("github-gists-kept", count = count);
                    Toasts::success(done, ToastOptions::default(), cx);
                }
                Err(e) => {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            });
        })
        .detach();
    }

    fn row(&self, i: usize, gist: &Gist, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let id = gist.id.clone();
        let picked = self.chosen.as_ref() == Some(&gist.id);
        let count = gist.files().count();
        div()
            .id(("github-gist", i))
            .accessible(Role::ListItem, gist.title().to_string())
            .aria_selected(picked)
            .tab_index(0)
            .focus_visible(|s| s.bg(p.surface_hover))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(2.0))
            .px(px(12.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .when(picked, |d| d.bg(p.surface_hover))
            .hover(|s| s.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, window, cx| this.pick(id.clone(), window, cx)))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(gist.title().replace('\n', " ")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(visibility(gist))
                    .child(t(&msg!("github-gists-files", count = count), cx))
                    .child("·")
                    .child(RelativeTime::new(("github-gist-at", i), gist.updated_millis())),
            )
            .into_any_element()
    }

    fn rows(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let list = match &self.list {
            Loading::Idle | Loading::Busy => {
                return div().p(px(16.0)).child(Spinner::new()).into_any_element();
            }
            Loading::Failed(e) => {
                return ErrorState::new("github-gists-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| this.load(true, cx)))
                    .into_any_element();
            }
            Loading::Ready(list) => list,
        };
        let rows: Vec<AnyElement> = list
            .gists
            .iter()
            .filter(|g| {
                let names = g.files().map(|f| f.filename.as_str());
                names
                    .chain([g.title()])
                    .any(|text| text.to_lowercase().contains(&self.filter))
            })
            .enumerate()
            .map(|(i, g)| self.row(i, g, theme, cx))
            .collect();
        if rows.is_empty() {
            let why = if !self.filter.is_empty() {
                msg!("github-gists-noMatch")
            } else if self.starred {
                msg!("github-gists-noneStarred")
            } else {
                msg!("github-gists-none")
            };
            return div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::FileCode2, why))
                .into_any_element();
        }
        div()
            .id("github-gists-list")
            .accessible(Role::List, t(&msg!("github-page-gists"), cx))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(rows)
            .scrollbar()
            .into_any_element()
    }

    fn side(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let p = theme.palette;
        let this = cx.entity().downgrade();
        let which = SegmentedControl::new(
            "github-gists-which",
            msg!("github-page-gists"),
            vec![
                Choice::new("mine", msg!("github-gists-mine")),
                Choice::new("starred", msg!("github-gists-starred")),
            ],
            if self.starred { "starred" } else { "mine" },
        )
        .fill()
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.starred = value.as_ref() == "starred";
                this.list = Loading::Idle;
                cx.notify();
            });
        });
        let can_write = !matches!(&self.list, Loading::Ready(l) if !l.can_write);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST_WIDTH))
            .min_h_0()
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(div().flex_1().child(which))
                            .child(
                                IconButton::new("github-gist-new", IconName::Plus, msg!("github-gists-new"))
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .disabled(self.form.is_some() || !can_write)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.write(None, window, cx)),
                                    ),
                            )
                            .child(
                                IconButton::new(
                                    "github-gists-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(self.search.clone())
                    .when(!can_write, |d| {
                        d.child(
                            div()
                                .text_size(text_px(text::XS.size))
                                .text_color(p.text_muted)
                                .child(t(&msg!("github-gists-scope"), cx)),
                        )
                    }),
            )
            .child(self.rows(theme, cx))
    }

    fn actions(&self, gist: &Gist, starred: bool, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let mine = matches!(&self.list, Loading::Ready(l)
            if gist.owner.as_ref().is_some_and(|o| o.login == l.me));
        let button = |id: &'static str, icon: IconName, label: Msg| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(self.busy)
        };
        let (page, link, clone) = (
            gist.html_url.clone(),
            gist.html_url.clone(),
            gist.git_pull_url.clone(),
        );
        let changed = gist.clone();
        let star = button(
            "github-gist-star",
            IconName::Star,
            if starred {
                msg!("github-star-remove")
            } else {
                msg!("github-gists-star")
            },
        );
        let star = if starred {
            star.color(theme.palette.warning.into())
        } else {
            star
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .child(
                star.pressed(starred)
                    .on_click(cx.listener(|this, _, _, cx| this.star(cx))),
            )
            .child(
                button("github-gist-link", IconName::Link, msg!("github-gists-copyLink")).on_click(
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                        Toasts::success(msg!("github-gists-linkCopied"), ToastOptions::default(), cx);
                    },
                ),
            )
            .child(
                button(
                    "github-gist-open",
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .on_click(move |_, _, cx| super::external::open(&page, cx)),
            )
            .child(
                button(
                    "github-gist-clone",
                    IconName::FolderPlus,
                    msg!("github-page-clone"),
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CloneUrl(clone.clone())))),
            )
            .child(
                button("github-gist-keep", IconName::Braces, msg!("github-gists-keep"))
                    .disabled(self.busy || !gist.whole())
                    .on_click(cx.listener(|this, _, _, cx| this.keep(cx))),
            )
            .when(mine, |d| {
                d.child(
                    button(
                        "github-gist-delete",
                        IconName::Trash2,
                        msg!("github-gists-delete"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.ask(Asked::Delete, window, cx))),
                )
                .child(
                    Button::new("github-gist-edit", msg!("github-gists-editAction"))
                        .icon(IconName::Pencil)
                        .size(ButtonSize::Sm)
                        .disabled(self.busy || !gist.whole())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.write(Some(changed.clone()), window, cx);
                        })),
                )
            })
    }

    fn file(&self, i: usize, file: &GistFile, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let content = file.content.clone().unwrap_or_default();
        let hidden = content.lines().count().saturating_sub(MAX_LINES);
        let note = |m: Msg, cx: &gpui::App| {
            div()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(t(&m, cx))
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(file.filename.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(format::bytes(file.size, language(cx))),
                    )
                    .child(
                        IconButton::new(
                            ("github-gist-copy", i),
                            IconName::Copy,
                            msg!("github-gists-copy", name = file.filename.clone()),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .disabled(file.truncated)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(content.clone()));
                            Toasts::success(msg!("github-gists-copied"), ToastOptions::default(), cx);
                        }),
                    ),
            )
            .children(self.codes.get(i).cloned())
            .when(hidden > 0, |d| {
                d.child(note(msg!("snippets-moreLines", count = hidden), cx))
            })
            .when(file.truncated, |d| {
                d.child(note(msg!("github-gists-truncated"), cx))
            })
            .into_any_element()
    }

    fn main(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if let Some((form, _)) = &self.form {
            return form.clone().into_any_element();
        }
        let (gist, starred) = match &self.detail {
            Loading::Idle => {
                return div()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(EmptyState::new(IconName::FileCode2, msg!("github-gists-pick")))
                    .into_any_element();
            }
            Loading::Busy => return div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loading::Failed(e) => {
                return ErrorState::new("github-gist-error", e)
                    .on_retry(cx.listener(|this, _, _, cx| {
                        if let Some(id) = this.chosen.clone() {
                            this.open(id, cx);
                        }
                    }))
                    .into_any_element();
            }
            Loading::Ready((gist, starred)) => (gist, *starred),
        };
        let files: Vec<AnyElement> = gist
            .files()
            .enumerate()
            .map(|(i, f)| self.file(i, f, theme, cx))
            .collect();
        let owner = gist.owner.as_ref().map_or_default(|o| o.login.clone());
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
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(gist.title().replace('\n', " ")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(text_px(text::XS.size))
                                    .text_color(theme.palette.text_muted)
                                    .child(visibility(gist))
                                    .child(owner)
                                    .child("·")
                                    .child(RelativeTime::new("github-gist-shown-at", gist.updated_millis())),
                            ),
                    )
                    .child(self.actions(gist, starred, theme, cx)),
            )
            .child(
                div()
                    // Each gist is read from its start.
                    .id(gpui::SharedString::from(format!("github-gist-{}", gist.id)))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(20.0))
                    .p(px(16.0))
                    .overflow_y_scroll()
                    .children(files)
                    .scrollbar(),
            )
            .into_any_element()
    }
}

/// Who sees a gist.
fn visibility(gist: &Gist) -> Badge {
    if gist.public {
        Badge::new(msg!("github-gists-public")).tone(Tone::Success)
    } else {
        Badge::new(msg!("github-gists-secret")).tone(Tone::Neutral)
    }
}

impl Render for GistsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.list, Loading::Idle) {
            self.load(false, cx);
        }
        let theme = cx.global::<Theme>().clone();
        let root = div().flex().size_full().min_h_0().min_w_0();
        if let Loading::Failed(e) = &self.list
            && e.code() == ErrorCode::GitHubNotConnected
        {
            return root.items_center().justify_center().child(
                EmptyState::new(IconName::FileCode2, msg!("github-inbox-connect"))
                    .description(msg!("github-gists-connectHint")),
            );
        }
        root.child(self.side(&theme, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.main(&theme, cx)),
            )
            .children(self.confirm.as_ref().map(|(c, _)| c.clone()))
    }
}
