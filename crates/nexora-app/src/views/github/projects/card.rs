//! The card chosen: what it is, and its fields to change.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::clock::civil_from_days;
use nexora_github::{BoardField, Card, CardKind, CardValue, FieldKind, parse_day};
use nexora_i18n::{Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::date::{DateChanged, DatePicker};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::{icon, options, origin, shown_value, title};

/// What the panel asks for.
#[derive(Clone, Debug)]
pub(super) enum PanelEvent {
    /// It is closed.
    Close,
    /// The issue or the pull request is to be read.
    Read(String, u64),
    /// Another value for a field.
    Set(String, Option<CardValue>),
    /// The card is put away.
    Archive,
    /// The card is taken off the board.
    Remove,
}

/// How a field is changed.
enum Editor {
    Choice(Entity<Select>),
    Date(Entity<DatePicker>),
    /// A text or a number, saved by a button.
    Typed(Entity<TextField>),
}

/// The card chosen.
pub(super) struct CardPanel {
    card: Card,
    fields: Vec<(BoardField, Editor)>,
    can_write: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CardPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CardPanel").finish_non_exhaustive()
    }
}

impl EventEmitter<PanelEvent> for CardPanel {}

/// The day a value holds.
fn day(value: Option<&CardValue>) -> Option<i64> {
    match value {
        Some(CardValue::Date(day)) => parse_day(day),
        _ => None,
    }
}

/// The text of a value, as it is typed.
fn typed(value: Option<&CardValue>) -> String {
    match value {
        Some(CardValue::Text(text)) => text.clone(),
        Some(CardValue::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// What was typed; an error when it is not a number.
fn read(kind: FieldKind, text: &str) -> Result<Option<CardValue>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if kind != FieldKind::Number {
        return Ok(Some(CardValue::Text(text.into())));
    }
    let number = text.replace(',', ".").parse::<f64>();
    let number = number.ok().filter(|n| n.is_finite());
    number.map(|n| Some(CardValue::Number(n))).ok_or(())
}

impl CardPanel {
    pub(super) fn new(
        card: Card,
        fields: Vec<BoardField>,
        can_write: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let fields = fields
            .into_iter()
            .map(|field| {
                let value = card.values.get(&field.id);
                let (id, name) = (field.id.clone(), Text::data(field.name.clone()));
                let editor = match field.kind {
                    FieldKind::Choice | FieldKind::Iteration => {
                        let chosen = value.and_then(CardValue::chosen).unwrap_or_default().to_string();
                        let key = format!("github-card-{id}");
                        let select =
                            cx.new(|cx| Select::new(key, name, options(&field), Some(chosen.into()), cx));
                        let iteration = field.kind == FieldKind::Iteration;
                        subscriptions.push(cx.subscribe(
                            &select,
                            move |_: &mut Self, _, e: &SelectChanged, cx| {
                                let value = (!e.0.is_empty()).then(|| {
                                    if iteration {
                                        CardValue::Iteration(e.0.to_string())
                                    } else {
                                        CardValue::Choice(e.0.to_string())
                                    }
                                });
                                cx.emit(PanelEvent::Set(id.clone(), value));
                            },
                        ));
                        Editor::Choice(select)
                    }
                    FieldKind::Date => {
                        let day = day(value);
                        let picker = cx.new(|cx| DatePicker::new(format!("github-card-{id}"), name, day, cx));
                        subscriptions.push(cx.subscribe(
                            &picker,
                            move |_: &mut Self, _, e: &DateChanged, cx| {
                                let day = e.0.map(|day| {
                                    let (y, m, d) = civil_from_days(day);
                                    CardValue::Date(format!("{y:04}-{m:02}-{d:02}"))
                                });
                                cx.emit(PanelEvent::Set(id.clone(), day));
                            },
                        ));
                        Editor::Date(picker)
                    }
                    FieldKind::Text | FieldKind::Number => {
                        let input = cx.new(|cx| {
                            let mut input = TextField::new(name, Text::data(""), window, cx);
                            input.load_text(&typed(value), window, cx);
                            input
                        });
                        subscriptions
                            .push(cx.subscribe(&input, |_: &mut Self, _, _: &Changed, cx| cx.notify()));
                        let kind = field.kind;
                        subscriptions.push(cx.subscribe(
                            &input,
                            move |_: &mut Self, input, _: &Submitted, cx| {
                                if let Ok(value) = read(kind, input.read(cx).text(cx)) {
                                    cx.emit(PanelEvent::Set(id.clone(), value));
                                }
                            },
                        ));
                        Editor::Typed(input)
                    }
                };
                (field, editor)
            })
            .collect();
        Self {
            card,
            fields,
            can_write,
            _subscriptions: subscriptions,
        }
    }

    /// The card.
    pub(super) fn id(&self) -> &str {
        &self.card.id
    }

    /// The card is now `card`: its field `id` shows it, the others keep what
    /// is being typed.
    pub(super) fn follow(&mut self, card: Card, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let value = card.values.get(id);
        if let Some((_, editor)) = self.fields.iter().find(|(f, _)| f.id == id) {
            match editor {
                Editor::Choice(select) => {
                    let chosen = value.and_then(CardValue::chosen).unwrap_or_default();
                    let chosen = chosen.to_string().into();
                    select.update(cx, |s, cx| s.set_value(Some(chosen), cx));
                }
                Editor::Date(picker) => {
                    let day = day(value);
                    picker.update(cx, |p, cx| p.set_value(day, cx));
                }
                Editor::Typed(input) => {
                    let text = typed(value);
                    if input.read(cx).text(cx) != text {
                        input.update(cx, |f, cx| f.load_text(&text, window, cx));
                    }
                }
            }
        }
        self.card = card;
        cx.notify();
    }

    /// The panel already shows `card` as it is.
    pub(super) fn shows(&self, card: &Card) -> bool {
        self.card == *card
    }

    fn field(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let (field, editor) = &self.fields[i];
        let name = Text::data(field.name.clone());
        if !self.can_write {
            let value = self.card.values.get(&field.id);
            let value = value.map_or_else(|| "—".into(), |v| shown_value(field, v, cx));
            return Field::new(name, div().child(value)).into_any_element();
        }
        match editor {
            Editor::Choice(select) => Field::new(name, select.clone()).into_any_element(),
            Editor::Date(picker) => Field::new(name, picker.clone()).into_any_element(),
            Editor::Typed(input) => {
                let value = read(field.kind, input.read(cx).text(cx));
                let changed = value.as_ref().map(Option::as_ref) != Ok(self.card.values.get(&field.id));
                let (id, wrong) = (field.id.clone(), value.is_err());
                let row = div()
                    .flex()
                    .gap(px(6.0))
                    .child(div().flex_1().min_w_0().child(input.clone()))
                    .when(changed, |d| {
                        d.child(
                            Button::new(("github-card-save", i), msg!("github-boards-save"))
                                .size(ButtonSize::Sm)
                                .disabled(wrong)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    if let Ok(value) = value.clone() {
                                        cx.emit(PanelEvent::Set(id.clone(), value));
                                    }
                                })),
                        )
                    });
                Field::new(name, row).into_any_element()
            }
        }
    }
}

impl Render for CardPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let card = &self.card;
        let subject = (card.repository.clone(), card.number);
        let readable = matches!(card.kind, CardKind::Issue | CardKind::Pull);
        let fields: Vec<AnyElement> = (0..self.fields.len()).map(|i| self.field(i, cx)).collect();
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(text_px(text::SM.size))
            .text_color(p.text_muted)
            .child(Icon::new(icon(&self.card)).size(IconSize::Sm).color(p.text_muted))
            .child(div().flex_1().min_w_0().truncate().child(origin(&self.card, cx)))
            .child(
                IconButton::new("github-card-close", IconName::X, msg!("github-boards-close"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close))),
            );
        let content = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(14.0))
            .child(head)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title(&self.card, cx)),
            )
            .when(readable, |d| {
                d.child(
                    div().flex().child(
                        Button::new("github-card-read", msg!("github-boards-read"))
                            .size(ButtonSize::Sm)
                            .icon(IconName::ArrowRight)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(PanelEvent::Read(subject.0.clone(), subject.1));
                            })),
                    ),
                )
            })
            .children(fields)
            .when(!self.can_write, |d| {
                d.child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(p.text_faint)
                        .child(t(&msg!("github-boards-readOnly"), cx)),
                )
            })
            .when(self.can_write, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(6.0))
                        .pt(px(6.0))
                        .child(
                            Button::new("github-card-archive", msg!("github-boards-archive"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .icon(IconName::Archive)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Archive))),
                        )
                        .child(
                            Button::new("github-card-remove", msg!("github-boards-removeAction"))
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .icon(IconName::Trash2)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Remove))),
                        ),
                )
            });
        div()
            .id("github-card")
            .size_full()
            .overflow_y_scroll()
            .child(content)
            .scrollbar()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_becomes_a_value() {
        assert_eq!(read(FieldKind::Number, " 1,5 "), Ok(Some(CardValue::Number(1.5))));
        assert_eq!(read(FieldKind::Number, "many"), Err(()));
        assert_eq!(read(FieldKind::Text, "  "), Ok(None));
        assert_eq!(read(FieldKind::Text, "a"), Ok(Some(CardValue::Text("a".into()))));
    }
}
