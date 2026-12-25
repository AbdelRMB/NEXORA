//! The snippets: the categories, the list of the place chosen, and the
//! snippet open beside it, read or changed.

pub(crate) mod fill;
mod form;
mod import;
mod list;
mod menus;
mod show;
mod state;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, UniformListScrollHandle, Window,
    div, prelude::FluentBuilder,
};
use nexora_core::{AppError, Event, EventName};
use nexora_i18n::{Text, msg};
use nexora_snippets::{Draft, Snippet, TEXT};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::dialog::ConfirmDialog;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::menu::Menu;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::tree::{TreeItem, TreeMenu, TreeSelected, TreeView};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use self::form::{FormEvent, SnippetForm, Unsaved};
use self::import::ImportDialog;
use self::state::{Place, SnippetsState};
use super::projects::name_dialog::NameDialog;
use super::tasks::{detail::failed, run};
use crate::snippets::{Catalogue, SNIPPETS_CHANGED, Snippets};
use crate::startup::Services;

/// The events after which the snippets are read again.
const RELOAD_ON: &[EventName] = &[SNIPPETS_CHANGED, crate::projects::CATALOGUE_CHANGED];
/// Width of the categories and of the list.
const TREE_WIDTH: f32 = 190.0;
const LIST_WIDTH: f32 = 280.0;
/// Below this width of the window, an open snippet hides the categories.
const MEDIUM: f32 = 1200.0;
/// Below this one, it takes the whole place.
const NARROW: f32 = 960.0;
/// Lines shown of a code at most; it is always copied whole.
const MAX_LINES: usize = 500;

/// The name of a language, as shown.
pub(crate) fn language_name(code: &str) -> Text {
    if code == TEXT {
        msg!("snippets-plainText").into()
    } else {
        Text::data(nexora_snippets::language::name(code))
    }
}

/// Copies the code of a snippet; its variables are asked for first.
pub(crate) fn copy(snippets: &Snippets, snippet: &Snippet, window: &mut Window, cx: &mut App) {
    if nexora_snippets::variables(&snippet.code).is_empty() {
        copy_text(snippets, snippet, snippet.code.clone(), cx);
    } else {
        crate::shell::fill_snippet(snippet.clone(), window, cx);
    }
}

/// Copies `code`, written from a snippet, says so and counts it.
fn copy_text(snippets: &Snippets, snippet: &Snippet, code: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(code));
    Toasts::success(
        msg!("snippets-copied", title = snippet.title.clone()),
        ToastOptions::default(),
        cx,
    );
    let (snippets, id) = (snippets.clone(), snippet.id.clone());
    cx.background_spawn(async move {
        if let Err(e) = snippets.used(&id) {
            tracing::warn!(error = %e, "cannot count the use of a snippet");
        }
    })
    .detach();
}

#[derive(Debug)]
enum Loaded {
    Loading,
    Ready,
    Failed(AppError),
}

/// What a menu of choices filters by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Language,
    Tag,
    Project,
    /// Files the snippet of the menu in a category.
    File,
}

/// What to do once an unsaved form is given up, or without one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Next {
    Show(String),
    Edit(Option<String>, Draft),
}

/// What the list is limited to, besides the place and the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Filters {
    language: Option<String>,
    tag: Option<String>,
    project: Option<String>,
}

/// The snippets.
pub struct SnippetsView {
    sync: crate::sync::Sync,
    window: gpui::AnyWindowHandle,
    snippets: Snippets,
    state_file: PathBuf,
    state: SnippetsState,
    filters: Filters,
    catalogue: Rc<Catalogue>,
    loaded: Loaded,
    loading: bool,
    reload: bool,
    /// The snippets shown, in order.
    shown: Vec<Rc<Snippet>>,
    search: Entity<SearchInput>,
    tree: Entity<TreeView>,
    list_focus: FocusHandle,
    list_scroll: UniformListScrollHandle,
    category_menu: Entity<Menu>,
    snippet_menu: Entity<Menu>,
    pick_menu: Entity<Menu>,
    page_menu: Entity<Menu>,
    pick: Pick,
    /// The category or the snippet a menu acts on.
    target: String,
    menu_at: gpui::Point<gpui::Pixels>,
    /// The snippet shown.
    opened: Option<Rc<Snippet>>,
    code: Entity<CodeBlock>,
    /// Lines of its code that are not shown.
    hidden: usize,
    form: Option<(Entity<SnippetForm>, Subscription)>,
    /// To do once the snippets are read.
    wish: Option<Next>,
    dialog: Option<(Entity<ConfirmDialog>, Subscription)>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    importing: Option<(Entity<ImportDialog>, Subscription)>,
    github: crate::github::GitHubService,
    /// The gists of the account are being read.
    reading_gists: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SnippetsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnippetsView")
            .field("snippets", &self.catalogue.snippets.len())
            .finish_non_exhaustive()
    }
}

impl SnippetsView {
    /// The snippets.
    pub fn new(services: &Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state_file = SnippetsState::file(&services.paths.data);
        let search =
            cx.new(|cx| SearchInput::new(msg!("snippets-search"), msg!("snippets-search"), window, cx));
        let tree = cx.new(|cx| TreeView::new(msg!("snippets-categories"), Vec::new(), cx));
        let menu = |cx: &mut Context<Self>| cx.new(|cx| Menu::new(msg!("snippets-actions"), Vec::new(), cx));
        let (category_menu, snippet_menu) = (menu(cx), menu(cx));
        let (pick_menu, page_menu) = (menu(cx), menu(cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Self, _, _: &Changed, cx| this.refresh(cx)),
            cx.subscribe(&tree, |this: &mut Self, _, e: &TreeSelected, cx| {
                this.go(Place::parse(&e.0), cx);
            }),
            cx.subscribe_in(&tree, window, |this: &mut Self, _, e: &TreeMenu, window, cx| {
                if let Place::Category(id) = Place::parse(&e.id) {
                    this.open_category_menu(id, e.position, window, cx);
                }
            }),
            cx.subscribe_in(&category_menu, window, Self::on_category_menu),
            cx.subscribe_in(&snippet_menu, window, Self::on_snippet_menu),
            cx.subscribe_in(&pick_menu, window, Self::on_pick_menu),
            cx.subscribe_in(&page_menu, window, Self::on_page_menu),
        ];
        observe_events(cx, RELOAD_ON, |this: &mut Self, _: &Event, cx| this.load(cx));
        let mut view = Self {
            window: window.window_handle(),
            snippets: services.snippets.clone(),
            sync: services.sync.clone(),
            github: services.github.clone(),
            reading_gists: false,
            state: SnippetsState::load(&state_file),
            state_file,
            filters: Filters::default(),
            catalogue: Rc::default(),
            loaded: Loaded::Loading,
            loading: false,
            reload: false,
            shown: Vec::new(),
            search,
            tree,
            list_focus: cx.focus_handle(),
            list_scroll: UniformListScrollHandle::new(),
            category_menu,
            snippet_menu,
            pick_menu,
            page_menu,
            pick: Pick::Tag,
            target: String::new(),
            menu_at: gpui::Point::default(),
            opened: None,
            code: cx.new(|cx| CodeBlock::new("", "", cx).no_copy()),
            hidden: 0,
            form: None,
            wish: None,
            dialog: None,
            naming: None,
            importing: None,
            _subscriptions: subscriptions,
        };
        view.load(cx);
        view
    }

    /// Reads the snippets in the background; a request during a read is
    /// kept for after it.
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.reload = true;
            return;
        }
        self.loading = true;
        let snippets = self.snippets.clone();
        let task = cx.background_spawn(async move { snippets.catalogue() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                let first = !matches!(this.loaded, Loaded::Ready);
                match result {
                    Ok(catalogue) => {
                        this.catalogue = Rc::new(catalogue);
                        this.loaded = Loaded::Ready;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "cannot read the snippets");
                        this.loaded = Loaded::Failed(e);
                    }
                }
                this.refresh(cx);
                if let Some(form) = this.form.as_ref().map(|(f, _)| f.clone()) {
                    let catalogue = this.catalogue.clone();
                    form.update(cx, |f, cx| f.sync(&catalogue, cx));
                }
                if first || this.wish.is_some() {
                    this.start(cx);
                }
                if std::mem::take(&mut this.reload) {
                    this.load(cx);
                }
            });
        })
        .detach();
    }

    /// Runs `work` with the window, once this update is over.
    fn later(
        &self,
        work: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (window, view) = (self.window, cx.entity().downgrade());
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let _ = view.update(cx, |v, cx| work(v, window, cx));
            });
        });
    }

    /// Once read: what was asked for, or the form left before it was saved.
    fn start(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            return;
        }
        let wish = self.wish.take();
        let left = Unsaved::take(cx).filter(|(id, _)| {
            // Deleted since: there is nothing left to change.
            id.as_ref()
                .is_none_or(|id| self.catalogue.snippets.iter().any(|s| s.id == *id))
        });
        self.later(
            move |this, window, cx| {
                if let Some((id, typed)) = left {
                    let first = id.as_ref().map_or_else(Draft::default, |id| this.draft_of(id));
                    this.open_form(id, first, Some(typed), window, cx);
                }
                if let Some(next) = wish {
                    this.go_next(next, window, cx);
                }
            },
            cx,
        );
    }

    fn of(&self, id: &str) -> Option<&Snippet> {
        self.catalogue.snippets.iter().find(|s| s.id == id)
    }

    fn draft_of(&self, id: &str) -> Draft {
        self.of(id).map_or_default(|s| Draft {
            title: s.title.clone(),
            language: s.language.clone(),
            description: s.description.clone(),
            code: s.code.clone(),
            project_id: s.project_id.clone(),
            category_id: s.category_id.clone(),
            tags: s.tags.iter().map(|t| t.id.clone()).collect(),
        })
    }

    /// Applies the place, the filters, the text and the order to the list,
    /// and what changed to the snippet open.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let ready = matches!(self.loaded, Loaded::Ready);
        if let Place::Category(id) = &self.state.place
            && ready
            && !self.catalogue.categories.iter().any(|c| c.id == *id)
        {
            self.state.place = Place::All;
        }
        let words: Vec<String> = self
            .search
            .read(cx)
            .text(cx)
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let f = &self.filters;
        let mut shown: Vec<Rc<Snippet>> = self
            .catalogue
            .snippets
            .iter()
            .filter(|s| self.state.place.has(s))
            .filter(|s| f.language.as_ref().is_none_or(|l| s.language == *l))
            .filter(|s| {
                f.tag
                    .as_ref()
                    .is_none_or(|tag| s.tags.iter().any(|t| t.id == *tag))
            })
            .filter(|s| f.project.is_none() || s.project_id == f.project)
            .filter(|s| s.has(&words))
            .map(|s| Rc::new(s.clone()))
            .collect();
        self.state.sort.apply(&mut shown);
        self.shown = shown;
        if let Some(opened) = &self.opened
            && ready
        {
            match self.of(&opened.id).cloned() {
                Some(now) => self.set_opened(now, cx),
                None => self.opened = None,
            }
        }
        self.refresh_tree(cx);
        cx.notify();
    }

    fn refresh_tree(&self, cx: &mut Context<Self>) {
        let leaf = |place: Place, label: Text, icon: IconName| {
            let count = self.catalogue.snippets.iter().filter(|s| place.has(s)).count();
            let detail = if count == 0 {
                String::new()
            } else {
                count.to_string()
            };
            TreeItem::leaf(place.id(), label).icon(icon).detail(detail)
        };
        let mut roots = vec![
            leaf(Place::All, msg!("snippets-all").into(), IconName::Braces),
            leaf(
                Place::Favorites,
                msg!("snippets-favorites").into(),
                IconName::Star,
            ),
        ];
        roots.extend(self.catalogue.categories.iter().map(|c| {
            leaf(
                Place::Category(c.id.clone()),
                Text::data(c.name.clone()),
                IconName::Folder,
            )
        }));
        if !self.catalogue.categories.is_empty() {
            roots.push(leaf(
                Place::Unfiled,
                msg!("snippets-noCategory").into(),
                IconName::Inbox,
            ));
        }
        let selected = SharedString::from(self.state.place.id());
        self.tree.update(cx, |tree, cx| {
            tree.set_roots(roots, cx);
            tree.set_selected(Some(selected), cx);
        });
    }

    fn save_state(&self) {
        if let Err(e) = self.state.save(&self.state_file) {
            tracing::warn!(error = %e, "cannot save the state of the snippets");
        }
    }

    /// Lists another place.
    fn go(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.state.place != place {
            self.state.place = place;
            self.save_state();
            self.refresh(cx);
        }
    }

    /// Shows a snippet; its code is coloured again only when it changed.
    fn set_opened(&mut self, snippet: Snippet, cx: &mut Context<Self>) {
        let same = self
            .opened
            .as_ref()
            .is_some_and(|o| o.id == snippet.id && o.code == snippet.code && o.language == snippet.language);
        if !same {
            let code = snippet.code.trim_end_matches(['\n', '\r']);
            let lines = code.lines().count();
            self.hidden = lines.saturating_sub(MAX_LINES);
            let shown = if self.hidden == 0 {
                code.to_string()
            } else {
                code.lines().take(MAX_LINES).collect::<Vec<_>>().join("\n")
            };
            let language = snippet.language.clone();
            self.code.update(cx, |c, cx| c.set_code(shown, language, cx));
        }
        self.opened = Some(Rc::new(snippet));
    }

    /// Does `next`, once what is typed in the form can be given up.
    fn go_next(&mut self, next: Next, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.loaded, Loaded::Ready) {
            self.wish = Some(next);
            return;
        }
        if self.form.as_ref().is_some_and(|(f, _)| f.read(cx).dirty(cx)) {
            self.ask_give_up(next, window, cx);
            return;
        }
        self.form = None;
        match next {
            Next::Show(id) => match self.of(&id).cloned() {
                Some(snippet) => self.set_opened(snippet, cx),
                None => self.opened = None,
            },
            Next::Edit(id, draft) => self.open_form(id, draft, None, window, cx),
        }
        cx.notify();
    }

    fn open_form(
        &mut self,
        id: Option<String>,
        first: Draft,
        typed: Option<Draft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(snippet) = id.as_ref().and_then(|id| self.of(id)).cloned() {
            self.set_opened(snippet, cx);
        }
        let (snippets, catalogue) = (self.snippets.clone(), self.catalogue.clone());
        let form = cx.new(|cx| SnippetForm::new(snippets, id, first, typed, catalogue, window, cx));
        let events = cx.subscribe_in(
            &form,
            window,
            |this: &mut Self, form, e: &FormEvent, window, cx| {
                match e {
                    FormEvent::Saved(id) => {
                        this.form = None;
                        // Shown as soon as it is read again.
                        this.wish = Some(Next::Show(id.clone()));
                        this.load(cx);
                    }
                    FormEvent::Cancelled => {
                        form.update(cx, |f, _| f.give_up());
                        this.form = None;
                    }
                }
                window.focus(&this.list_focus, cx);
                cx.notify();
            },
        );
        self.form = Some((form, events));
        cx.notify();
    }

    /// Opens the form of a new snippet, where one is looking.
    pub(crate) fn create(&mut self, cx: &mut Context<Self>) {
        let draft = Draft {
            category_id: match &self.state.place {
                Place::Category(id) => Some(id.clone()),
                _ => None,
            },
            project_id: self.filters.project.clone(),
            ..Draft::default()
        };
        self.create_from(draft, cx);
    }

    /// Opens the form of a new snippet on a code taken elsewhere.
    pub(crate) fn create_from(&mut self, draft: Draft, cx: &mut Context<Self>) {
        if matches!(self.loaded, Loaded::Ready) {
            self.later(
                move |this, window, cx| this.go_next(Next::Edit(None, draft), window, cx),
                cx,
            );
        } else {
            self.wish = Some(Next::Edit(None, draft));
        }
    }

    /// Shows a snippet, asked for elsewhere.
    pub(crate) fn show(&mut self, id: String, cx: &mut Context<Self>) {
        self.state.place = Place::All;
        if matches!(self.loaded, Loaded::Ready) {
            self.later(
                move |this, window, cx| this.go_next(Next::Show(id), window, cx),
                cx,
            );
        } else {
            self.wish = Some(Next::Show(id));
        }
    }

    fn filtering(&self, cx: &App) -> bool {
        self.filters != Filters::default() || !self.search.read(cx).text(cx).trim().is_empty()
    }

    fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters = Filters::default();
        self.search.update(cx, |s, cx| s.clear(window, cx));
        self.refresh(cx);
    }
}

impl SnippetsView {
    fn tree_column(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let category = match &self.state.place {
            Place::Category(id) => Some(id.clone()),
            _ => None,
        };
        let more = category.map(|id| {
            IconButton::new(
                "snippets-category-menu",
                IconName::MoreHorizontal,
                msg!("snippets-categoryActions"),
            )
            .size(ButtonSize::Xs)
            .no_tooltip()
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                let at = e.position();
                this.open_category_menu(id.clone(), at, window, cx);
            }))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(TREE_WIDTH))
            .h_full()
            .min_h_0()
            .border_r_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.0))
                    .h(px(44.0))
                    .pl(px(12.0))
                    .pr(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex_1()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&msg!("snippets-categories"), cx)),
                    )
                    .children(more)
                    .child(
                        IconButton::new(
                            "snippets-new-category",
                            IconName::FolderPlus,
                            msg!("snippets-newCategory"),
                        )
                        .size(ButtonSize::Xs)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_category(window, cx))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.tree.clone()))
    }

    fn list_column(&self, theme: &Theme, wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filter = |id: &'static str, icon, label, pick: Pick, on: bool, cx: &mut Context<Self>| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .no_tooltip()
                .pressed(on)
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                    let at = e.position();
                    this.open_filter(pick, at, window, cx);
                }))
        };
        let f = &self.filters;
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .h(px(44.0))
            .px(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().flex_1().min_w_0().mr(px(2.0)).child(self.search.clone()))
            .child(filter(
                "snippets-languages",
                IconName::Code,
                msg!("snippets-filterLanguage"),
                Pick::Language,
                f.language.is_some(),
                cx,
            ))
            .child(filter(
                "snippets-tags",
                IconName::Tag,
                msg!("snippets-filterTag"),
                Pick::Tag,
                f.tag.is_some(),
                cx,
            ))
            .child(filter(
                "snippets-projects",
                IconName::FolderGit2,
                msg!("snippets-filterProject"),
                Pick::Project,
                f.project.is_some(),
                cx,
            ));
        let names = self.filter_names(cx);
        let active = (!names.is_empty()).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .px(px(12.0))
                .py(px(4.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .children(
                    names
                        .into_iter()
                        .map(|name| Badge::new(name).tone(Tone::Accent).shrink()),
                )
                .child(
                    IconButton::new(
                        "snippets-filter-clear",
                        IconName::X,
                        msg!("snippets-clearFilters"),
                    )
                    .size(ButtonSize::Xs)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.filters = Filters::default();
                        this.refresh(cx);
                    })),
                )
        });
        let content = if self.shown.is_empty() {
            self.empty(cx)
        } else {
            self.list(theme, cx)
        };
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .map(|d| {
                if wide {
                    d.flex_1().min_w_0()
                } else {
                    d.flex_none().w(px(LIST_WIDTH))
                }
            })
            .border_r_1()
            .border_color(theme.palette.border)
            .child(head)
            .children(active)
            .child(content)
    }

    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = if self.filtering(cx) {
            EmptyState::new(IconName::SearchX, msg!("snippets-noResult")).action(
                Button::new("snippets-empty-clear", msg!("snippets-clearFilters"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx))),
            )
        } else if self.state.place == Place::Favorites {
            EmptyState::new(IconName::Star, msg!("snippets-noFavorite"))
        } else {
            EmptyState::new(IconName::Braces, msg!("snippets-empty")).action(
                Button::new("snippets-empty-new", msg!("snippets-new"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            )
        };
        div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .child(state)
            .into_any_element()
    }

    fn body(&self, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = nexora_ui::scale::logical(window.viewport_size().width);
        let open = self.form.is_some() || self.opened.is_some();
        let narrow = width < NARROW;
        let tree = !(open && width < MEDIUM);
        let right = match (&self.form, &self.opened) {
            (Some((form, _)), _) => Some(form.clone().into_any_element()),
            (None, Some(snippet)) => Some(self.detail(&snippet.clone(), narrow, theme, cx)),
            (None, None) if narrow => None,
            (None, None) => Some(
                div()
                    .flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new(IconName::Braces, msg!("snippets-choose"))
                            .description(msg!("snippets-chooseDescription")),
                    )
                    .into_any_element(),
            ),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(tree, |d| d.child(self.tree_column(theme, cx)))
            .when(!(open && narrow), |d| {
                d.child(self.list_column(theme, right.is_none(), cx))
            })
            .children(right.map(|r| div().flex_1().min_w_0().h_full().min_h_0().child(r)))
            .into_any_element()
    }
}

impl Render for SnippetsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let body = match &self.loaded {
            Loaded::Loading => div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Loaded::Failed(e) => ErrorState::new("snippets-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.load(cx)))
                .into_any_element(),
            Loaded::Ready => self.body(&theme, window, cx),
        };
        let actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(theme.palette.text_faint)
                    .child(t(
                        &msg!("snippets-count", count = self.catalogue.snippets.len()),
                        cx,
                    )),
            )
            .child(
                IconButton::new(
                    "snippets-more",
                    IconName::MoreHorizontal,
                    msg!("snippets-actions"),
                )
                .size(ButtonSize::Sm)
                .no_tooltip()
                .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                    this.open_page_menu(e.position(), window, cx);
                })),
            )
            .child(
                Button::new("snippets-new", msg!("snippets-new"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, _, cx| this.create(cx))),
            );
        div()
            .id("snippets-view")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(ViewHeader::new(IconName::Braces, msg!("snippets-label")).action(actions))
            .child(body)
            .child(self.category_menu.clone())
            .child(self.snippet_menu.clone())
            .child(self.pick_menu.clone())
            .child(self.page_menu.clone())
            .children(self.dialog.as_ref().map(|(d, _)| d.clone()))
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
            .children(self.importing.as_ref().map(|(d, _)| d.clone()))
    }
}
