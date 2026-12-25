//! Sections that open and close: one alone (`Collapsible`), or a list where
//! one at most is open (`Accordion`). The view keeps what is open. Keyboard:
//! Tab to a title, Enter or Space to open and close it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};

type OnToggle = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type OnChange = Rc<dyn Fn(Option<SharedString>, &mut Window, &mut App)>;

/// A title that shows or hides what is below it.
#[derive(IntoElement)]
pub struct Collapsible {
    id: ElementId,
    title: Text,
    open: bool,
    content: Option<AnyElement>,
    on_toggle: Option<OnToggle>,
}

impl std::fmt::Debug for Collapsible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collapsible")
            .field("id", &self.id)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl Collapsible {
    /// A section titled `title`, open or closed.
    pub fn new(id: impl Into<ElementId>, title: impl Into<Text>, open: bool) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            open,
            content: None,
            on_toggle: None,
        }
    }

    /// What it shows when open (dropped when closed).
    #[must_use]
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// Told of the new state asked for.
    #[must_use]
    pub fn on_toggle(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Collapsible {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let title = tr(&self.title, cx);
        let open = self.open;
        let head = text_size(
            div()
                .id(self.id)
                .accessible(Role::Button, title.clone())
                .aria_expanded(open)
                .tab_index(0)
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(nexora_ui::scale::row(30.0)))
                .px(px(8.0))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(crate::style::transparent())
                .cursor_pointer()
                .hover(|s| s.bg(theme.palette.surface_hover))
                .focus_visible(|s| s.border_color(ring(&theme))),
            text::SM,
        )
        .when_some(self.on_toggle, |d, toggle| {
            d.on_click(move |_, window, cx| toggle(!open, window, cx))
        })
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(IconSize::Sm)
            .color(theme.palette.text_muted),
        )
        .child(div().flex_1().min_w_0().truncate().child(title));
        div()
            .flex()
            .flex_col()
            .child(head)
            .when_some(self.content.filter(|_| open), |d, content| {
                // Aligned with the title, after the arrow.
                d.child(
                    div()
                        .pl(px(29.0))
                        .pr(px(8.0))
                        .pt(px(4.0))
                        .pb(px(10.0))
                        .child(content),
                )
            })
    }
}

/// A section of an [`Accordion`].
struct Section {
    id: SharedString,
    title: Text,
    content: AnyElement,
}

/// Sections under each other, one open at most.
#[derive(IntoElement)]
pub struct Accordion {
    id: SharedString,
    label: Text,
    open: Option<SharedString>,
    sections: Vec<Section>,
    on_change: Option<OnChange>,
}

impl std::fmt::Debug for Accordion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Accordion")
            .field("id", &self.id)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl Accordion {
    /// A list named `label` (for screen readers), with the section `open`.
    pub fn new(id: impl Into<SharedString>, label: impl Into<Text>, open: Option<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            open,
            sections: Vec::new(),
            on_change: None,
        }
    }

    /// Adds a section.
    #[must_use]
    pub fn section(
        mut self,
        id: impl Into<SharedString>,
        title: impl Into<Text>,
        content: impl IntoElement,
    ) -> Self {
        self.sections.push(Section {
            id: id.into(),
            title: title.into(),
            content: content.into_any_element(),
        });
        self
    }

    /// Told of the section to open; `None`: close them all.
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(Option<SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Accordion {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let Self {
            id,
            label,
            open,
            sections,
            on_change,
        } = self;
        let rows = sections.into_iter().enumerate().map(|(i, section)| {
            let shown = open.as_ref() == Some(&section.id);
            let key = SharedString::from(format!("{id}-{}", section.id));
            let mut row = Collapsible::new(key, section.title, shown).content(section.content);
            if let Some(change) = on_change.clone() {
                let asked = section.id;
                row = row.on_toggle(move |on, window, cx| change(on.then(|| asked.clone()), window, cx));
            }
            div()
                .p(px(2.0))
                .when(i > 0, |d| d.border_t_1().border_color(theme.palette.border))
                .child(row)
        });
        div()
            .id(id.clone())
            .accessible(Role::Group, tr(&label, cx))
            .flex()
            .flex_col()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(theme.palette.border)
            .children(rows)
    }
}
