//! The text searched in the files of the project (`Ctrl+Shift+F`): the
//! search field of the tab looks in the content instead of the names, with
//! case, whole words, expressions and filters on the paths. The lines come
//! as they are found; a new search stops the last one.

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, StyledText, Task, Window, div,
    uniform_list,
};
use nexora_core::{AppError, CancelToken, ErrorCode};
use nexora_files::{FileHits, Query, Searched};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, IconButton, IconName};

use super::FilesView;
use super::state::icon_of;
use crate::views::git::model::split_path;

/// Height of a row of the results.
const ROW: f32 = 24.0;
/// Typing pauses this long before the files are read.
const PAUSE: Duration = Duration::from_millis(250);

/// A row of the results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    File(usize),
    Hit(usize, usize),
}

/// Where a search is.
#[derive(Debug, Default)]
enum Progress {
    #[default]
    Idle,
    Running,
    Done(Searched),
    Failed(AppError),
}

/// The search in the content of the files.
#[allow(clippy::struct_excessive_bools)] // The options of a search.
pub(super) struct ContentSearch {
    /// The search field looks in the content.
    pub(super) on: bool,
    case: bool,
    word: bool,
    regex: bool,
    include: Entity<SearchInput>,
    exclude: Entity<SearchInput>,
    found: Vec<FileHits>,
    rows: Rc<Vec<Row>>,
    progress: Progress,
    cancel: Option<CancelToken>,
    task: Option<Task<()>>,
}

impl ContentSearch {
    pub(super) fn new(window: &mut Window, cx: &mut Context<FilesView>) -> Self {
        let include = cx.new(|cx| {
            SearchInput::new(
                msg!("files-content-include"),
                msg!("files-content-include"),
                window,
                cx,
            )
        });
        let exclude = cx.new(|cx| {
            SearchInput::new(
                msg!("files-content-exclude"),
                msg!("files-content-exclude"),
                window,
                cx,
            )
        });
        for field in [&include, &exclude] {
            cx.subscribe(field, |this: &mut FilesView, _, _: &Changed, cx| {
                this.search_content(cx);
            })
            .detach();
        }
        Self {
            on: false,
            case: false,
            word: false,
            regex: false,
            include,
            exclude,
            found: Vec::new(),
            rows: Rc::default(),
            progress: Progress::Idle,
            cancel: None,
            task: None,
        }
    }

    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        self.task = None;
    }

    fn clear(&mut self) {
        self.stop();
        self.found.clear();
        self.rows = Rc::default();
        self.progress = Progress::Idle;
    }

    fn add(&mut self, file: FileHits) {
        let i = self.found.len();
        let mut rows = Vec::with_capacity(self.rows.len() + file.hits.len() + 1);
        rows.extend(self.rows.iter().copied());
        rows.push(Row::File(i));
        rows.extend((0..file.hits.len()).map(|j| Row::Hit(i, j)));
        self.rows = Rc::new(rows);
        self.found.push(file);
    }
}

impl FilesView {
    /// Searches the content, or the names again.
    pub(super) fn toggle_content(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.content.on = on;
        if on {
            self.results = None;
            window.focus(&self.search.focus_handle(cx), cx);
            self.search_content(cx);
        } else {
            self.content.clear();
            self.look(cx);
        }
        self.refresh(cx);
    }

    /// Searches again, once typing pauses.
    pub(super) fn search_content(&mut self, cx: &mut Context<Self>) {
        if !self.content.on {
            return;
        }
        self.content.clear();
        let text = self.search.read(cx).text(cx).to_string();
        if text.trim().is_empty() {
            cx.notify();
            return;
        }
        let query = Query {
            text,
            regex: self.content.regex,
            case: self.content.case,
            word: self.content.word,
            include: self.content.include.read(cx).text(cx).to_string(),
            exclude: self.content.exclude.read(cx).text(cx).to_string(),
        };
        let cancel = CancelToken::new();
        self.content.cancel = Some(cancel.clone());
        self.content.progress = Progress::Running;
        let (files, project) = (self.files.clone(), self.project.clone());
        self.content.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let (sender, mut received) = futures::channel::mpsc::unbounded();
            let task = cx.background_spawn(async move {
                files.search(&project, &query, &cancel, &mut |file| {
                    let _ = sender.unbounded_send(file);
                })
            });
            while let Some(file) = received.next().await {
                if this
                    .update(cx, |this, cx| {
                        this.content.add(file);
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.content.progress = match result {
                    Ok(searched) => Progress::Done(searched),
                    Err(e) if e.code() == ErrorCode::Cancelled => return,
                    Err(e) => Progress::Failed(e),
                };
                this.content.cancel = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn toggle_option(&mut self, option: fn(&mut ContentSearch) -> &mut bool, cx: &mut Context<Self>) {
        let value = option(&mut self.content);
        *value = !*value;
        self.search_content(cx);
    }

    /// The options of the search, under the field.
    pub(super) fn content_options(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let toggle = |id: &'static str, icon, label: Msg, on: bool| {
            IconButton::new(id, icon, label).size(ButtonSize::Sm).pressed(on)
        };
        let summary = match &self.content.progress {
            Progress::Idle => None,
            Progress::Running => Some(msg!("files-content-searching")),
            Progress::Done(searched) if searched.truncated => Some(msg!(
                "files-content-truncated",
                hits = searched.hits,
                files = searched.files
            )),
            Progress::Done(searched) => Some(msg!(
                "files-content-found",
                hits = searched.hits,
                files = searched.files
            )),
            Progress::Failed(e) => Some(Msg::error(e)),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        toggle(
                            "files-content-case",
                            IconName::CaseSensitive,
                            msg!("files-content-case"),
                            self.content.case,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_option(|c| &mut c.case, cx))),
                    )
                    .child(
                        toggle(
                            "files-content-word",
                            IconName::WholeWord,
                            msg!("files-content-word"),
                            self.content.word,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_option(|c| &mut c.word, cx))),
                    )
                    .child(
                        toggle(
                            "files-content-regex",
                            IconName::Regex,
                            msg!("files-content-regex"),
                            self.content.regex,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_option(|c| &mut c.regex, cx))),
                    )
                    .children(summary.map(|s| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .ml(px(6.0))
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&s, cx))
                    })),
            )
            .child(self.content.include.clone())
            .child(self.content.exclude.clone())
            .into_any_element()
    }

    /// The lines found.
    pub(super) fn content_results(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.content.rows.is_empty() {
            let shown = match &self.content.progress {
                Progress::Running => Spinner::new().into_any_element(),
                Progress::Done(_) => {
                    EmptyState::new(IconName::SearchX, msg!("files-noResult")).into_any_element()
                }
                Progress::Failed(_) => {
                    EmptyState::new(IconName::SearchX, msg!("files-content-wrong")).into_any_element()
                }
                Progress::Idle => EmptyState::new(IconName::Search, msg!("files-content-empty"))
                    .description(msg!("files-content-emptyDescription"))
                    .into_any_element(),
            };
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(shown)
                .into_any_element();
        }
        let rows = self.content.rows.clone();
        uniform_list(
            "files-content-results",
            rows.len(),
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let theme = cx.global::<Theme>().clone();
                range
                    .map(|i| this.content_row(rows[i], i, &theme, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .py(px(4.0))
        .scrollbar()
        .into_any_element()
    }

    fn content_row(&self, row: Row, index: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let base = div()
            .id(("files-content-row", index))
            .flex()
            .items_center()
            .gap(px(6.0))
            .h(px(ROW))
            .px(px(8.0))
            .text_size(text_px(text::SM.size))
            .cursor_pointer()
            .hover(|s| s.bg(theme.palette.surface_hover));
        match row {
            Row::File(i) => {
                let file = &self.content.found[i];
                let (folder, name) = split_path(&file.path);
                let path = file.path.clone();
                base.accessible(Role::ListItem, file.path.clone())
                    .child(nexora_widgets::Icon::new(icon_of(&file.path)).size(nexora_widgets::IconSize::Sm))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(folder.trim_end_matches('/').to_string()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(file.hits.len().to_string()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file(&path, None, window, cx);
                    }))
                    .into_any_element()
            }
            Row::Hit(i, j) => {
                let file = &self.content.found[i];
                let hit = &file.hits[j];
                let (path, at) = (file.path.clone(), (hit.line, hit.column));
                let highlight = HighlightStyle {
                    background_color: Some(theme.palette.warning.alpha(0.35).into()),
                    ..HighlightStyle::default()
                };
                let shown = hit.text.trim_start();
                let cut = hit.text.len() - shown.len();
                let ranges: Vec<_> = hit
                    .ranges
                    .iter()
                    .filter(|r| r.start >= cut)
                    .map(|r| (r.start - cut..r.end - cut, highlight))
                    .collect();
                base.accessible(
                    Role::ListItem,
                    format!("{}:{} {}", file.path, hit.line, hit.text.trim()),
                )
                .pl(px(30.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(36.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(hit.line.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font(nexora_ui::fonts::mono())
                        .child(StyledText::new(shown.to_string()).with_highlights(ranges)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file(&path, Some(at), window, cx);
                }))
                .into_any_element()
            }
        }
    }
}
