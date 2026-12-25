//! The gallery of the dashboard: the widgets that are not shown, each with
//! what it looks like and what it is for. A click adds one at the end, a
//! drag puts it in its place.

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, relative,
};
use nexora_i18n::msg;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::icon::{Icon, IconSize};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use super::layout::Kind;
use super::{Dashboard, DraggedWidget};

/// Its width, in pixels.
pub(super) const WIDTH: f32 = 292.0;

/// The outline of a widget: what its content looks like, without a word.
fn outline(kind: Kind, theme: &Theme) -> impl IntoElement + use<> {
    let p = theme.palette;
    let bar = move |width: f32, strong: bool| {
        div()
            .h(px(4.0))
            .w(relative(width))
            .rounded_full()
            .bg(if strong { p.border_strong } else { p.border })
    };
    let dot = move |color: gpui::Hsla| div().flex_none().size(px(6.0)).rounded_full().bg(color);
    let muted: gpui::Hsla = p.border_strong.into();
    let marks: [gpui::Hsla; 3] = match kind {
        Kind::GitAttention => [p.danger.into(), p.warning.into(), p.success.into()],
        Kind::GitHub => [p.danger.into(), p.success.into(), p.success.into()],
        Kind::Tasks => [p.danger.into(), p.warning.into(), muted],
        Kind::Terminals => [p.success.into(), p.success.into(), muted],
        Kind::Favorites | Kind::PinnedNotes => [theme.accent.color.into(); 3],
        _ => [muted; 3],
    };
    let tiles = matches!(kind, Kind::Shortcuts);
    div()
        .flex()
        .flex_none()
        .w(px(72.0))
        .h(px(52.0))
        .p(px(8.0))
        .gap(px(6.0))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(p.border)
        .bg(p.bg)
        .map(|d| {
            if tiles {
                d.flex_wrap().children((0..6).map(|_| {
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded(px(radius::SM))
                        .bg(p.border_strong)
                }))
            } else {
                d.flex_col().justify_center().children(
                    marks
                        .into_iter()
                        .zip([0.9, 0.65, 0.8])
                        .enumerate()
                        .map(|(i, (color, width))| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(dot(color))
                                .child(div().flex_1().child(bar(width, i == 0)))
                        }),
                )
            }
        })
}

impl Dashboard {
    fn card(kind: Kind, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme.palette;
        let title = t(&kind.title(), cx);
        let about = t(&kind.about(), cx);
        let preview = title.clone();
        div()
            .id(SharedString::from(format!("gallery-{}", kind.id())))
            .accessible(Role::Button, title.clone())
            .aria_description(about.clone())
            .tab_index(0)
            .flex()
            .flex_none()
            .gap(px(10.0))
            .p(px(8.0))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_subtle)
            .cursor_pointer()
            .hover(|s| s.bg(p.surface_hover).border_color(p.border_strong))
            .focus_visible(|s| s.border_color(theme.accent.color))
            .child(outline(kind, theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(Icon::new(kind.icon()).size(IconSize::Xs).color(p.text_muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(text_px(text::SM.size))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(about),
                    ),
            )
            .on_drag(
                DraggedWidget(kind),
                nexora_ui::dnd::label_preview(move |_: &DraggedWidget| preview.clone()),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.edit(|l| l.add(kind), cx)))
    }

    /// The panel at the right of the grid.
    pub(super) fn gallery(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let title = t(&msg!("views-dashboard-gallery"), cx);
        let mut missing = self.layout.missing();
        missing.retain(|k| crate::extensions::offers(nexora_plugins::Point::Widget, k.id(), cx));
        let all_shown = missing.is_empty();
        let cards: Vec<_> = missing
            .into_iter()
            .map(|kind| Self::card(kind, &theme, cx).into_any_element())
            .collect();
        div()
            .id("dashboard-gallery")
            .accessible(Role::Group, title.clone())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .border_l_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pl(px(12.0))
                    .pr(px(8.0))
                    .py(px(8.0))
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(
                        IconButton::new("gallery-close", IconName::X, msg!("views-dashboard-galleryClose"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.gallery = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .px(px(12.0))
                    .pb(px(8.0))
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(t(
                        &if all_shown {
                            msg!("views-dashboard-galleryEmpty")
                        } else {
                            msg!("views-dashboard-galleryHint")
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .id("dashboard-gallery-list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .pb(px(12.0))
                    .overflow_y_scroll()
                    .children(cards)
                    .scrollbar(),
            )
    }
}
