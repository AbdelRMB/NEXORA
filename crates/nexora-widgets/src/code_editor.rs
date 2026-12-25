//! An editor for a piece of code: coloured for its language, Tab moves the
//! lines, Enter keeps their place. Escape gives the next Tab back to the
//! window, to leave the field with the keyboard.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, Keystroke, ParentElement, Render, Styled, Subscription, Window, div,
};
use nexora_i18n::Text;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted, TextInput, keep_keys};
use nexora_ui::theme::Theme;

use crate::markdown_source::{CodeColors, Edit, code_only, indent_with};
use crate::style::theme;

/// Above this size, in bytes, the text is not coloured while it is typed.
const MAX_COLOURED: usize = 48 * 1024;

/// The editor.
pub struct CodeEditor {
    input: Entity<TextInput>,
    language: Rc<RefCell<String>>,
    /// The next Tab leaves the field.
    leaving: Rc<Cell<bool>>,
    _subscriptions: Vec<Subscription>,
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
        self.input.focus_handle(cx)
    }
}

fn is_tab(key: &Keystroke) -> bool {
    let m = key.modifiers;
    key.key == "tab" && !m.control && !m.alt && !m.platform
}

/// One level in `text`: a tab where tabs are used, else spaces.
fn unit(text: &str) -> &'static str {
    if text.lines().any(|l| l.starts_with('\t')) {
        return "\t";
    }
    let two = text
        .lines()
        .filter_map(|l| {
            let spaces = l.len() - l.trim_start_matches(' ').len();
            (spaces > 0 && spaces < l.len()).then_some(spaces)
        })
        .min();
    if two == Some(2) { "  " } else { "    " }
}

/// Tab: one level more at the cursor, or for every line selected; Shift+Tab:
/// one less.
fn tab(text: &str, selection: &Range<usize>, out: bool) -> Edit {
    let unit = unit(text);
    if !out && selection.is_empty() {
        let at = selection.start + unit.len();
        return Edit {
            range: selection.clone(),
            text: unit.to_string(),
            selection: at..at,
        };
    }
    indent_with(text, selection, out, unit)
}

/// Enter: the new line starts where the current one does.
fn enter(text: &str, selection: &Range<usize>) -> Option<Edit> {
    let start = text[..selection.start].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[start..selection.start];
    let space = &line[..line.len() - line.trim_start_matches([' ', '\t']).len()];
    if space.is_empty() {
        return None;
    }
    let at = selection.start + 1 + space.len();
    Some(Edit {
        range: selection.clone(),
        text: format!("\n{space}"),
        selection: at..at,
    })
}

impl CodeEditor {
    /// An editor named `name`, in `language`.
    pub fn new(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        language: &str,
        cx: &mut Context<Self>,
    ) -> Self {
        let language = Rc::new(RefCell::new(language.to_string()));
        let (codes, spoken) = (CodeColors::default(), language.clone());
        let styler = Rc::new(move |text: &str, theme: &Theme| {
            if text.len() > MAX_COLOURED {
                Vec::new()
            } else {
                code_only(text, &spoken.borrow(), theme, &codes)
            }
        });
        let (name, placeholder) = (name.into(), placeholder.into());
        let input = cx.new(|cx| TextInput::new(name, placeholder, cx).filling().styled_by(styler));
        let subscriptions = vec![
            cx.subscribe(&input, |_, _, e: &Changed, cx| cx.emit(e.clone())),
            cx.subscribe(&input, |_, _, e: &Submitted, cx| cx.emit(e.clone())),
        ];
        let leaving = Rc::new(Cell::new(false));
        let left = leaving.clone();
        keep_keys(
            &input.focus_handle(cx),
            move |key, _| is_tab(key) && !left.get(),
            cx,
        );
        Self {
            input,
            language,
            leaving,
            _subscriptions: subscriptions,
        }
    }

    /// The editing entity.
    #[must_use]
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// The code.
    #[must_use]
    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Replaces the code and shows it from its start.
    pub fn load_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| {
            i.set_text(text, window, cx);
            i.move_to_start(cx);
        });
    }

    /// Colours the code for another language.
    pub fn set_language(&mut self, language: &str, cx: &mut Context<Self>) {
        if *self.language.borrow() != language {
            *self.language.borrow_mut() = language.to_string();
            self.input.update(cx, |_, cx| cx.notify());
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let edit = {
            let state = self.input.read(cx).state();
            let (text, selection) = (state.text(), state.selection());
            if is_tab(key) && !self.leaving.get() {
                Some(tab(text, &selection, key.modifiers.shift))
            } else if key.key == "enter" && !key.modifiers.modified() {
                enter(text, &selection)
            } else {
                None
            }
        };
        if key.key == "escape" && !self.leaving.get() {
            self.leaving.set(true);
            cx.stop_propagation();
        } else if !is_tab(key) {
            self.leaving.set(false);
        }
        if let Some(edit) = edit {
            self.input.update(cx, |input, cx| {
                input.edit(edit.range, &edit.text, &edit.selection, window, cx);
            });
            cx.stop_propagation();
        }
    }
}

impl Render for CodeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let look = crate::editor::shared_look(cx);
        div()
            .text_size(text_px(look.size))
            .id("code-editor")
            .size_full()
            .font(look.font())
            .text_color(theme.palette.text)
            .line_height(px(look.row()))
            .capture_key_down(cx.listener(Self::on_key))
            .child(self.input.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    fn lines_are_moved_and_the_field_can_be_left(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) =
            cx.add_window_view(|_, cx| CodeEditor::new(Text::data("Code"), Text::data(""), "rust", cx));
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.load_text("fn a() {", window, cx);
                window.focus(&v.focus_handle(cx), cx);
            });
        });
        cx.run_until_parked();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.text(cx).to_string());
        cx.simulate_keystrokes("ctrl-end enter tab");
        cx.simulate_input("b();");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("c();");
        assert_eq!(text(cx), "fn a() {\n    b();\n    c();");
        cx.simulate_keystrokes("enter shift-tab");
        cx.simulate_input("}");
        assert_eq!(text(cx), "fn a() {\n    b();\n    c();\n}");
        cx.simulate_keystrokes("ctrl-a tab");
        assert!(text(cx).starts_with("    fn a() {\n        b();"));
        let takes = |cx: &mut VisualTestContext| {
            let key = Keystroke::parse("tab").unwrap();
            cx.update(|window, cx| nexora_ui::text_input::field_takes(&key, window, cx))
        };
        assert!(takes(cx));
        cx.simulate_keystrokes("escape");
        assert!(!takes(cx), "Escape, then Tab leaves");
        cx.simulate_keystrokes("a");
        assert!(takes(cx));
    }

    #[test]
    fn the_level_is_the_one_of_the_text() {
        assert_eq!(unit("a:\n  b: 1\n    c: 2"), "  ");
        assert_eq!(unit("a {\n\tb\n}"), "\t");
        assert_eq!(unit("x"), "    ");
    }
}
