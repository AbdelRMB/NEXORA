//! A snippet as it is read: its code, where it is filed, and the button
//! that copies it.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_snippets::Snippet;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Rgb, Theme, text};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::feedback::{Badge, Tag};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::{Next, SnippetsView, copy, language_name, run};

impl SnippetsView {
    pub(super) fn set_favorite(&self, id: &str, favorite: bool, cx: &mut Context<Self>) {
        let (snippets, id) = (self.snippets.clone(), id.to_string());
        run(move || snippets.set_favorite(&id, favorite), cx);
    }

    fn head(
        snippet: &Rc<Snippet>,
        alone: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let favorite = snippet.favorite;
        let (starred, edited, more, copied) = (
            snippet.id.clone(),
            snippet.id.clone(),
            snippet.id.clone(),
            snippet.clone(),
        );
        let star = IconButton::new(
            "snippet-favorite",
            IconName::Star,
            if favorite {
                msg!("snippets-unfavorite")
            } else {
                msg!("snippets-favorite")
            },
        );
        let star = if favorite {
            star.color(theme.palette.warning.into())
        } else {
            star
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(44.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(alone, |d| {
                d.child(
                    IconButton::new("snippet-back", IconName::ArrowLeft, msg!("snippets-back"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.opened = None;
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(snippet.title.clone()),
            )
            .child(
                star.size(ButtonSize::Sm)
                    .pressed(favorite)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_favorite(&starred, !favorite, cx))),
            )
            .child(
                IconButton::new("snippet-edit", IconName::Pencil, msg!("snippets-edit"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let draft = this.draft_of(&edited);
                        this.go_next(Next::Edit(Some(edited.clone()), draft), window, cx);
                    })),
            )
            .child(
                IconButton::new("snippet-more", IconName::MoreHorizontal, msg!("snippets-actions"))
                    .size(ButtonSize::Sm)
                    .no_tooltip()
                    .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                        let at = e.position();
                        this.open_snippet_menu(more.clone(), at, window, cx);
                    })),
            )
            .child(
                Button::new("snippet-copy", msg!("snippets-copy"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Copy)
                    .on_click(
                        cx.listener(move |this, _, window, cx| copy(&this.snippets, &copied, window, cx)),
                    ),
            )
    }

    fn filing(&self, snippet: &Snippet, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = theme.palette;
        let place = |icon: IconName, name: String| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(Icon::new(icon).size(IconSize::Sm).color(p.text_faint))
                .child(name)
        };
        let category = snippet.category_id.as_ref().and_then(|id| {
            let found = self.catalogue.categories.iter().find(|c| c.id == *id)?;
            Some(place(IconName::Folder, found.name.clone()))
        });
        let project = snippet.project_id.as_ref().and_then(|id| {
            let found = self.catalogue.projects.iter().find(|(p, _)| p == id)?;
            Some(place(IconName::FolderGit2, found.1.clone()))
        });
        let tags: Vec<_> = snippet
            .tags
            .iter()
            .map(|tag| {
                Tag::new(
                    SharedString::from(format!("shown-tag-{}", tag.id)),
                    Text::data(tag.name.clone()),
                )
                .color(Rgb::parse(&tag.color))
            })
            .collect();
        let used = snippet.used_at.filter(|_| snippet.uses > 0).map(|at| {
            div()
                .flex()
                .gap(px(4.0))
                .text_color(p.text_faint)
                .child(t(&msg!("snippets-uses", count = snippet.uses), cx))
                .child("·")
                .child(RelativeTime::new("snippet-used", at).now(now_millis()))
        });
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.0))
            .gap_y(px(6.0))
            .text_size(text_px(text::XS.size))
            .text_color(p.text_muted)
            .child(Badge::new(language_name(&snippet.language)))
            .children(category)
            .children(project)
            .children(tags)
            .children(used)
    }

    pub(super) fn detail(
        &self,
        snippet: &Rc<Snippet>,
        alone: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme.palette;
        let description = (!snippet.description.is_empty()).then(|| {
            div()
                .flex_none()
                .text_size(text_px(text::SM.size))
                .text_color(p.text)
                .child(snippet.description.clone())
        });
        let rest = (self.hidden > 0).then(|| {
            div()
                .flex_none()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(t(&msg!("snippets-moreLines", count = self.hidden), cx))
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(Self::head(snippet, alone, theme, cx))
            .child(
                div()
                    // Each snippet is read from its start.
                    .id(SharedString::from(format!("snippet-shown-{}", snippet.id)))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .overflow_y_scroll()
                    .child(self.filing(snippet, theme, cx))
                    .children(description)
                    .child(div().flex_none().child(self.code.clone()))
                    .children(rest)
                    .scrollbar(),
            )
            .into_any_element()
    }
}
