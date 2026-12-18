//! End-to-end checks of the interface layer: a virtualised list of 10,000
//! items found by role and name in the accessibility tree, clicked, and
//! driven by the keyboard, without a visible window.

use std::cell::Cell;
use std::rc::Rc;

use crate::scale::px;
use gpui::{
    Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, TestAppContext, Window, div, uniform_list,
};

use crate::a11y::{Accessible, announcer};
use crate::testing::{self, Tree};
use crate::theme::Theme;

const ITEMS: usize = 10_000;

struct Catalogue {
    selected: Option<usize>,
    rendered: Rc<Cell<usize>>,
    focus: FocusHandle,
}

impl Catalogue {
    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "down" {
            self.selected = Some(self.selected.map_or(0, |i| (i + 1).min(ITEMS - 1)));
            cx.notify();
        }
    }
}

impl Render for Catalogue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let rendered = self.rendered.clone();
        let selected = self.selected;
        let status = selected.map_or_else(String::new, |i| format!("Project {i} selected"));
        div()
            .id("catalogue")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(theme.palette.bg)
            .child(announcer(status))
            .child(
                div()
                    .id("projects-list")
                    .accessible(Role::List, "Projects")
                    .size_full()
                    .child(
                        uniform_list(
                            "projects",
                            ITEMS,
                            cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                                rendered.set(rendered.get() + range.len());
                                range
                                    .map(|i| {
                                        div()
                                            .id(i)
                                            .accessible(Role::ListItem, format!("Project {i}"))
                                            .aria_selected(selected == Some(i))
                                            .h(px(30.0))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.selected = Some(i);
                                                cx.notify();
                                            }))
                                            .child(format!("Project {i}"))
                                    })
                                    .collect()
                            }),
                        )
                        .size_full(),
                    ),
            )
    }
}

#[gpui::test]
fn a_large_list_is_virtualised_accessible_and_clickable(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::default()));
    let rendered = Rc::new(Cell::new(0));
    let counter = rendered.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Catalogue {
            selected: None,
            rendered: counter,
            focus,
        }
    });
    let tree = Tree::capture(cx);
    let rows = tree.names(Role::ListItem);
    // Only the rows on screen exist: a 1080 px tall window shows ~36 of them.
    assert!(!rows.is_empty() && rows.len() < 100, "{} rows drawn", rows.len());
    assert!(rendered.get() < 200, "{} rows built", rendered.get());
    assert!(tree.find(Role::List, "Projects").is_some());
    assert!(tree.find(Role::ListItem, "Project 0").is_some());
    assert!(
        tree.find(Role::ListItem, "Project 5000").is_none(),
        "off-screen rows are not built"
    );

    assert!(testing::click(cx, Role::ListItem, "Project 3"));
    assert_eq!(view.read_with(cx, |v, _| v.selected), Some(3));
    let tree = Tree::capture(cx);
    assert_eq!(
        tree.find(Role::ListItem, "Project 3")
            .map(|n| n.aria["selected"].clone()),
        Some(serde_json::json!(true))
    );
    assert!(
        tree.find(Role::Status, "Project 3 selected").is_some(),
        "the change is announced"
    );

    testing::keys(cx, "down down");
    assert_eq!(view.read_with(cx, |v, _| v.selected), Some(5));
}
