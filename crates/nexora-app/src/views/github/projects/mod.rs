//! GitHub Projects: a board chosen among those of the account and of its
//! organizations, as columns or as a list, and the card chosen on the right.

mod card;
mod columns;

use std::collections::HashSet;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{ACCOUNT_CHANGED, Board, BoardField, Card, CardKind, CardValue, FieldKind, parse_day};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::px;
use nexora_ui::state::observe_events;
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::Theme;
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::data::{Column, DataList, RowActivated, SelectionChanged, SortKey};
use nexora_widgets::feedback::{EmptyState, ErrorState};
use nexora_widgets::input::TextField;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use self::card::{CardPanel, PanelEvent};
use super::conversation::Loading;
use super::section::{Section, State, error_line, notice};
use crate::github::{BoardChange, Boards, GitHubService};

/// Width of the card shown on the right.
const PANEL_WIDTH: f32 = 340.0;
/// Fields shown in the list at most.
const MAX_COLUMNS: usize = 6;

/// An issue or a pull request is to be read: its repository, its number.
#[derive(Clone, Debug)]
pub struct ReadSubject(pub String, pub u64);

/// The page.
pub struct ProjectsView {
    /// The query is the board chosen.
    state: State<Option<Board>, Option<String>>,
    boards: Loading<Boards>,
    /// Raised by each read of the boards: an older one that ends later is
    /// ignored.
    reading: u64,
    chosen: Entity<Select>,
    /// The field whose options are the columns.
    group: Option<String>,
    grouping: Entity<Select>,
    list: bool,
    table: Entity<DataList<Card>>,
    adding: Entity<TextField>,
    panel: Option<(Entity<CardPanel>, Subscription)>,
    /// Cards drawn in a column before the rest is asked for.
    shown: usize,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for ProjectsView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectsView").finish_non_exhaustive()
    }
}

impl EventEmitter<ReadSubject> for ProjectsView {}

impl Section for ProjectsView {
    type Data = Option<Board>;
    type Change = BoardChange;
    type Query = Option<String>;

    fn state(&self) -> &State<Option<Board>, Self::Query> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<Option<Board>, Self::Query> {
        &mut self.state
    }

    fn read(github: &GitHubService, _: &str, query: &Self::Query) -> Result<Option<Board>, AppError> {
        query.as_deref().map(|id| github.board(id)).transpose()
    }

    fn apply(github: &GitHubService, _: &str, change: BoardChange) -> Result<(), AppError> {
        github.change_board(&change)
    }

    fn arrived(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.offer_groups(cx);
        self.fill(cx);
        // The card shown follows what GitHub says of it.
        let card = self.panel.as_ref().map(|(p, _)| p.read(cx).id().to_string());
        if let Some(id) = card {
            self.open_card(&id, window, cx);
        }
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.adding.update(cx, |f, cx| f.load_text("", window, cx));
    }

    fn failed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A card moved before GitHub answered goes back to its place.
        self.load(window, cx);
    }
}

/// The options of a field, as a select shows them.
fn options(field: &BoardField) -> Vec<SelectOption> {
    std::iter::once(SelectOption::new("", msg!("github-boards-none")))
        .chain(
            field
                .options
                .iter()
                .map(|o| SelectOption::new(o.id.clone(), Text::data(o.name.clone()))),
        )
        .collect()
}

/// The value of a field, to be read.
fn shown_value(field: &BoardField, value: &CardValue, cx: &App) -> String {
    match value {
        CardValue::Text(text) => text.clone(),
        CardValue::Number(n) => format::number(*n, language(cx)),
        CardValue::Date(day) => parse_day(day).map_or_else(|| day.clone(), |d| format::day(d, language(cx))),
        CardValue::Choice(id) | CardValue::Iteration(id) => field
            .options
            .iter()
            .find(|o| o.id == *id)
            .map_or_default(|o| o.name.clone()),
    }
}

fn title(card: &Card, cx: &App) -> SharedString {
    if card.kind == CardKind::Hidden {
        t(&msg!("github-boards-hidden"), cx)
    } else {
        card.title.clone().into()
    }
}

const fn icon(card: &Card) -> IconName {
    match card.kind {
        CardKind::Issue if card.closed => IconName::CircleCheck,
        CardKind::Issue => IconName::CircleDot,
        CardKind::Pull => IconName::GitPullRequest,
        CardKind::Draft => IconName::Pencil,
        CardKind::Hidden => IconName::KeyRound,
    }
}

/// Where a card comes from.
fn origin(card: &Card, cx: &App) -> SharedString {
    match card.kind {
        CardKind::Draft => t(&msg!("github-boards-draft"), cx),
        CardKind::Hidden => SharedString::default(),
        _ => format!("{}#{}", card.repository, card.number).into(),
    }
}

fn sort_key(card: &Card, field: &BoardField) -> SortKey {
    match card.values.get(&field.id) {
        None => SortKey::Text(String::new()),
        Some(CardValue::Number(n)) => SortKey::Number(*n),
        Some(CardValue::Text(s) | CardValue::Date(s)) => SortKey::Text(s.to_lowercase()),
        // In the order GitHub gives them.
        Some(CardValue::Choice(id) | CardValue::Iteration(id)) => {
            let at = field.options.iter().position(|o| o.id == *id);
            SortKey::Text(format!("{:04}", at.unwrap_or(9_999)))
        }
    }
}

fn table_columns(fields: &[BoardField]) -> Vec<Column<Card>> {
    let first = Column::new(
        "title",
        msg!("github-boards-card"),
        380.0,
        |card: &Card, _, cx| {
            let muted = cx.global::<Theme>().palette.text_muted;
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .min_w_0()
                .child(Icon::new(icon(card)).size(IconSize::Sm).color(muted))
                .child(div().min_w_0().truncate().child(title(card, cx)))
                .into_any_element()
        },
    )
    .sort_by(|c| SortKey::Text(c.title.to_lowercase()));
    let from = Column::new("from", msg!("github-boards-from"), 190.0, |card: &Card, _, cx| {
        div().truncate().child(origin(card, cx)).into_any_element()
    });
    let mut columns = vec![first, from];
    for field in fields.iter().take(MAX_COLUMNS) {
        let (shown, sorted) = (field.clone(), field.clone());
        let name = Text::data(field.name.clone());
        columns.push(
            Column::new(field.id.clone(), name, 130.0, move |card: &Card, _, cx| {
                let value = card.values.get(&shown.id);
                let value = value.map_or_default(|v| shown_value(&shown, v, cx));
                div().truncate().child(value).into_any_element()
            })
            .sort_by(move |c| sort_key(c, &sorted)),
        );
    }
    columns
}

impl ProjectsView {
    /// The page, read when first shown.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.reading += 1;
            this.boards = Loading::Idle;
            this.state.query = None;
            this.state.data = Loading::Idle;
            this.state.error = None;
            this.state.confirm = None;
            this.panel = None;
            this.group = None;
            cx.notify();
        });
        let select = |id: &'static str, label: Msg, cx: &mut Context<Self>| {
            cx.new(|cx| Select::new(id, label, Vec::new(), None, cx))
        };
        let chosen = select("github-boards-board", msg!("github-boards-board"), cx);
        let grouping = select("github-boards-grouping", msg!("github-boards-grouping"), cx);
        let adding = cx.new(|cx| {
            TextField::new(
                msg!("github-boards-add"),
                msg!("github-boards-addHint"),
                window,
                cx,
            )
        });
        let table = cx.new(|cx| {
            DataList::new(
                msg!("github-boards-cards"),
                table_columns(&[]),
                |c: &Card| c.id.clone().into(),
                cx,
            )
            .single_selection()
            .row_name(|c| c.title.clone().into())
            .empty_text(msg!("github-boards-empty"))
        });
        let subscriptions = vec![
            cx.subscribe_in(&chosen, window, |this, _, e: &SelectChanged, window, cx| {
                this.choose(e.0.to_string(), window, cx);
            }),
            cx.subscribe(&grouping, |this: &mut Self, _, e: &SelectChanged, cx| {
                this.group = Some(e.0.to_string());
                this.fill(cx);
                cx.notify();
            }),
            cx.subscribe(&adding, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
            cx.subscribe_in(&adding, window, |this, _, _: &Submitted, window, cx| {
                this.add(window, cx);
            }),
            cx.subscribe_in(&table, window, |this, _, e: &SelectionChanged, window, cx| {
                if let Some(id) = e.0.iter().next() {
                    this.open_card(id, window, cx);
                }
            }),
            cx.subscribe_in(&table, window, |this, _, e: &RowActivated, window, cx| {
                this.open_card(&e.0, window, cx);
            }),
        ];
        let home: FocusHandle = cx.focus_handle();
        Self {
            state: State::new(github, String::new(), home),
            boards: Loading::Idle,
            reading: 0,
            chosen,
            group: None,
            grouping,
            list: false,
            table,
            adding,
            panel: None,
            shown: columns::CARDS,
            _subscriptions: subscriptions,
        }
    }

    fn load_boards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.boards = Loading::Busy;
        self.reading += 1;
        let (reading, github) = (self.reading, self.state.github.clone());
        crate::views::instant::github_in(
            self,
            &github,
            true,
            window,
            cx,
            GitHubService::boards,
            move |this, result, window, cx| {
                if this.reading != reading {
                    return;
                }
                this.boards = match result {
                    Ok(boards) => {
                        let options = boards.list.iter();
                        let options = options
                            .map(|b| {
                                let name = format!("{} / {}", b.owner, b.title);
                                SelectOption::new(b.id.clone(), Text::data(name))
                            })
                            .collect();
                        // The board shown stays while it exists.
                        let shown = this.state.query.clone();
                        let first = shown
                            .clone()
                            .filter(|id| boards.list.iter().any(|b| b.id == *id))
                            .or_else(|| boards.list.first().map(|b| b.id.clone()));
                        this.chosen.update(cx, |s, cx| {
                            s.set_options(options, cx);
                            s.set_value(first.clone().map(Into::into), cx);
                        });
                        if let Some(first) = first.filter(|id| shown.as_ref() != Some(id)) {
                            this.choose(first, window, cx);
                        }
                        Loading::Ready(boards)
                    }
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
        cx.notify();
    }

    fn choose(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.query = Some(id);
        self.state.data = Loading::Idle;
        self.state.error = None;
        self.group = None;
        self.panel = None;
        self.shown = columns::CARDS;
        self.load(window, cx);
    }

    fn board(&self) -> Option<&Board> {
        self.state.ready()?.as_ref()
    }

    /// The field whose options are the columns.
    fn grouped(&self) -> Option<&BoardField> {
        let fields = &self.board()?.fields;
        fields.iter().find(|f| Some(&f.id) == self.group.as_ref())
    }

    /// Offers the fields that make columns; the status first, as GitHub.
    fn offer_groups(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        let fields: Vec<(String, String)> = board
            .fields
            .iter()
            .filter(|f| matches!(f.kind, FieldKind::Choice | FieldKind::Iteration))
            .map(|f| (f.id.clone(), f.name.clone()))
            .collect();
        let columns = table_columns(&board.fields);
        if !fields.iter().any(|(id, _)| Some(id) == self.group.as_ref()) {
            let status = fields.iter().find(|(_, name)| name == "Status");
            self.group = status.or_else(|| fields.first()).map(|(id, _)| id.clone());
        }
        let group = self.group.clone();
        self.grouping.update(cx, |s, cx| {
            let options = fields
                .into_iter()
                .map(|(id, name)| SelectOption::new(id, Text::data(name)))
                .collect();
            s.set_options(options, cx);
            s.set_value(group.map(Into::into), cx);
        });
        self.table.update(cx, |t, cx| t.set_columns(columns, cx));
    }

    /// Puts the cards in the list.
    fn fill(&self, cx: &mut Context<Self>) {
        let cards = self.board().map_or_default(|b| b.cards.clone());
        self.table.update(cx, |t, cx| t.set_rows(cards, cx));
    }

    fn open_card(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let board = self.board();
        let card = board.and_then(|b| b.cards.iter().find(|c| c.id == id).cloned());
        let (Some(board), Some(card)) = (board, card) else {
            self.panel = None;
            cx.notify();
            return;
        };
        if let Some((panel, _)) = &self.panel
            && panel.read(cx).shows(&card)
        {
            return;
        }
        let (fields, can_write) = (board.fields.clone(), self.can_write());
        let panel = cx.new(|cx| CardPanel::new(card, fields, can_write, window, cx));
        let heard = cx.subscribe_in(&panel, window, |this, panel, e: &PanelEvent, window, cx| {
            let card = panel.read(cx).id().to_string();
            match e {
                PanelEvent::Close => {
                    this.panel = None;
                    this.table.update(cx, |t, cx| t.set_selection(HashSet::new(), cx));
                    window.focus(&this.state.home, cx);
                    cx.notify();
                }
                PanelEvent::Read(repository, number) => {
                    cx.emit(ReadSubject(repository.clone(), *number));
                }
                PanelEvent::Set(field, value) => {
                    this.set_value(&card, field, value.clone(), window, cx);
                }
                PanelEvent::Archive => {
                    if let Some(board) = this.state.query.clone() {
                        let done = msg!("github-boards-archived");
                        this.send(BoardChange::Archive(board, card), done, window, cx);
                    }
                }
                PanelEvent::Remove => this.ask_removal(card, window, cx),
            }
        });
        self.panel = Some((panel, heard));
        cx.notify();
    }

    fn ask_removal(&mut self, card: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.state.query.clone() else {
            return;
        };
        let mut spec = nexora_widgets::dialog::Confirmation::new(
            msg!("github-boards-removeTitle"),
            msg!("github-boards-removeAction"),
        );
        spec.consequences = vec![msg!("github-boards-removeWhat").into()];
        let done = msg!("github-boards-removed");
        self.ask(spec, BoardChange::Remove(board, card), done, window, cx);
    }

    /// Changes a field of a card: shown at once, then sent.
    fn set_value(
        &mut self,
        card: &str,
        field: &str,
        value: Option<CardValue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let may = !self.state.busy && self.can_write();
        let Loading::Ready(Some(board)) = &mut self.state.data else {
            return;
        };
        let Some(shown) = board.cards.iter_mut().find(|c| c.id == card) else {
            return;
        };
        let changed = may && shown.values.get(field) != value.as_ref();
        if changed {
            match value.clone() {
                Some(value) => shown.values.insert(field.to_string(), value),
                None => shown.values.remove(field),
            };
        }
        let shown = shown.clone();
        let change = BoardChange::Value(board.id.clone(), card.to_string(), field.to_string(), value);
        // Moved with the mouse, or refused while another change is sent.
        if let Some(panel) = self.panel.as_ref().map(|(p, _)| p.clone())
            && panel.read(cx).id() == card
        {
            panel.update(cx, |p, cx| p.follow(shown, field, window, cx));
        }
        if changed {
            self.fill(cx);
            self.send(change, msg!("github-boards-saved"), window, cx);
        }
    }

    fn can_write(&self) -> bool {
        matches!(&self.boards, Loading::Ready(b) if b.can_write) && self.board().is_some_and(|b| b.can_write)
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let what = self.adding.read(cx).text(cx).trim().to_string();
        if let Some(board) = self.state.query.clone()
            && !what.is_empty()
            && self.can_write()
        {
            let done = msg!("github-boards-added");
            self.send(BoardChange::Add(board, what), done, window, cx);
        }
    }

    fn bar(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let views = SegmentedControl::new(
            "github-boards-view",
            msg!("github-boards-view"),
            vec![
                Choice::new("board", msg!("github-boards-asBoard")),
                Choice::new("list", msg!("github-boards-asList")),
            ],
            if self.list { "list" } else { "board" },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.list = value.as_ref() == "list";
                cx.notify();
            });
        });
        let empty = self.adding.read(cx).text(cx).trim().is_empty();
        let url = self.board().map(|b| b.url.clone());
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .p(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().w(px(260.0)).child(self.chosen.clone()))
            .child(views)
            .when(!self.list, |d| {
                d.child(div().w(px(160.0)).child(self.grouping.clone()))
            })
            .child(div().flex_1())
            .when(self.can_write(), |d| {
                d.child(div().w(px(300.0)).child(self.adding.clone())).child(
                    Button::new("github-boards-add", msg!("github-boards-addAction"))
                        .size(ButtonSize::Sm)
                        .icon(IconName::Plus)
                        .loading(self.state.busy)
                        .disabled(self.state.busy || empty)
                        .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                )
            })
            .child(
                IconButton::new(
                    "github-boards-refresh",
                    IconName::RefreshCw,
                    msg!("github-pulls-refresh"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, window, cx| this.load(window, cx))),
            )
            .children(url.map(|url| {
                IconButton::new(
                    "github-boards-open",
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, _, cx| super::external::open(&url, cx))
            }))
            .into_any_element()
    }

    /// What is said in place of a board, if there is none to show.
    fn instead(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let said = match &self.boards {
            Loading::Failed(e) => ErrorState::new("github-boards-error", e)
                .on_retry(cx.listener(|this, _, window, cx| this.load_boards(window, cx)))
                .into_any_element(),
            Loading::Ready(boards) if !boards.can_read => {
                let why = msg!("github-account-scope", scope = "project");
                notice(&why, theme, cx).into_any_element()
            }
            Loading::Ready(boards) if boards.list.is_empty() => {
                EmptyState::new(IconName::LayoutDashboard, msg!("github-boards-noBoard")).into_any_element()
            }
            Loading::Ready(_) => return None,
            Loading::Idle | Loading::Busy => nexora_widgets::feedback::Spinner::new().into_any_element(),
        };
        Some(div().p(px(16.0)).child(said).into_any_element())
    }
}

impl Render for ProjectsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.boards, Loading::Idle) {
            self.load_boards(window, cx);
        }
        let theme = cx.global::<Theme>().clone();
        if let Some(said) = self.instead(&theme, cx) {
            return div().size_full().child(said);
        }
        let partial = self.board().is_some_and(|b| b.partial);
        let body = match self.board() {
            None => self.waiting(cx),
            Some(_) if self.list => self.table.clone().into_any_element(),
            Some(board) => self.columns(board, &theme, cx),
        };
        let confirm = self.state.confirm.as_ref().map(|(c, _)| c.clone());
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .track_focus(&self.state.home)
            .child(self.bar(&theme, cx))
            .children(self.state.error.as_ref().map(|e| {
                let line = error_line(e, &theme, cx);
                div().px(px(12.0)).pt(px(8.0)).child(line)
            }))
            .when(partial, |d| {
                let said = notice(&msg!("github-boards-partial"), &theme, cx);
                d.child(div().px(px(12.0)).pt(px(8.0)).child(said))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(div().flex().flex_col().flex_1().min_w_0().min_h_0().child(body))
                    .children(self.panel.as_ref().map(|(panel, _)| {
                        div()
                            .flex_none()
                            .w(px(PANEL_WIDTH))
                            .h_full()
                            .border_l_1()
                            .border_color(theme.palette.border)
                            .child(panel.clone())
                    })),
            )
            .children(confirm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_github::FieldOption;

    #[test]
    fn cards_are_sorted_in_the_order_of_the_options() {
        let option = |id: &str| FieldOption {
            id: id.into(),
            ..FieldOption::default()
        };
        let field = BoardField {
            id: "F".into(),
            name: "Status".into(),
            kind: FieldKind::Choice,
            options: vec![option("todo"), option("done")],
        };
        let mut card = Card::default();
        assert_eq!(sort_key(&card, &field), SortKey::Text(String::new()));
        card.values.insert("F".into(), CardValue::Choice("done".into()));
        assert_eq!(sort_key(&card, &field), SortKey::Text("0001".into()));
    }
}
