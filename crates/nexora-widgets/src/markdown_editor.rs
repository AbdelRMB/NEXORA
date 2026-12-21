//! An editor of Markdown: its source coloured as it is typed, a bar of
//! commands, lists that go on by themselves and clickable checkboxes.
//!
//! Keys: Ctrl+B, Ctrl+I, Ctrl+K (link), Enter in a list, Tab and Shift+Tab
//! on an item. Ctrl+click follows a link between notes. Pictures are not
//! kept: pasting one is told ([`EditorEvent::ImageRefused`]).

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, ClipboardEntry, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement,
    Render, Styled, Subscription, Window, div,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::text_input::{Changed, Submitted, TextInput, keep_keys};
use nexora_ui::theme::text;

use crate::markdown_source::{self as source, CodeColors, Edit, LineKind};
use crate::style::{text_size, theme, tr};
use crate::{ButtonSize, IconButton, IconName};

/// What the editor asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorEvent {
    /// A picture was pasted: it cannot be kept.
    ImageRefused,
    /// A link between notes was followed: its title.
    Follow(String),
}

/// The editor.
pub struct MarkdownEditor {
    input: Entity<TextInput>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for MarkdownEditor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarkdownEditor").finish_non_exhaustive()
    }
}

impl EventEmitter<Changed> for MarkdownEditor {}
impl EventEmitter<Submitted> for MarkdownEditor {}
impl EventEmitter<EditorEvent> for MarkdownEditor {}

impl Focusable for MarkdownEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

/// A command of the bar: its icon, its name, its keys and what it does.
struct Command {
    id: &'static str,
    icon: IconName,
    name: Msg,
    run: fn(&str, &Range<usize>) -> Edit,
}

fn commands() -> [Command; 8] {
    let command = |id, icon, name, run| Command { id, icon, name, run };
    [
        command(
            "md-heading",
            IconName::Heading,
            msg!("ui-editor-heading"),
            |t, s| source::set_line(t, s, LineKind::Heading),
        ),
        command("md-bold", IconName::Bold, msg!("ui-editor-bold"), |t, s| {
            source::wrap(t, s, "**")
        }),
        command("md-italic", IconName::Italic, msg!("ui-editor-italic"), |t, s| {
            source::wrap(t, s, "*")
        }),
        command("md-link", IconName::Link, msg!("ui-editor-link"), source::link),
        command("md-code", IconName::Code, msg!("ui-editor-code"), source::code),
        command("md-list", IconName::List, msg!("ui-editor-list"), |t, s| {
            source::set_line(t, s, LineKind::List)
        }),
        command("md-tasks", IconName::ListTodo, msg!("ui-editor-tasks"), |t, s| {
            source::set_line(t, s, LineKind::Task)
        }),
        command(
            "md-quote",
            IconName::TextQuote,
            msg!("ui-editor-quote"),
            |t, s| source::set_line(t, s, LineKind::Quote),
        ),
    ]
}

impl MarkdownEditor {
    /// An editor named `name`, as high as its container.
    pub fn new(name: impl Into<Text>, placeholder: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        let codes = CodeColors::default();
        let styler = Rc::new(move |text: &str, theme: &_| source::styles(text, theme, &codes));
        let (name, placeholder) = (name.into(), placeholder.into());
        let input = cx.new(|cx| TextInput::new(name, placeholder, cx).filling().styled_by(styler));
        let subscriptions = vec![
            cx.subscribe(&input, |_, _, e: &Changed, cx| cx.emit(e.clone())),
            cx.subscribe(&input, |_, _, e: &Submitted, cx| cx.emit(e.clone())),
        ];
        let field = input.downgrade();
        keep_keys(
            &input.focus_handle(cx),
            move |key, cx| {
                field.upgrade().is_some_and(|field| {
                    let state = field.read(cx).state();
                    command_of(key).is_some()
                        || (is_tab(key) && source::takes_tab(state.text(), &state.selection()))
                })
            },
            cx,
        );
        Self {
            input,
            _subscriptions: subscriptions,
        }
    }

    /// The editing entity.
    #[must_use]
    pub fn input(&self) -> &Entity<TextInput> {
        &self.input
    }

    /// The text.
    #[must_use]
    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Replaces the text and shows it from its start.
    pub fn load_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| {
            i.set_text(text, window, cx);
            i.move_to_start(cx);
        });
    }

    /// Applies a change of the text, computed on what it is now.
    pub fn apply(
        &mut self,
        change: impl FnOnce(&str, &Range<usize>) -> Option<Edit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.input.update(cx, |input, cx| {
            let state = input.state();
            let Some(edit) = change(state.text(), &state.selection()) else {
                return false;
            };
            input.edit(edit.range, &edit.text, &edit.selection, window, cx);
            true
        })
    }

    /// Checks or unchecks the box at the byte `at`.
    pub fn toggle_task(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.apply(
            |text, _| text.is_char_boundary(at).then(|| source::toggle_task(text, at))?,
            window,
            cx,
        )
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let m = key.modifiers;
        let handled = if let Some(run) = command_of(key) {
            self.apply(|t, s| Some(run(t, s)), window, cx)
        } else if key.key == "enter" && !m.modified() {
            self.apply(source::enter, window, cx)
        } else if is_tab(key) {
            let out = m.shift;
            self.apply(
                |t, s| source::takes_tab(t, s).then(|| source::indent(t, s, out)),
                window,
                cx,
            )
        } else if key.key == "v" && m.control && !m.shift && !m.alt {
            let image = cx.read_from_clipboard().is_some_and(|item| {
                item.text().is_none_or(|t| t.is_empty())
                    && item
                        .entries()
                        .iter()
                        .any(|e| matches!(e, ClipboardEntry::Image(_)))
            });
            if image {
                cx.emit(EditorEvent::ImageRefused);
            }
            image
        } else {
            false
        };
        if handled {
            cx.stop_propagation();
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.modifiers;
        if m.shift || m.alt || event.click_count > 1 {
            return;
        }
        let input = self.input.read(cx);
        let Some(at) = input.offset_at(event.position) else {
            return;
        };
        if m.control {
            if let Some(title) = source::wiki_at(input.text(), at).filter(|t| !t.is_empty()) {
                cx.stop_propagation();
                cx.emit(EditorEvent::Follow(title));
            }
            return;
        }
        // The point must be on the box, not after the end of a short line.
        let on = input.position_of(at).is_some_and(|b| {
            (event.position.x - b.left()).abs() < b.size.height
                && event.position.y >= b.top()
                && event.position.y <= b.bottom()
        });
        if on && self.toggle_task(at, window, cx) {
            cx.stop_propagation();
        }
    }

    /// The bar of commands.
    pub fn bar(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let buttons = commands().map(|c| {
            let run = c.run;
            IconButton::new(c.id, c.icon, c.name)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply(|t, s| Some(run(t, s)), window, cx);
                    window.focus(&this.input.focus_handle(cx), cx);
                }))
        });
        div()
            .id("md-bar")
            .accessible(gpui::Role::Toolbar, tr(&msg!("ui-editor-bar").into(), cx))
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(2.0))
            .children(buttons)
    }
}

fn is_tab(key: &Keystroke) -> bool {
    key.key == "tab" && !key.modifiers.control && !key.modifiers.alt && !key.modifiers.platform
}

/// The command of a key.
fn command_of(key: &Keystroke) -> Option<fn(&str, &Range<usize>) -> Edit> {
    let m = key.modifiers;
    if !m.control || m.shift || m.alt || m.platform {
        return None;
    }
    match key.key.as_str() {
        "b" => Some(|t, s| source::wrap(t, s, "**")),
        "i" => Some(|t, s| source::wrap(t, s, "*")),
        "k" => Some(source::link),
        _ => None,
    }
}

impl Render for MarkdownEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        text_size(div(), text::SM)
            .id("markdown-editor")
            .size_full()
            .text_color(theme.palette.text)
            .line_height(px(22.0))
            .capture_key_down(cx.listener(Self::on_key))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left {
                    this.on_mouse_down(event, window, cx);
                }
            }))
            .child(self.input.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use nexora_ui::theme::Theme;

    fn editor<'a>(
        text: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<MarkdownEditor>, &'a mut VisualTestContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) =
            cx.add_window_view(|_, cx| MarkdownEditor::new(Text::data("Text"), Text::data(""), cx));
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.load_text(text, window, cx);
                window.focus(&v.focus_handle(cx), cx);
            });
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn text(view: &Entity<MarkdownEditor>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, cx| v.text(cx).to_string())
    }

    #[gpui::test]
    fn keys_write_markdown(cx: &mut TestAppContext) {
        let (view, cx) = editor("- mot", cx);
        cx.simulate_keystrokes("ctrl-end enter");
        cx.simulate_input("deux");
        assert_eq!(text(&view, cx), "- mot\n- deux");
        cx.simulate_keystrokes("tab");
        assert_eq!(text(&view, cx), "- mot\n  - deux");
        cx.simulate_keystrokes("shift-tab ctrl-shift-left ctrl-b");
        assert_eq!(text(&view, cx), "- mot\n- **deux**");
        cx.simulate_keystrokes("ctrl-z enter enter");
        assert_eq!(text(&view, cx), "- mot\n- \n", "an empty item ends the list");
        let takes = |key: &'static str, cx: &mut VisualTestContext| {
            let key = Keystroke::parse(key).unwrap();
            cx.update(|window, cx| nexora_ui::text_input::field_takes(&key, window, cx))
        };
        assert!(takes("ctrl-k", cx) && !takes("ctrl-p", cx) && !takes("tab", cx));
    }

    #[gpui::test]
    fn a_click_checks_a_box_and_ctrl_follows_a_link(cx: &mut TestAppContext) {
        let (view, cx) = editor("- [ ] a [[Plan]]", cx);
        let told = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = told.clone();
        let _events = cx.update(|_, cx| {
            cx.subscribe(&view, move |_, e: &EditorEvent, _| {
                seen.borrow_mut().push(e.clone());
            })
        });
        let place = |at: usize, cx: &mut VisualTestContext| {
            let input = view.read_with(cx, |v, _| v.input().clone());
            let b = input.read_with(cx, |i, _| i.position_of(at).unwrap());
            b.origin + gpui::point(gpui::px(1.0), b.size.height / 2.0)
        };
        let (on_box, on_link) = (place(3, cx), place(12, cx));
        cx.simulate_click(on_box, gpui::Modifiers::default());
        assert_eq!(text(&view, cx), "- [x] a [[Plan]]");
        cx.simulate_click(on_link, gpui::Modifiers::control());
        assert_eq!(*told.borrow(), [EditorEvent::Follow("Plan".into())]);
    }
}
