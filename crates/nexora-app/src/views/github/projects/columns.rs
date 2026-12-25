//! A board as columns, one for each option of a field. A card dropped on a
//! column takes its option.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_github::{Board, BoardField, Card, CardValue, FieldKind};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::feedback::{Badge, EmptyState};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::{ProjectsView, icon, origin, shown_value, title};

/// Cards drawn in a column before the rest is asked for.
pub(super) const CARDS: usize = 60;
/// Width of a column.
const COLUMN_WIDTH: f32 = 270.0;

/// A card being dragged.
#[derive(Clone, Debug)]
struct DraggedCard {
    id: String,
    title: SharedString,
}

/// A column: its option (empty for the cards without one) and its name.
struct Head {
    option: String,
    name: SharedString,
    colour: Option<gpui::Hsla>,
}

/// The colour GitHub gives to an option.
fn colour(name: &str, theme: &Theme) -> Option<gpui::Hsla> {
    let p = theme.palette;
    Some(gpui::Hsla::from(match name {
        "GREEN" => p.success,
        "YELLOW" | "ORANGE" => p.warning,
        "RED" | "PINK" => p.danger,
        "BLUE" => p.info,
        "PURPLE" => theme.accent.color,
        "GRAY" => p.text_faint,
        _ => return None,
    }))
}

impl ProjectsView {
    fn card(
        &self,
        i: usize,
        card: &Card,
        board: &Board,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let accent = theme.accent.color;
        let ring = nexora_widgets::style::ring(theme);
        let open = self.panel.as_ref();
        let open = open.is_some_and(|(panel, _)| panel.read(cx).id() == card.id);
        let name = title(card, cx);
        let dragged = DraggedCard {
            id: card.id.clone(),
            title: name.clone(),
        };
        // The column already says the value of its field.
        let fields = board.fields.iter().filter(|f| Some(&f.id) != self.group.as_ref());
        let facts: Vec<Badge> = fields
            .filter_map(|f| card.values.get(&f.id).map(|v| shown_value(f, v, cx)))
            .filter(|v| !v.is_empty())
            .take(4)
            .map(|v| Badge::new(Text::data(v)))
            .collect();
        let id = card.id.clone();
        div()
            .id(("github-board-card", i))
            .accessible(Role::Button, name.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.0))
            .p(px(10.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(if open { accent } else { p.border })
            .bg(p.bg_elevated)
            .cursor_pointer()
            .hover(|s| s.border_color(p.border_strong))
            .focus_visible(move |s| s.border_color(ring))
            .on_click(cx.listener(move |this, _, window, cx| this.open_card(&id, window, cx)))
            .when(self.can_write(), |d| {
                d.on_drag(
                    dragged,
                    nexora_ui::dnd::label_preview(|d: &DraggedCard| d.title.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(Icon::new(icon(card)).size(IconSize::Sm).color(p.text_muted))
                    .child(div().min_w_0().truncate().child(origin(card, cx))),
            )
            .child(
                div()
                    .text_size(text_px(text::SM.size))
                    .line_clamp(3)
                    .text_ellipsis()
                    .when(card.closed, |d| d.text_color(p.text_faint))
                    .child(name),
            )
            .when(!facts.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(px(4.0)).children(facts))
            })
            .into_any_element()
    }

    fn column(
        &self,
        at: usize,
        head: Head,
        cards: &[(usize, &Card)],
        board: &Board,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let accent = theme.accent.color;
        let count = cards.len();
        let drawn: Vec<AnyElement> = cards
            .iter()
            .take(self.shown)
            .map(|(i, card)| self.card(*i, card, board, theme, cx))
            .collect();
        let more = (count > self.shown).then(|| {
            Button::new(
                ("github-board-more", at),
                msg!("tasks-more", count = count - self.shown),
            )
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .on_click(cx.listener(|this, _, _, cx| {
                this.shown += CARDS;
                cx.notify();
            }))
        });
        let option = head.option;
        div()
            .id(("github-board-column", at))
            .accessible(Role::Group, head.name.clone())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(COLUMN_WIDTH))
            .h_full()
            .min_h_0()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_subtle)
            .drag_over::<DraggedCard>(move |s, _, _, _| s.border_color(accent))
            .on_drop(cx.listener(move |this, dragged: &DraggedCard, window, cx| {
                this.drop_card(&dragged.id, &option, window, cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(36.0))
                    .gap(px(6.0))
                    .px(px(10.0))
                    .text_size(text_px(text::SM.size))
                    .children(
                        head.colour
                            .map(|colour| div().flex_none().size(px(8.0)).rounded(px(4.0)).bg(colour)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(head.name),
                    )
                    .child(div().text_color(p.text_faint).child(count.to_string())),
            )
            .child(
                div()
                    .id(("github-board-cards", at))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .pb(px(8.0))
                    .overflow_y_scroll()
                    // Measured without anything, the area would seem to scroll.
                    .when(drawn.is_empty(), |d| d.child(div()))
                    .children(drawn)
                    .children(more)
                    .scrollbar(),
            )
            .into_any_element()
    }

    /// A card takes the option of the column it was dropped on.
    fn drop_card(&mut self, id: &str, option: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(field) = self.grouped() else { return };
        let value = (!option.is_empty()).then(|| match field.kind {
            FieldKind::Iteration => CardValue::Iteration(option.into()),
            _ => CardValue::Choice(option.into()),
        });
        let field = field.id.clone();
        self.set_value(id, &field, value, window, cx);
    }

    /// The columns, side by side; they scroll when they do not fit.
    pub(super) fn columns(&self, board: &Board, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(field) = self.grouped() else {
            return div()
                .p(px(16.0))
                .child(EmptyState::new(
                    IconName::LayoutDashboard,
                    msg!("github-boards-noColumn"),
                ))
                .into_any_element();
        };
        let columns: Vec<AnyElement> = heads(field, theme, t(&msg!("github-boards-none"), cx))
            .into_iter()
            .map(|head| {
                let cards = in_column(board, field, &head.option);
                (head, cards)
            })
            // Without cards, this column says nothing.
            .filter(|(head, cards)| !head.option.is_empty() || !cards.is_empty())
            .enumerate()
            .map(|(at, (head, cards))| self.column(at, head, &cards, board, theme, cx))
            .collect();
        div()
            .id("github-board")
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(10.0))
            .p(px(12.0))
            .overflow_x_scroll()
            .children(columns)
            .scrollbar()
            .into_any_element()
    }
}

fn heads(field: &BoardField, theme: &Theme, none: SharedString) -> Vec<Head> {
    let first = Head {
        option: String::new(),
        name: none,
        colour: None,
    };
    std::iter::once(first)
        .chain(field.options.iter().map(|o| Head {
            option: o.id.clone(),
            name: o.name.clone().into(),
            colour: colour(&o.color, theme),
        }))
        .collect()
}

/// The cards of a column, with their place on the board. A card whose
/// option is gone has none.
fn in_column<'a>(board: &'a Board, field: &BoardField, option: &str) -> Vec<(usize, &'a Card)> {
    let known = |id: &&str| field.options.iter().any(|o| o.id == *id);
    let cards = board.cards.iter().enumerate();
    cards
        .filter(|(_, c)| {
            let chosen = c.values.get(&field.id).and_then(CardValue::chosen);
            chosen.filter(known).unwrap_or_default() == option
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_github::FieldOption;

    #[test]
    fn every_card_is_in_one_column() {
        let field = BoardField {
            id: "F".into(),
            name: "Status".into(),
            kind: FieldKind::Choice,
            options: vec![FieldOption {
                id: "todo".into(),
                ..FieldOption::default()
            }],
        };
        let card = |option: Option<&str>| Card {
            values: option
                .map(|o| ("F".to_string(), CardValue::Choice(o.into())))
                .into_iter()
                .collect(),
            ..Card::default()
        };
        let board = Board {
            cards: vec![card(None), card(Some("todo")), card(Some("gone"))],
            ..Board::default()
        };
        let places = |option| {
            let cards = in_column(&board, &field, option);
            cards.iter().map(|(i, _)| *i).collect::<Vec<_>>()
        };
        assert_eq!(places(""), [0, 2]);
        assert_eq!(places("todo"), [1]);
    }
}
