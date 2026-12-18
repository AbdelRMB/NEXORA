//! Drag and drop: values dragged inside the window (a project onto a tag,
//! a tab to another place…) and files dropped from the Explorer.

use std::path::PathBuf;

use crate::scale::px;
use gpui::{
    App, Context, ExternalPaths, IntoElement, ParentElement, Pixels, Point, Render, SharedString, Styled,
    Window, div,
};

use crate::theme::Theme;

/// The files dropped on the window that are valid absolute paths (cleaned by
/// pathguard); anything else is ignored.
#[must_use]
pub fn dropped_paths(paths: &ExternalPaths) -> Vec<PathBuf> {
    paths
        .paths()
        .iter()
        .filter(|p| p.is_absolute())
        .filter_map(|p| p.to_str())
        .filter_map(|p| nexora_core::pathguard::clean(p).ok())
        .collect()
}

/// What follows the pointer during an internal drag: a short label.
#[derive(Debug)]
pub struct DragLabel(pub SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.try_global::<Theme>().cloned().unwrap_or_default();
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(crate::theme::radius::MD))
            .bg(theme.palette.bg_elevated)
            .border_1()
            .border_color(gpui::Hsla::from(theme.palette.border_strong))
            .text_color(theme.palette.text)
            .child(self.0.clone())
    }
}

/// The drag preview constructor of `on_drag`: a label (already translated).
pub fn label_preview<T>(
    label: impl Fn(&T) -> SharedString + 'static,
) -> impl Fn(&T, Point<Pixels>, &mut Window, &mut App) -> gpui::Entity<DragLabel> {
    move |value, _, _, cx| gpui::AppContext::new(cx, |_| DragLabel(label(value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        FileDropEvent, InteractiveElement, Modifiers, MouseButton, Role, StatefulInteractiveElement,
        TestAppContext,
    };

    use crate::a11y::Accessible;

    #[derive(Clone, Debug, PartialEq)]
    struct Project(usize);

    #[derive(Default)]
    struct Board {
        tagged: Vec<usize>,
        files: Vec<PathBuf>,
    }

    impl Render for Board {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("board")
                .size_full()
                .on_drop(
                    cx.listener(|this, paths: &ExternalPaths, _, _| this.files.extend(dropped_paths(paths))),
                )
                .child(
                    div()
                        .id("project")
                        .accessible(Role::ListItem, "Project 7")
                        .w(px(100.0))
                        .h(px(30.0))
                        .on_drag(
                            Project(7),
                            label_preview(|p: &Project| format!("Project {}", p.0).into()),
                        ),
                )
                .child(
                    div()
                        .id("tag")
                        .accessible(Role::Button, "Tag work")
                        .mt(px(200.0))
                        .w(px(100.0))
                        .h(px(30.0))
                        .on_drop(cx.listener(|this, p: &Project, _, _| this.tagged.push(p.0))),
                )
        }
    }

    #[gpui::test]
    fn values_and_files_are_dropped(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Board::default());
        cx.run_until_parked();
        let source = cx.debug_bounds("ListItem:Project 7").unwrap().center();
        let target = cx.debug_bounds("Button:Tag work").unwrap().center();
        cx.simulate_mouse_down(source, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            source + gpui::point(px(10.0), px(10.0)),
            MouseButton::Left,
            Modifiers::default(),
        );
        cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |b, _| b.tagged.clone()), [7]);

        let file = if cfg!(windows) {
            r"C:\dev\notes.txt"
        } else {
            "/dev/notes.txt"
        };
        let paths = ExternalPaths(
            [PathBuf::from(file), PathBuf::from("relative.txt")]
                .into_iter()
                .collect(),
        );
        let at = gpui::point(px(300.0), px(500.0));
        cx.simulate_event(FileDropEvent::Entered { position: at, paths });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        cx.run_until_parked();
        assert_eq!(
            view.read_with(cx, |b, _| b.files.clone()),
            [PathBuf::from(file)],
            "relative paths are ignored"
        );
    }
}
