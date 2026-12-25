//! The *Databases* page: the databases of the user, their tables, a query
//! and its rows. Nothing is asked of a database before it is chosen.

mod form;

use std::collections::HashSet;
use std::ops::Range;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, uniform_list,
};
use nexora_core::AppError;
use nexora_databases::{Answer, Connection, Kind, Table};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code_editor::CodeEditor;
use nexora_widgets::data::{Column, DataList, SortKey};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{EmptyState, Spinner};
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use self::form::{Closed, ConnectionForm};
use crate::databases::DatabaseService;
use crate::nav::Page;

/// The width of a column of the answer: its longest value, between these.
const NARROW: f32 = 70.0;
const WIDE: f32 = 360.0;

/// A row of an answer: its place and its values.
type Row = (usize, Vec<Option<SharedString>>);

/// What became of the query.
enum Ran {
    Nothing,
    Waiting,
    Rows {
        count: usize,
        more: bool,
        took: std::time::Duration,
    },
    Changed {
        count: u64,
        took: std::time::Duration,
    },
    Failed(AppError),
}

/// A line of the tree: a table, or one of its columns.
#[derive(Clone, Copy)]
enum Line {
    Table(usize),
    Column(usize, usize),
}

/// The Databases page.
pub struct DatabasesView {
    service: DatabaseService,
    connections: Option<Result<Vec<Connection>, AppError>>,
    chooser: Entity<Select>,
    opened: Option<String>,
    tables: Option<Result<Vec<Table>, AppError>>,
    /// The tables whose columns are shown.
    unfolded: HashSet<usize>,
    sql: Entity<CodeEditor>,
    ran: Ran,
    /// The last question asked: the answer of an older one is dropped.
    asked: u64,
    rows: Entity<DataList<Row>>,
    /// The width of all the columns of the answer.
    width: f32,
    form: Option<(Entity<ConnectionForm>, Subscription)>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _subscriptions: [Subscription; 3],
}

impl std::fmt::Debug for DatabasesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatabasesView").finish_non_exhaustive()
    }
}

fn row_id(row: &Row) -> SharedString {
    row.0.to_string().into()
}

/// Numbers in their order, the rest as text.
fn sort_key(value: Option<&SharedString>) -> SortKey {
    let Some(value) = value else {
        return SortKey::Text(String::new());
    };
    match value.parse::<f64>() {
        Ok(number) if number.is_finite() => SortKey::Number(number),
        _ => SortKey::Text(value.to_string()),
    }
}

fn columns(answer: &Answer) -> Vec<Column<Row>> {
    let width = |i: usize, name: &str| {
        let longest = answer.rows.iter().take(100).filter_map(|r| r[i].as_ref());
        let longest = longest.map(|v| v.chars().take(60).count()).max().unwrap_or(4);
        #[allow(clippy::cast_precision_loss, reason = "sixty characters at most")]
        let width = longest.max(name.chars().take(60).count() + 2) as f32 * 8.0 + 24.0;
        width.clamp(NARROW, WIDE)
    };
    let cells = answer.columns.iter().enumerate().map(|(i, name)| {
        Column::new(
            i.to_string(),
            Text::data(name.clone()),
            width(i, name),
            move |row: &Row, _, cx| {
                let p = cx.global::<Theme>().palette;
                let cell = div().truncate().font(nexora_ui::fonts::mono());
                match &row.1[i] {
                    // One line each: the whole value is copied.
                    Some(value) => cell.child(SharedString::from(value.replace(['\n', '\r', '\t'], " "))),
                    None => cell.text_color(p.text_faint).child("NULL"),
                }
                .into_any_element()
            },
        )
        .sort_by(move |row: &Row| sort_key(row.1[i].as_ref()))
    });
    cells.collect()
}

impl DatabasesView {
    /// The databases of `service`.
    pub fn new(service: DatabaseService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chooser =
            cx.new(|cx| Select::new("database", msg!("databases-connection"), Vec::new(), None, cx));
        let sql = cx.new(|cx| {
            CodeEditor::new(
                msg!("databases-query"),
                msg!("databases-queryHint"),
                "sql",
                window,
                cx,
            )
        });
        let rows = cx.new(|cx| {
            DataList::new(msg!("databases-rows"), Vec::new(), row_id, cx)
                .row_name(|row: &Row| {
                    let values = row.1.iter().map(|v| v.as_deref().unwrap_or("NULL"));
                    values.collect::<Vec<_>>().join(", ").into()
                })
                .empty_text(msg!("databases-noRow"))
        });
        let subscriptions = [
            cx.subscribe(&chooser, |this: &mut Self, _, chosen: &SelectChanged, cx| {
                this.open(chosen.0.to_string(), cx);
            }),
            cx.subscribe(&sql, |this: &mut Self, _, changed: &Changed, _| {
                if let Some(id) = &this.opened {
                    this.service.write(id, changed.0.clone());
                }
            }),
            cx.subscribe(&sql, |this: &mut Self, _, _: &Submitted, cx| this.run(cx)),
        ];
        let mut this = Self {
            service,
            connections: None,
            chooser,
            opened: None,
            tables: None,
            unfolded: HashSet::new(),
            sql,
            ran: Ran::Nothing,
            asked: 0,
            rows,
            width: 0.0,
            form: None,
            confirm: None,
            _subscriptions: subscriptions,
        };
        this.load(None, cx);
        this
    }

    /// Reads the connections, then opens `open`, or the first one.
    fn load(&mut self, open: Option<String>, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.list() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let list: &[Connection] = result.as_deref().unwrap_or_default();
                let options = list.iter().map(|c| {
                    let label = format!("{} · {}", c.draft.name, c.draft.kind.name());
                    SelectOption::new(c.id.clone(), Text::data(label))
                });
                let options = options.collect();
                let next = open
                    .filter(|id| list.iter().any(|c| c.id == *id))
                    .or_else(|| list.first().map(|c| c.id.clone()));
                this.chooser.update(cx, |s, cx| {
                    s.set_options(options, cx);
                    s.set_value(next.clone().map(Into::into), cx);
                });
                this.connections = Some(result);
                match next {
                    Some(id) => this.open(id, cx),
                    None => this.opened = None,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn current(&self) -> Option<&Connection> {
        let list = self.connections.as_ref()?.as_ref().ok()?;
        list.iter().find(|c| Some(&c.id) == self.opened.as_ref())
    }

    fn open(&mut self, id: String, cx: &mut Context<Self>) {
        let written = self.service.written(&id);
        self.opened = Some(id);
        self.ran = Ran::Nothing;
        self.sql.update(cx, |e, cx| e.load_text(&written, cx));
        self.read_tables(cx);
    }

    fn read_tables(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.opened.clone() else { return };
        self.asked += 1;
        self.tables = None;
        self.unfolded.clear();
        let (service, asked) = (self.service.clone(), id.clone());
        let task = cx.background_spawn(async move { service.tables(&asked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.opened.as_ref() == Some(&id) {
                    this.tables = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let sql = self.sql.read(cx).text(cx);
        let Some(id) = self.opened.clone() else { return };
        if sql.trim().is_empty() || matches!(self.ran, Ran::Waiting) {
            return;
        }
        self.asked += 1;
        self.ran = Ran::Waiting;
        let (service, asked) = (self.service.clone(), self.asked);
        let task = cx.background_spawn(async move { service.run(&id, &sql) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.asked == asked {
                    this.ran = match result {
                        Ok(answer) => this.show(answer, cx),
                        Err(e) => Ran::Failed(e),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, answer: Answer, cx: &mut Context<Self>) -> Ran {
        let took = answer.took;
        if answer.columns.is_empty() {
            return Ran::Changed {
                count: answer.changed,
                took,
            };
        }
        let columns = columns(&answer);
        self.width = columns.iter().map(|c| c.width + 12.0).sum::<f32>() + 32.0;
        let (count, more) = (answer.rows.len(), answer.more);
        let rows = answer.rows.into_iter().enumerate().map(|(i, row)| {
            let values = row.into_iter().map(|v| v.map(SharedString::from));
            (i, values.collect())
        });
        let rows = rows.collect();
        self.rows.update(cx, |list, cx| {
            // The rows first: a cell reads a value of each column.
            list.set_rows(Vec::new(), cx);
            list.set_columns(columns, cx);
            list.set_rows(rows, cx);
        });
        Ran::Rows { count, more, took }
    }

    /// Shows the first rows of a table.
    fn show_table(&mut self, table: usize, cx: &mut Context<Self>) {
        let Some(kind) = self.current().map(|c| c.draft.kind) else {
            return;
        };
        let Some(Ok(tables)) = &self.tables else { return };
        let Some(table) = tables.get(table) else { return };
        if matches!(self.ran, Ran::Waiting) {
            return;
        }
        let sql = table.select(kind);
        if let Some(id) = &self.opened {
            self.service.write(id, sql.clone());
        }
        self.sql.update(cx, |e, cx| e.load_text(&sql, cx));
        self.run(cx);
    }

    fn edit(&mut self, connection: Option<Connection>, window: &mut Window, cx: &mut Context<Self>) {
        let service = self.service.clone();
        let form = cx.new(|cx| ConnectionForm::new(service, connection, window, cx));
        let closed = cx.subscribe(&form, |this: &mut Self, _, closed: &Closed, cx| {
            this.form = None;
            if let Some(id) = &closed.0 {
                this.load(Some(id.clone()), cx);
            }
            cx.notify();
        });
        self.form = Some((form, closed));
        cx.notify();
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = self.current().cloned() else {
            return;
        };
        let mut spec = Confirmation::new(
            msg!("databases-forgetTitle", name = connection.draft.name),
            msg!("databases-forget"),
        );
        spec.consequences = vec![msg!("databases-forgetKept").into()];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let id = connection.id;
        let answered = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    if let Err(e) = this.service.delete(&id) {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                    this.load(None, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }
}

fn tool(id: &'static str, icon: IconName, label: Msg) -> IconButton {
    IconButton::new(id, icon, label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
}

impl DatabasesView {
    fn lines(&self) -> Vec<Line> {
        let Some(Ok(tables)) = &self.tables else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        for (i, table) in tables.iter().enumerate() {
            lines.push(Line::Table(i));
            if self.unfolded.contains(&i) {
                lines.extend((0..table.columns.len()).map(|c| Line::Column(i, c)));
            }
        }
        lines
    }

    fn table(&self, at: usize, table: &Table, several: bool, cx: &Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        let open = self.unfolded.contains(&at);
        let name = if several && !table.schema.is_empty() {
            format!("{}.{}", table.schema, table.name)
        } else {
            table.name.clone()
        };
        let (icon, fold) = if open {
            (IconName::ChevronDown, msg!("databases-foldColumns"))
        } else {
            (IconName::ChevronRight, msg!("databases-showColumns"))
        };
        div()
            .id(("table", at))
            .accessible(Role::Button, name.clone())
            .flex()
            .items_center()
            .w_full()
            .gap(px(4.0))
            .h(px(28.0))
            .px(px(6.0))
            .rounded(px(4.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.surface_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.show_table(at, cx)))
            .child(
                IconButton::new(("fold", at), icon, fold)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.unfolded.remove(&at) {
                            this.unfolded.insert(at);
                        }
                        cx.notify();
                    })),
            )
            .child(div().flex_1().min_w_0().truncate().child(name))
            .children(table.view.then(|| {
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(t(&msg!("databases-view"), cx))
            }))
            .into_any_element()
    }

    fn column(table: &Table, at: usize, cx: &Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        let column = &table.columns[at];
        div()
            .flex()
            .items_center()
            .w_full()
            .gap(px(6.0))
            .h(px(28.0))
            .pl(px(40.0))
            .pr(px(6.0))
            .text_size(text_px(text::XS.size))
            .child(div().flex_1().min_w_0().truncate().child(column.name.clone()))
            .children(column.key.then(|| {
                Icon::new(IconName::KeyRound)
                    .size(IconSize::Xs)
                    .color(p.text_faint)
            }))
            .child(
                div()
                    .max_w(px(110.0))
                    .truncate()
                    .text_color(p.text_faint)
                    .child(column.kind.clone()),
            )
            .into_any_element()
    }

    fn tree(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        let said = |message: Msg, cx: &Context<Self>| {
            div()
                .p(px(12.0))
                .text_size(text_px(text::SM.size))
                .text_color(p.text_muted)
                .child(t(&message, cx))
                .into_any_element()
        };
        match &self.tables {
            None => return div().p(px(12.0)).child(Spinner::new()).into_any_element(),
            Some(Err(e)) => return said(Msg::error(e), cx),
            Some(Ok(tables)) if tables.is_empty() => return said(msg!("databases-noTable"), cx),
            Some(Ok(_)) => {}
        }
        let lines = self.lines();
        let count = lines.len();
        let rows = uniform_list(
            "tables",
            count,
            cx.processor(move |view, range: Range<usize>, _, cx| {
                let Some(Ok(tables)) = &view.tables else {
                    return Vec::new();
                };
                let several = tables.iter().any(|t| t.schema != tables[0].schema);
                let shown = range.filter_map(|i| match *lines.get(i)? {
                    Line::Table(at) => Some(view.table(at, tables.get(at)?, several, cx)),
                    Line::Column(table, at) => Some(Self::column(tables.get(table)?, at, cx)),
                });
                shown.collect::<Vec<_>>()
            }),
        );
        div()
            .id("tables-list")
            .accessible(Role::List, t(&msg!("databases-tables"), cx))
            .flex_1()
            .min_h_0()
            .px(px(6.0))
            .text_size(text_px(text::SM.size))
            .child(rows.size_full())
            .into_any_element()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(280.0))
            .h_full()
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .child(self.chooser.clone())
                    .child(
                        div()
                            .flex()
                            .gap(px(2.0))
                            .child(
                                tool("database-new", IconName::Plus, msg!("databases-new"))
                                    .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx))),
                            )
                            .child(
                                tool("database-edit", IconName::Pencil, msg!("databases-edit")).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        let current = this.current().cloned();
                                        this.edit(current, window, cx);
                                    }),
                                ),
                            )
                            .child(
                                tool("database-forget", IconName::Trash2, msg!("databases-forget"))
                                    .on_click(cx.listener(|this, _, window, cx| this.ask_delete(window, cx))),
                            )
                            .child(div().flex_1())
                            .child(
                                tool("tables-again", IconName::RefreshCw, msg!("databases-readAgain"))
                                    .on_click(cx.listener(|this, _, _, cx| this.read_tables(cx))),
                            ),
                    ),
            )
            .child(self.tree(cx))
            .into_any_element()
    }

    fn summary(&self, cx: &Context<Self>) -> Option<SharedString> {
        let format = Format::of(cx);
        let message = match &self.ran {
            Ran::Rows {
                count,
                more: true,
                took,
            } => {
                msg!(
                    "databases-firstRows",
                    count = *count,
                    time = format.duration(took.as_secs_f64() * 1000.0)
                )
            }
            Ran::Rows { count, took, .. } => {
                msg!(
                    "databases-someRows",
                    count = *count,
                    time = format.duration(took.as_secs_f64() * 1000.0)
                )
            }
            _ => return None,
        };
        Some(t(&message, cx))
    }

    fn answer(&self, cx: &Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        let line = |message: SharedString, color| {
            div()
                .id("database-said")
                .accessible(Role::Status, message.clone())
                .p(px(16.0))
                .text_size(text_px(text::SM.size))
                .text_color(color)
                .child(message)
                .into_any_element()
        };
        match &self.ran {
            Ran::Nothing => line(t(&msg!("databases-notRun"), cx), p.text_faint),
            Ran::Waiting => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Ran::Failed(e) => line(t(&Msg::error(e), cx), p.danger),
            Ran::Changed { count, took } => {
                let time = Format::of(cx).duration(took.as_secs_f64() * 1000.0);
                line(
                    t(&msg!("databases-changed", count = *count, time = time), cx),
                    p.text,
                )
            }
            Ran::Rows { .. } => div()
                .id("database-rows")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_x_scroll()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .min_w_full()
                        .w(px(self.width))
                        .child(self.rows.clone()),
                )
                .scrollbar()
                .into_any_element(),
        }
    }

    fn main(&self, connection: &Connection, cx: &mut Context<Self>) -> AnyElement {
        let p = cx.global::<Theme>().palette;
        let draft = &connection.draft;
        let place = if draft.kind == Kind::Sqlite {
            draft.database.clone()
        } else {
            format!("{}@{}:{}", draft.user, draft.host, draft.port)
        };
        let access = if draft.writable {
            msg!("databases-canChange")
        } else {
            msg!("databases-onlyReads")
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(div().min_w_0().truncate().child(place))
                    .child("·")
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if draft.writable { p.warning } else { p.text_muted })
                            .child(t(&access, cx)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(170.0))
                    .mx(px(16.0))
                    .border_1()
                    .border_color(p.border)
                    .rounded(px(6.0))
                    .overflow_hidden()
                    .child(self.sql.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(10.0))
                    .child(
                        Button::new("database-run", msg!("databases-run"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(IconName::Play)
                            .loading(matches!(self.ran, Ran::Waiting))
                            .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
                    )
                    .children(self.summary(cx).map(|summary| {
                        div()
                            .id("database-summary")
                            .accessible(Role::Status, summary.clone())
                            .text_size(text_px(text::SM.size))
                            .text_color(p.text_muted)
                            .child(summary)
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(p.border)
                    .child(self.answer(cx)),
            )
            .into_any_element()
    }

    fn nothing(cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .child(
                EmptyState::new(Page::Databases.icon(), msg!("databases-empty"))
                    .description(msg!("databases-emptyHint"))
                    .action(
                        Button::new("database-first", msg!("databases-new"))
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for DatabasesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match (&self.connections, self.current().cloned()) {
            (None, _) => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            (Some(Err(e)), _) => EmptyState::new(Page::Databases.icon(), Msg::error(e)).into_any_element(),
            (Some(Ok(_)), None) => Self::nothing(cx),
            (Some(Ok(_)), Some(connection)) => div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(self.sidebar(cx))
                .child(self.main(&connection, cx))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                ViewHeader::new(Page::Databases.icon(), Page::Databases.label())
                    .description(msg!("databases-about")),
            )
            .child(content)
            .children(self.form.as_ref().map(|(f, _)| f.clone()))
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_sorted_as_numbers() {
        assert!(matches!(sort_key(Some(&"10".into())), SortKey::Number(_)));
        assert!(matches!(sort_key(Some(&"NaN".into())), SortKey::Text(_)));
        assert!(matches!(sort_key(None), SortKey::Text(_)));
    }
}
