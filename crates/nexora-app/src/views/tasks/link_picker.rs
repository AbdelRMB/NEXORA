//! What a task can be linked to: the notes, the issues and pull requests
//! already read, the commits. A dialog with a search.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, Focusable, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, Role, ScrollHandle, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nexora_core::CancelToken;
use nexora_i18n::{Text, msg};
use nexora_tasks::{Link, LinkKind};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::feedback::Spinner;
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Icon, IconName, IconSize};

use crate::commands::rank;
use crate::deep::{self, Deep, Place, Target};
use crate::search::Source;
use crate::startup::Services;

/// Results of each kind.
const FEW: usize = 8;
/// Issues read before those of the project of the task come first.
const SUBJECTS: usize = 500;
/// Wait after a key before searching.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// The dialog closed, with what was chosen.
#[derive(Clone, Debug)]
pub(crate) struct LinkPicked(pub(crate) Option<Link>);

/// Something to link.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice {
    link: Link,
    detail: String,
}

/// The dialog.
pub(crate) struct LinkPicker {
    services: Arc<Services>,
    deep: Deep,
    /// The project of the task: its commits and its issues come first.
    project: Option<String>,
    /// The references already linked.
    linked: Arc<HashSet<String>>,
    input: Entity<SearchInput>,
    found: Vec<Choice>,
    active: usize,
    scroll: ScrollHandle,
    searching: Option<(CancelToken, Task<()>)>,
    answered: bool,
    _changed: Subscription,
}

impl std::fmt::Debug for LinkPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkPicker").finish_non_exhaustive()
    }
}

impl EventEmitter<LinkPicked> for LinkPicker {}

/// The icon of a link.
pub(crate) const fn icon(kind: LinkKind) -> IconName {
    match kind {
        LinkKind::Note => IconName::NotebookPen,
        LinkKind::Commit => IconName::GitCommitHorizontal,
        LinkKind::Issue => IconName::CircleDot,
        LinkKind::Pull => IconName::GitPullRequest,
    }
}

const fn source(kind: LinkKind) -> Source {
    match kind {
        LinkKind::Note => Source::Note,
        LinkKind::Commit => Source::Commit,
        LinkKind::Issue | LinkKind::Pull => Source::GitHub,
    }
}

fn choice(found: deep::Found) -> Option<Choice> {
    let project = found.place.id;
    let (kind, reference, detail) = match found.target {
        Target::Commit(hash) => (LinkKind::Commit, hash, found.detail),
        Target::Issue(_, url) => (
            LinkKind::Issue,
            url,
            format!("{} {}", found.place.title, found.detail),
        ),
        Target::Pull(_, url) => (
            LinkKind::Pull,
            url,
            format!("{} {}", found.place.title, found.detail),
        ),
        _ => return None,
    };
    Some(Choice {
        link: Link {
            kind,
            reference,
            title: found.title,
            project_id: (!project.is_empty()).then_some(project),
        },
        detail,
    })
}

/// What `text` finds, by kind.
fn find(
    services: &Services,
    deep: &Deep,
    project: Option<&str>,
    linked: &HashSet<String>,
    text: &str,
    cancel: &CancelToken,
) -> Vec<Choice> {
    let notes = services.notes.catalogue().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "cannot read the notes");
        crate::notes::Catalogue::default()
    });
    let titles: Vec<String> = notes.notes.iter().map(|n| n.title.clone()).collect();
    let project_of = |id: &Option<String>| {
        let found = notes.projects.iter().find(|(p, _)| Some(p) == id.as_ref());
        found.map_or_else(String::new, |(_, title)| title.clone())
    };
    let new = |c: &Choice| !linked.contains(&c.link.reference);
    let mut all: Vec<Choice> = rank(&titles, text)
        .into_iter()
        .map(|i| &notes.notes[i])
        .map(|n| Choice {
            link: Link {
                kind: LinkKind::Note,
                reference: n.id.clone(),
                title: n.title.clone(),
                project_id: None,
            },
            detail: project_of(&n.project_id),
        })
        .filter(new)
        .take(FEW)
        .collect();
    let mut subjects = deep.of(Source::GitHub, &[], text, SUBJECTS, cancel);
    subjects.sort_by_key(|f| Some(f.place.id.as_str()) != project);
    all.extend(subjects.into_iter().filter_map(choice).filter(new).take(FEW));
    let places: Vec<Place> = match project {
        Some(id) => vec![Place {
            id: id.to_string(),
            title: String::new(),
        }],
        None => deep::recent_places(&services.projects.catalogue().unwrap_or_default()),
    };
    let commits = deep.of(Source::Commit, &places, text, FEW + linked.len(), cancel);
    all.extend(commits.into_iter().filter_map(choice).filter(new).take(FEW));
    all
}

impl LinkPicker {
    /// Opens the dialog, the focus in its search.
    pub(crate) fn new(
        services: Arc<Services>,
        project: Option<String>,
        linked: HashSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input =
            cx.new(|cx| SearchInput::new(msg!("tasks-linkAdd"), msg!("tasks-linkSearch"), window, cx));
        let changed = cx.subscribe(&input, |this: &mut Self, _, _: &Changed, cx| {
            this.search(DEBOUNCE, cx);
        });
        let focus = input.focus_handle(cx);
        dialog::open(vec![focus.clone()], window, cx);
        window.focus(&focus, cx);
        let mut this = Self {
            deep: Deep::of_services(&services),
            services,
            project,
            linked: Arc::new(linked),
            input,
            found: Vec::new(),
            active: 0,
            scroll: ScrollHandle::new(),
            searching: None,
            answered: false,
            _changed: changed,
        };
        this.search(Duration::ZERO, cx);
        this
    }

    fn search(&mut self, wait: Duration, cx: &mut Context<Self>) {
        if let Some((cancel, _)) = self.searching.take() {
            cancel.cancel();
        }
        let text = self.input.read(cx).text(cx).trim().to_string();
        let (services, deep) = (self.services.clone(), self.deep.clone());
        let (project, linked) = (self.project.clone(), self.linked.clone());
        let cancel = CancelToken::new();
        let token = cancel.clone();
        let task = cx.spawn(async move |this, cx| {
            if !wait.is_zero() {
                cx.background_executor().timer(wait).await;
            }
            let found = cx
                .background_spawn(async move {
                    find(&services, &deep, project.as_deref(), &linked, &text, &token)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.found = found;
                this.active = 0;
                this.searching = None;
                this.scroll.scroll_to_item(0);
                cx.notify();
            });
        });
        self.searching = Some((cancel, task));
        cx.notify();
    }

    fn answer(&mut self, link: Option<Link>, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        if let Some((cancel, _)) = self.searching.take() {
            cancel.cancel();
        }
        dialog::close(window, cx);
        cx.emit(LinkPicked(link));
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.found.len();
        match event.keystroke.key.as_str() {
            "down" if count > 0 => self.active = (self.active + 1) % count,
            "up" if count > 0 => self.active = (self.active + count - 1) % count,
            "enter" => {
                cx.stop_propagation();
                if let Some(choice) = self.found.get(self.active) {
                    self.answer(Some(choice.link.clone()), window, cx);
                }
                return;
            }
            _ => return,
        }
        cx.stop_propagation();
        self.scroll.scroll_to_item(self.position(self.active));
        cx.notify();
    }

    /// The place of a result among the lines, titles included.
    fn position(&self, index: usize) -> usize {
        let titles = self.found[..=index]
            .chunk_by(|a, b| source(a.link.kind) == source(b.link.kind))
            .count();
        index + titles
    }

    fn row(&self, index: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let choice = &self.found[index];
        let active = index == self.active;
        let link = choice.link.clone();
        div()
            .id(("task-link-choice", index))
            .accessible(Role::ListBoxOption, choice.link.title.clone())
            .aria_selected(active)
            .when(active, StatefulInteractiveElement::aria_active_descendant)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(30.0))
            .px(px(8.0))
            .rounded(px(radius::SM))
            .cursor_pointer()
            .when(active, |d| d.bg(theme.palette.surface_hover))
            .hover(|s| s.bg(theme.palette.surface_hover))
            .child(
                Icon::new(icon(choice.link.kind))
                    .size(IconSize::Sm)
                    .color(theme.palette.text_muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(choice.link.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(170.0))
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(choice.detail.clone()),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.answer(Some(link.clone()), window, cx)))
            .into_any_element()
    }

    fn list(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if self.found.is_empty() {
            let content = if self.searching.is_some() {
                Spinner::new().into_any_element()
            } else {
                t(&msg!("tasks-linkNone"), cx).into_any_element()
            };
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.palette.text_faint)
                .child(content)
                .into_any_element();
        }
        let mut lines: Vec<AnyElement> = Vec::new();
        let mut last = None;
        for index in 0..self.found.len() {
            let source = source(self.found[index].link.kind);
            if last.replace(source) != Some(source) {
                let title = t(&crate::palette::source_title(source), cx);
                lines.push(
                    div()
                        .flex_none()
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(2.0))
                        .text_size(text_px(text::XS.size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.palette.text_muted)
                        .child(title)
                        .into_any_element(),
                );
            }
            lines.push(self.row(index, theme, cx));
        }
        div()
            .id("task-link-choices")
            .accessible(Role::ListBox, t(&msg!("tasks-linkAdd"), cx))
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(lines)
            .scrollbar()
            .into_any_element()
    }
}

impl Render for LinkPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        Dialog::new(Text::from(msg!("tasks-linkTitle")))
            .body(
                div()
                    .capture_key_down(cx.listener(Self::on_key))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .text_size(text_px(text::SM.size))
                    .child(self.input.clone())
                    // As high with one result as with twenty: it does not jump.
                    .child(div().h(px(320.0)).child(self.list(&theme, cx))),
            )
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.answer(None, window, cx));
            })
    }
}
