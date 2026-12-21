//! An editor of Markdown: its source coloured as it is typed, a bar of
//! commands, lists that go on by themselves and clickable checkboxes.
//!
//! Keys: Ctrl+B, Ctrl+I, Ctrl+K (link), Enter in a list, Tab and Shift+Tab
//! on an item. Ctrl+click follows a link between notes. Pictures are not
//! kept: pasting one is told ([`EditorEvent::ImageRefused`]).

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Anchor, App, AppContext as _, ClipboardEntry, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::{Layer, floating};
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
    /// The titles suggested after `[[`.
    titles: Vec<SharedString>,
    hints: Option<Hints>,
    /// Whether titles are shown, read by the keys of the window.
    hinting: Rc<Cell<bool>>,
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

/// Most titles suggested.
const MAX_HINTS: usize = 8;

/// The titles suggested for a link being typed.
#[derive(Debug)]
struct Hints {
    /// Where the title starts in the text.
    open: usize,
    titles: Vec<SharedString>,
    chosen: usize,
}

/// The titles for what is typed: those that start with it first.
fn matching(titles: &[SharedString], typed: &str) -> Vec<SharedString> {
    let typed = typed.trim_start().to_lowercase();
    let mut found: Vec<(bool, &SharedString)> = titles
        .iter()
        .filter_map(|t| {
            let title = t.to_lowercase();
            title.contains(&typed).then(|| (!title.starts_with(&typed), t))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    let mut found: Vec<_> = found
        .into_iter()
        .map(|(_, t)| t.clone())
        .take(MAX_HINTS)
        .collect();
    // The whole title is typed: nothing is left to suggest.
    if found.len() == 1 && found[0].to_lowercase() == typed {
        found.clear();
    }
    found
}

impl MarkdownEditor {
    /// Suggests these titles after `[[`.
    pub fn suggest(&mut self, titles: Vec<SharedString>) {
        self.titles = titles;
    }

    fn set_hints(&mut self, hints: Option<Hints>, cx: &mut Context<Self>) {
        if hints.is_some() || self.hints.is_some() {
            self.hinting.set(hints.is_some());
            self.hints = hints;
            cx.notify();
        }
    }

    /// The text changed: the titles follow what is typed.
    fn look_up(&mut self, cx: &mut Context<Self>) {
        let state = self.input.read(cx).state();
        let selection = state.selection();
        let hints = source::wiki_typed(state.text(), selection.end)
            .filter(|_| selection.is_empty())
            .map(|(open, typed)| Hints {
                open,
                titles: matching(&self.titles, typed),
                chosen: 0,
            })
            .filter(|h| !h.titles.is_empty());
        self.set_hints(hints, cx);
    }

    /// The cursor left the link: nothing is suggested any more.
    fn follow_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.hints.as_ref().map(|h| h.open) else {
            return;
        };
        let state = self.input.read(cx).state();
        let at = source::wiki_typed(state.text(), state.selection().end);
        if at.is_none_or(|(start, _)| start != open) {
            self.set_hints(None, cx);
        }
    }

    /// Writes a suggested title, and closes the link.
    fn take_hint(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hints) = &self.hints else { return };
        let (open, Some(title)) = (hints.open, hints.titles.get(index).cloned()) else {
            return;
        };
        self.set_hints(None, cx);
        self.apply(
            |text, selection| {
                let end = selection.end;
                let closed = if text[end..].starts_with("]]") {
                    end + 2
                } else {
                    end
                };
                let after = open + title.len() + 2;
                Some(Edit {
                    range: open..closed,
                    text: format!("{title}]]"),
                    selection: after..after,
                })
            },
            window,
            cx,
        );
        // The change opened them again.
        self.set_hints(None, cx);
    }

    /// The keys of the list of titles.
    fn hint_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(hints) = self.hints.as_mut().filter(|_| !key.modifiers.modified()) else {
            return false;
        };
        let count = hints.titles.len();
        match key.key.as_str() {
            "down" => hints.chosen = (hints.chosen + 1) % count,
            "up" => hints.chosen = (hints.chosen + count - 1) % count,
            "enter" | "tab" => {
                let chosen = hints.chosen;
                self.take_hint(chosen, window, cx);
            }
            "escape" => self.set_hints(None, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn hint_list(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let hints = self.hints.as_ref()?;
        let at = self.input.read(cx).position_of(hints.open)?;
        let theme = theme(cx);
        let p = theme.palette;
        let count = hints.titles.len();
        let rows = hints.titles.iter().enumerate().map(|(i, title)| {
            let on = i == hints.chosen;
            div()
                .id(("md-hint", i))
                .accessible(Role::ListBoxOption, title.clone())
                .aria_selected(on)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count)
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .truncate()
                .cursor_pointer()
                .when(on, |d| d.bg(p.surface_hover))
                .hover(|d| d.bg(p.surface))
                // Pressed, not clicked: the focus stays in the text.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.take_hint(i, window, cx);
                    }),
                )
                .child(title.clone())
        });
        let list = text_size(div(), text::SM)
            .id("md-hints")
            .accessible(Role::ListBox, tr(&msg!("ui-editor-suggestions").into(), cx))
            .occlude()
            .flex()
            .flex_col()
            .mt(px(4.0))
            .p(px(4.0))
            .w(px(260.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_elevated)
            .shadow_lg()
            .text_color(p.text)
            .children(rows);
        Some(floating(Layer::Dropdown, at.bottom_left(), Anchor::TopLeft, list))
    }

    /// An editor named `name`, as high as its container.
    pub fn new(name: impl Into<Text>, placeholder: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        let codes = CodeColors::default();
        let styler = Rc::new(move |text: &str, theme: &_| source::styles(text, theme, &codes));
        let (name, placeholder) = (name.into(), placeholder.into());
        let input = cx.new(|cx| TextInput::new(name, placeholder, cx).filling().styled_by(styler));
        let subscriptions = vec![
            cx.subscribe(&input, |this: &mut Self, _, e: &Changed, cx| {
                this.look_up(cx);
                cx.emit(e.clone());
            }),
            cx.observe(&input, |this: &mut Self, _, cx| this.follow_cursor(cx)),
            cx.subscribe(&input, |_, _, e: &Submitted, cx| cx.emit(e.clone())),
        ];
        let field = input.downgrade();
        let hinting = Rc::new(Cell::new(false));
        let open = hinting.clone();
        keep_keys(
            &input.focus_handle(cx),
            move |key, cx| {
                if open.get() && (is_tab(key) || key.key == "escape") {
                    return true;
                }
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
            titles: Vec::new(),
            hints: None,
            hinting,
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
        let handled = if self.hint_key(key, window, cx) {
            true
        } else if let Some(run) = command_of(key) {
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
            .accessible(Role::Toolbar, tr(&msg!("ui-editor-bar").into(), cx))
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
            .children(self.hint_list(cx))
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

    #[gpui::test]
    fn a_link_is_completed(cx: &mut TestAppContext) {
        let (view, cx) = editor("", cx);
        view.update(cx, |v, _| {
            v.suggest(["Plan", "Mon plan", "Budget"].map(SharedString::from).to_vec());
        });
        cx.simulate_input("Voir [[pl");
        view.update(cx, |v, _| {
            let hints = v.hints.as_ref().map_or_default(|h| h.titles.clone());
            assert_eq!(hints, ["Plan", "Mon plan"]);
        });
        cx.simulate_keystrokes("down enter");
        assert_eq!(text(&view, cx), "Voir [[Mon plan]]");
        view.update(cx, |v, _| assert!(v.hints.is_none()));
        // Escape closes the list, the text stays.
        cx.simulate_input(" [[b");
        cx.simulate_keystrokes("escape enter");
        assert_eq!(text(&view, cx), "Voir [[Mon plan]] [[b\n");
        // The cursor leaves the link.
        cx.simulate_input("[[");
        view.update(cx, |v, _| assert!(v.hints.is_some()));
        cx.simulate_keystrokes("left left");
        view.update(cx, |v, _| assert!(v.hints.is_none()));
    }
}
