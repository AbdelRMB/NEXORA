//! The requests of the project, by folder.

use std::ops::Range;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::msg;
use nexora_requests::Request;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, text};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::RequestsView;

/// A line of the list: the start of a folder, or a request by its place.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Folder(String),
    Request(usize),
}

/// The requests without a folder first, then each folder: their order, even
/// when one was just moved.
fn lines(requests: &[Request]) -> Vec<Line> {
    let mut order: Vec<usize> = (0..requests.len()).collect();
    let folder = |i: usize| requests.get(i).map_or("", |r| r.draft.folder.as_str());
    order.sort_by(|a, b| {
        let key = |i: usize| (folder(i).to_lowercase(), folder(i).to_string());
        key(*a).cmp(&key(*b))
    });
    let mut out = Vec::with_capacity(requests.len());
    let mut last = "";
    for i in order {
        if folder(i) != last {
            last = folder(i);
            out.push(Line::Folder(last.to_string()));
        }
        out.push(Line::Request(i));
    }
    out
}

/// The colour of a method: what only reads, what writes, what removes.
fn method_color(method: &str, theme: &Theme) -> Rgb {
    let p = theme.palette;
    match method {
        "GET" | "HEAD" | "OPTIONS" => p.success,
        "DELETE" => p.danger,
        _ => p.warning,
    }
}

impl RequestsView {
    pub(super) fn sidebar(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let lines = lines(self.list());
        let count = lines.len();
        let rows = uniform_list(
            "requests-rows",
            count,
            cx.processor(move |view, range: Range<usize>, _, cx| {
                range
                    .filter_map(|i| lines.get(i).map(|line| view.line(i, line, cx)))
                    .collect::<Vec<_>>()
            }),
        )
        .size_full();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(260.0))
            .h_full()
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .child(
                        Button::new("requests-new", msg!("requests-new"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Secondary)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, _, window, cx| this.add_new(window, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .relative()
                            .child(
                                IconButton::new(
                                    "requests-import",
                                    IconName::Download,
                                    msg!("requests-import"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.import.update(cx, |m, cx| m.toggle(window, cx));
                                    },
                                )),
                            )
                            .child(self.import.clone()),
                    ),
            )
            .child(
                div()
                    .id("requests-list")
                    .accessible(Role::List, t(&msg!("requests-list"), cx))
                    .flex_1()
                    .min_h_0()
                    .child(rows),
            )
            .into_any_element()
    }

    fn line(&self, i: usize, line: &Line, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let row = div()
            .id(("request-line", i))
            .flex()
            .items_center()
            .w_full()
            .h(px(nexora_ui::scale::row(30.0)))
            .px(px(12.0))
            .gap(px(8.0))
            .text_size(text_px(text::SM.size));
        match line {
            Line::Folder(name) => row
                .accessible(Role::Heading, name.clone())
                .text_size(text_px(text::XS.size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_muted)
                .child(div().min_w_0().truncate().child(name.clone()))
                .into_any_element(),
            Line::Request(at) => {
                let Some(request) = self.list().get(*at) else {
                    return row.into_any_element();
                };
                let draft = &request.draft;
                let open = self.opened.as_ref() == Some(&request.id);
                let id = request.id.clone();
                row.accessible(Role::Button, format!("{} {}", draft.method, draft.name))
                    .cursor_pointer()
                    .when(open, |d| d.bg(p.surface_hover))
                    .when(!open, |d| d.hover(move |s| s.bg(p.surface_hover)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open(&id, window, cx)))
                    .child(
                        div()
                            .w(px(56.0))
                            .flex_none()
                            .font(nexora_ui::fonts::mono())
                            .text_size(text_px(text::XS.size))
                            .text_color(method_color(&draft.method, &theme))
                            .child(draft.method.clone()),
                    )
                    .child(div().min_w_0().truncate().child(draft.name.clone()))
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use nexora_requests::{Draft, Request};

    use super::{Line, lines};

    #[test]
    fn folders_come_after_what_has_none() {
        let of = |folder: &str| Request {
            draft: Draft {
                folder: folder.into(),
                ..Draft::default()
            },
            ..Request::default()
        };
        assert_eq!(
            lines(&[of("b"), of(""), of("A"), of("b")]),
            [
                Line::Request(1),
                Line::Folder("A".into()),
                Line::Request(2),
                Line::Folder("b".into()),
                Line::Request(0),
                Line::Request(3),
            ]
        );
    }
}
