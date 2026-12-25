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
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, anchored, deferred,
    div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::dropdown_priority;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted, TextInput, keep_keys};
use nexora_ui::theme::text;

use crate::input::{frame, watch_focus};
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
    /// A mention starts: [`MarkdownEditor::set_mentions`] is expected.
    Mentioning,
}

/// Who and what a mention may name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mentions {
    /// After `@`, the likeliest first.
    pub people: Vec<SharedString>,
    /// After `#`: the number and the title, the likeliest first.
    pub items: Vec<(u64, SharedString)>,
}

/// The editor.
pub struct MarkdownEditor {
    input: Entity<TextInput>,
    /// Drawn as a field of its own, in a frame.
    framed: bool,
    /// Who and what is suggested after `@` and `#`.
    mentions: Mentions,
    /// The people of the conversation, suggested first.
    near: Vec<SharedString>,
    /// The titles suggested after `[[`.
    titles: Vec<SharedString>,
    hints: Option<Hints>,
    /// Whether titles are shown, read by the keys of the window.
    hinting: Rc<Cell<bool>>,
    subscriptions: Vec<Subscription>,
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

/// What is suggested for a link or a mention being typed.
#[derive(Debug)]
struct Hints {
    /// Where what is typed starts in the text, after its mark.
    open: usize,
    /// `[` for a link between notes, `@` or `#` for a mention.
    mark: char,
    found: Vec<Hint>,
    chosen: usize,
}

/// A suggestion: what is written, and what tells more about it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hint {
    text: SharedString,
    detail: Option<SharedString>,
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

/// The issues for what is typed: a number, or a part of the title.
fn matching_items(items: &[(u64, SharedString)], typed: &str) -> Vec<Hint> {
    let typed = typed.to_lowercase();
    let found: Vec<_> = items
        .iter()
        .filter(|(n, title)| n.to_string().starts_with(&typed) || title.to_lowercase().contains(&typed))
        .take(MAX_HINTS)
        .collect();
    if let [(n, _)] = found[..]
        && n.to_string() == typed
    {
        return Vec::new();
    }
    found
        .into_iter()
        .map(|(n, title)| Hint {
            text: n.to_string().into(),
            detail: Some(title.clone()),
        })
        .collect()
}

impl MarkdownEditor {
    /// Suggests these people and issues after `@` and `#`.
    pub fn set_mentions(&mut self, mentions: Mentions, cx: &mut Context<Self>) {
        if self.mentions != mentions {
            self.mentions = mentions;
            self.look_up(cx);
        }
    }

    /// The people of the conversation, suggested before the others.
    pub fn set_near(&mut self, people: Vec<SharedString>) {
        self.near = people;
    }

    /// What is being typed: where it starts, its mark and its text.
    fn typed<'a>(&self, text: &'a str, cursor: usize) -> Option<(usize, char, &'a str)> {
        if self.framed {
            source::mention_typed(text, cursor).map(|(at, mark, typed)| (at + 1, mark, typed))
        } else {
            source::wiki_typed(text, cursor).map(|(open, typed)| (open, '[', typed))
        }
    }

    fn found(&self, mark: char, typed: &str) -> Vec<Hint> {
        let named = |titles: &[SharedString]| {
            let titles = matching(titles, typed).into_iter();
            titles.map(|text| Hint { text, detail: None }).collect()
        };
        match mark {
            '#' => matching_items(&self.mentions.items, typed),
            '@' => {
                let mut people = self.near.clone();
                for person in &self.mentions.people {
                    if !people.contains(person) {
                        people.push(person.clone());
                    }
                }
                named(&people)
            }
            _ => named(&self.titles),
        }
    }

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
        let typed = self
            .typed(state.text(), selection.end)
            .filter(|_| selection.is_empty());
        let hints = typed
            .map(|(open, mark, typed)| Hints {
                open,
                mark,
                found: self.found(mark, typed),
                chosen: 0,
            })
            .filter(|h| !h.found.is_empty());
        self.set_hints(hints, cx);
    }

    /// Whether a mention was just started: its mark, and nothing after it.
    fn mentioning(&self, cx: &App) -> bool {
        let state = self.input.read(cx).state();
        self.framed
            && source::mention_typed(state.text(), state.cursor()).is_some_and(|(.., typed)| typed.is_empty())
    }

    /// The cursor left the link: nothing is suggested any more.
    fn follow_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.hints.as_ref().map(|h| h.open) else {
            return;
        };
        let state = self.input.read(cx).state();
        let at = self.typed(state.text(), state.selection().end);
        if at.is_none_or(|(start, ..)| start != open) {
            self.set_hints(None, cx);
        }
    }

    /// Writes a suggestion, and closes the link or the mention.
    fn take_hint(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hints) = &self.hints else { return };
        let (open, mark, Some(hint)) = (hints.open, hints.mark, hints.found.get(index).cloned()) else {
            return;
        };
        self.set_hints(None, cx);
        let close = if mark == '[' { "]]" } else { " " };
        self.apply(
            |text, selection| {
                let mut end = selection.end;
                if text[end..].starts_with(close) {
                    end += close.len();
                }
                let after = open + hint.text.len() + close.len();
                Some(Edit {
                    range: open..end,
                    text: format!("{}{close}", hint.text),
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
        let count = hints.found.len();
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

    fn hint_list(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let hints = self.hints.as_ref()?;
        let at = self.input.read(cx).position_of(hints.open)?;
        let theme = theme(cx);
        let p = theme.palette;
        let count = hints.found.len();
        let rows = hints.found.iter().enumerate().map(|(i, hint)| {
            let on = i == hints.chosen;
            let title = match hints.mark {
                '#' => SharedString::from(format!("#{}", hint.text)),
                _ => hint.text.clone(),
            };
            let name = match &hint.detail {
                Some(detail) => SharedString::from(format!("{title} {detail}")),
                None => title.clone(),
            };
            div()
                .id(("md-hint", i))
                .accessible(Role::ListBoxOption, name)
                .aria_selected(on)
                .aria_position_in_set(i + 1)
                .aria_size_of_set(count)
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(4.0))
                .flex()
                .gap(px(6.0))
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
                .child(div().min_w_0().truncate().child(title))
                .when_some(hint.detail.clone(), |d, detail| {
                    d.child(div().min_w_0().truncate().text_color(p.text_muted).child(detail))
                })
        });
        // Above the line when there is no room below it.
        let height = px(28.0) * count + px(14.0);
        let above = at.bottom() + height > window.viewport_size().height;
        let list = text_size(div(), text::SM)
            .id("md-hints")
            .accessible(Role::ListBox, tr(&msg!("ui-editor-suggestions").into(), cx))
            .occlude()
            .flex()
            .flex_col()
            .my(px(4.0))
            .p(px(4.0))
            .w(px(if hints.mark == '#' { 360.0 } else { 260.0 }))
            .rounded(px(6.0))
            .border_1()
            .border_color(p.border)
            .bg(p.bg_elevated)
            .shadow_lg()
            .text_color(p.text)
            .children(rows);
        let (position, corner) = if above {
            (at.origin, Anchor::BottomLeft)
        } else {
            (at.bottom_left(), Anchor::TopLeft)
        };
        let list = anchored().position(position).anchor(corner).child(list);
        Some(deferred(list).with_priority(dropdown_priority(cx)))
    }

    /// An editor named `name`, as high as its container.
    pub fn new(name: impl Into<Text>, placeholder: impl Into<Text>, cx: &mut Context<Self>) -> Self {
        Self::build(name.into(), placeholder.into(), None, cx)
    }

    /// A field in its frame, of `rows` visible lines, which suggests the
    /// mentions ([`set_mentions`](Self::set_mentions)). Ctrl+Enter submits.
    pub fn framed(
        name: impl Into<Text>,
        placeholder: impl Into<Text>,
        rows: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::build(name.into(), placeholder.into(), Some(rows), cx);
        let focus = this.input.focus_handle(cx);
        this.subscriptions.extend(watch_focus(&focus, window, cx));
        this
    }

    fn build(name: Text, placeholder: Text, rows: Option<usize>, cx: &mut Context<Self>) -> Self {
        let codes = CodeColors::default();
        let styler = Rc::new(move |text: &str, theme: &_| source::styles(text, theme, &codes));
        let input = cx.new(|cx| {
            let input = TextInput::new(name, placeholder, cx);
            let input = match rows {
                Some(rows) => input.multiline(rows),
                None => input.filling(),
            };
            input.styled_by(styler)
        });
        let subscriptions = vec![
            cx.subscribe(&input, |this: &mut Self, _, e: &Changed, cx| {
                this.look_up(cx);
                if this.mentioning(cx) {
                    cx.emit(EditorEvent::Mentioning);
                }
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
            framed: rows.is_some(),
            mentions: Mentions::default(),
            near: Vec::new(),
            titles: Vec::new(),
            hints: None,
            hinting,
            subscriptions,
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

    /// Replaces the text.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.set_text(text, window, cx));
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let shape = if self.framed {
            let focused = self.input.focus_handle(cx).is_focused(window);
            frame(&theme, focused, false).h_auto().items_start().py(px(4.0))
        } else {
            // A text to read: the size of the editor, not its font.
            let size = crate::editor::shared_look(cx).size;
            div()
                .text_size(text_px(size))
                .size_full()
                .text_color(theme.palette.text)
                .line_height(px((size * 1.7).round()))
        };
        shape
            .id("markdown-editor")
            .capture_key_down(cx.listener(Self::on_key))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                if event.button == MouseButton::Left {
                    this.on_mouse_down(event, window, cx);
                }
            }))
            .child(self.input.clone())
            .children(self.hint_list(window, cx))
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
    fn people_and_issues_are_completed(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_global(Theme::default()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut e = MarkdownEditor::framed(Text::data("Text"), Text::data(""), 3, window, cx);
            e.set_near(vec!["zoe".into()]);
            window.focus(&e.focus_handle(cx), cx);
            e
        });
        let asked = Rc::new(Cell::new(0));
        let count = asked.clone();
        let mut mentions = Mentions {
            people: ["ada", "zoe", "adam"].map(SharedString::from).to_vec(),
            items: vec![(12, "Zoom again".into()), (7, "Blurry text".into())],
        };
        cx.update(|_, cx| {
            cx.subscribe(&view, move |view, e: &EditorEvent, cx| {
                if *e == EditorEvent::Mentioning {
                    count.set(count.get() + 1);
                    let known = std::mem::take(&mut mentions);
                    if !known.people.is_empty() {
                        view.update(cx, |v, cx| v.set_mentions(known, cx));
                    }
                }
            })
            .detach();
        });
        let shown = |view: &Entity<MarkdownEditor>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                v.hints
                    .as_ref()
                    .map_or_default(|h| h.found.iter().map(|f| f.text.clone()).collect::<Vec<_>>())
            })
        };
        cx.simulate_input("Hi @");
        assert_eq!(shown(&view, cx), ["zoe", "ada", "adam"]);
        cx.simulate_input("ad");
        assert_eq!(shown(&view, cx), ["ada", "adam"]);
        cx.simulate_keystrokes("down enter");
        cx.simulate_input("see #blur");
        assert_eq!(shown(&view, cx), ["7"]);
        cx.simulate_keystrokes("tab");
        assert_eq!(text(&view, cx), "Hi @adam see #7 ");
        // Nothing for an address, or once the number is whole.
        cx.simulate_input("a@ad");
        assert_eq!(shown(&view, cx), [""; 0]);
        cx.simulate_input(" #12");
        assert_eq!(shown(&view, cx), [""; 0]);
        assert_eq!(asked.get(), 3);
    }

    #[gpui::test]
    fn a_link_is_completed(cx: &mut TestAppContext) {
        let (view, cx) = editor("", cx);
        view.update(cx, |v, _| {
            v.suggest(["Plan", "Mon plan", "Budget"].map(SharedString::from).to_vec());
        });
        cx.simulate_input("Voir [[pl");
        view.update(cx, |v, _| {
            let hints = v
                .hints
                .as_ref()
                .map_or_default(|h| h.found.iter().map(|f| f.text.clone()).collect::<Vec<_>>());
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
