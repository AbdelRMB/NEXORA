//! A field for a piece of code: the editor of the files without its margin,
//! coloured for its language, its lines wrapped. Escape gives the next Tab
//! back to the window, to leave the field with the keyboard.

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Styled, Subscription, Window, div,
};
use nexora_editor::Format;
use nexora_i18n::Text;
use nexora_ui::text_input::{Changed, Submitted};

use crate::editor::{Editor, EditorEvent};

/// The field.
pub struct CodeEditor {
    editor: Entity<Editor>,
    language: String,
    _changes: Subscription,
}

impl std::fmt::Debug for CodeEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeEditor")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Changed> for CodeEditor {}
impl EventEmitter<Submitted> for CodeEditor {}

impl Focusable for CodeEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl CodeEditor {
    /// A field named `name`, in `language`.
    pub fn new(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        language: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (name, placeholder) = (name.into(), placeholder.into());
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(name, window, cx).as_field(placeholder, cx);
            editor.open("", language, false, &Format::default(), cx);
            editor
        });
        let changes = cx.subscribe(&editor, |_, editor, e: &EditorEvent, cx| {
            if *e == EditorEvent::Changed {
                let text = editor.read(cx).text();
                cx.emit(Changed(text));
            }
        });
        Self {
            editor,
            language: language.to_string(),
            _changes: changes,
        }
    }

    /// The code.
    #[must_use]
    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text()
    }

    /// Replaces the code and shows it from its start.
    pub fn load_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let language = self.language.clone();
        self.editor
            .update(cx, |e, cx| e.open(text, &language, false, &Format::default(), cx));
    }

    /// Colours the code for another language.
    pub fn set_language(&mut self, language: &str, cx: &mut Context<Self>) {
        if self.language != language {
            self.language = language.to_string();
            self.editor.update(cx, |e, cx| e.set_language(language, cx));
        }
    }
}

impl Render for CodeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("code-editor")
            .size_full()
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.key == "enter" && key.modifiers.control {
                    cx.emit(Submitted(this.text(cx)));
                    cx.stop_propagation();
                }
            }))
            .child(self.editor.clone())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Keystroke, TestAppContext, VisualTestContext};
    use nexora_ui::theme::Theme;

    use super::*;

    #[gpui::test]
    fn lines_are_moved_and_the_field_can_be_left(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            CodeEditor::new(Text::data("Code"), Text::data("Here"), "rust", window, cx)
        });
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.load_text("fn a() {", cx);
                window.focus(&v.focus_handle(cx), cx);
            });
        });
        cx.run_until_parked();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, CodeEditor::text);
        cx.simulate_keystrokes("ctrl-end enter");
        cx.simulate_input("b();");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("c();");
        assert_eq!(text(cx), "fn a() {\n    b();\n    c();");
        cx.simulate_keystrokes("ctrl-a tab");
        assert!(text(cx).starts_with("    fn a() {\n        b();"));
        let takes = |cx: &mut VisualTestContext| {
            let key = Keystroke::parse("tab").unwrap();
            cx.update(|window, cx| nexora_ui::text_input::field_takes(&key, window, cx))
        };
        assert!(takes(cx));
        // The first Escape drops the selection.
        cx.simulate_keystrokes("escape escape");
        assert!(!takes(cx), "Escape, then Tab leaves");
        cx.simulate_keystrokes("a");
        assert!(takes(cx));
        // A form is not a file: nothing to save before quitting.
        assert_eq!(cx.update(|_, cx| crate::editor::unsaved(cx)), 0);
    }
}
