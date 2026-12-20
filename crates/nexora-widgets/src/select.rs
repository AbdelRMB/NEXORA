//! A select: a button showing the chosen option, opening a list above the
//! rest of the window. Keyboard: Up and Down open and move, Enter and Space
//! choose, Escape closes, Home and End, and typing a few letters jumps to the
//! first option that starts with them. A searchable select filters its open
//! list with the letters typed instead (Backspace erases).

use std::time::{Duration, Instant};

use crate::scroll::Scrollable as _;
use gpui::{
    Anchor, App, Context, ElementId, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    anchored, deferred, div, prelude::FluentBuilder,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::layers::dropdown_priority;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};

/// An option of a select.
#[derive(Clone, Debug)]
pub struct SelectOption {
    /// The value given back when chosen.
    pub value: SharedString,
    /// Its label.
    pub label: Text,
    /// An icon before the label.
    pub icon: Option<IconName>,
}

impl SelectOption {
    /// An option `value` labelled `label`.
    #[must_use]
    pub fn new(value: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            icon: None,
        }
    }

    /// An icon before the label.
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The chosen value changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectChanged(pub SharedString);

/// Delay after which typed letters start a new search.
const TYPEAHEAD: Duration = Duration::from_millis(700);

/// The index of the first label starting with `prefix` (case and accents of
/// the first letters ignored), searching from `from` and wrapping.
#[must_use]
pub fn typeahead_match(labels: &[String], prefix: &str, from: usize) -> Option<usize> {
    let prefix = prefix.to_lowercase();
    let n = labels.len();
    (0..n)
        .map(|k| (from + k) % n)
        .find(|&i| labels[i].to_lowercase().starts_with(&prefix))
}

/// The indices of the labels containing `query`, case ignored; all of them
/// for an empty query.
#[must_use]
pub fn search_matches(labels: &[String], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    labels
        .iter()
        .enumerate()
        .filter(|(_, l)| query.is_empty() || l.to_lowercase().contains(&query))
        .map(|(i, _)| i)
        .collect()
}

/// A select.
pub struct Select {
    id: ElementId,
    name: Text,
    placeholder: Option<Text>,
    options: Vec<SelectOption>,
    value: Option<SharedString>,
    open: bool,
    highlighted: usize,
    typed: String,
    typed_at: Option<Instant>,
    focus: FocusHandle,
    disabled: bool,
    searchable: bool,
    query: String,
}

impl std::fmt::Debug for Select {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Select")
            .field("value", &self.value)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SelectChanged> for Select {}

impl Select {
    /// A select named `name`, offering `options`, with `value` chosen.
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<Text>,
        options: Vec<SelectOption>,
        value: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            placeholder: None,
            options,
            value,
            open: false,
            highlighted: 0,
            typed: String::new(),
            typed_at: None,
            focus: cx.focus_handle().tab_stop(true),
            disabled: false,
            searchable: false,
            query: String::new(),
        }
    }

    /// Filters the open list with the letters typed (long lists).
    #[must_use]
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }

    /// The options shown: those matching the search, or all of them.
    fn visible(&self, cx: &App) -> Vec<usize> {
        if !self.searchable || self.query.is_empty() {
            return (0..self.options.len()).collect();
        }
        let labels: Vec<String> = self
            .options
            .iter()
            .map(|o| tr(&o.label, cx).to_string())
            .collect();
        search_matches(&labels, &self.query)
    }

    fn search(&mut self, change: impl FnOnce(&mut String), cx: &mut Context<Self>) {
        change(&mut self.query);
        if let Some(&first) = self.visible(cx).first() {
            self.highlighted = first;
        }
        cx.notify();
    }

    /// Shown while nothing is chosen.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<Text>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The chosen value.
    #[must_use]
    pub fn value(&self) -> Option<&SharedString> {
        self.value.as_ref()
    }

    /// Whether the list is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Chooses `value` without emitting (the view already knows it).
    pub fn set_value(&mut self, value: Option<SharedString>, cx: &mut Context<Self>) {
        self.value = value;
        cx.notify();
    }

    /// Replaces the options.
    pub fn set_options(&mut self, options: Vec<SelectOption>, cx: &mut Context<Self>) {
        self.options = options;
        self.highlighted = self.highlighted.min(self.options.len().saturating_sub(1));
        cx.notify();
    }

    /// Refuses changes.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    fn chosen_index(&self) -> Option<usize> {
        let value = self.value.as_ref()?;
        self.options.iter().position(|o| &o.value == value)
    }

    fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && !self.open {
            self.highlighted = self.chosen_index().unwrap_or(0);
        }
        if open != self.open {
            self.query.clear();
        }
        self.open = open && !self.options.is_empty();
        cx.notify();
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(option) = self.options.get(index) else {
            return;
        };
        let value = option.value.clone();
        self.open = false;
        window.focus(&self.focus, cx);
        if self.value.as_ref() != Some(&value) {
            self.value = Some(value.clone());
            cx.emit(SelectChanged(value));
        }
        cx.notify();
    }

    fn move_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let visible = self.visible(cx);
        let Some(max) = visible.len().checked_sub(1) else {
            return;
        };
        let at = visible.iter().position(|&i| i == self.highlighted).unwrap_or(0);
        self.highlighted = visible[at.saturating_add_signed(delta).min(max)];
        cx.notify();
    }

    /// The highlighted option when it is shown, otherwise the first shown.
    fn current(&self, cx: &App) -> Option<usize> {
        let visible = self.visible(cx);
        visible
            .contains(&self.highlighted)
            .then_some(self.highlighted)
            .or_else(|| visible.first().copied())
    }

    fn type_ahead(&mut self, key: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        if self.typed_at.is_none_or(|t| now.duration_since(t) > TYPEAHEAD) {
            self.typed.clear();
        }
        self.typed.push_str(key);
        self.typed_at = Some(now);
        let labels: Vec<String> = self
            .options
            .iter()
            .map(|o| tr(&o.label, cx).to_string())
            .collect();
        // A repeated single letter moves to the next match.
        let from = if self.typed.chars().count() == 1 {
            self.highlighted + 1
        } else {
            self.highlighted
        };
        if let Some(i) = typeahead_match(&labels, &self.typed, from) {
            self.highlighted = i;
            if !self.open {
                // Closed: the option is chosen at once, like a native select.
                if let Some(option) = self.options.get(i) {
                    let value = option.value.clone();
                    if self.value.as_ref() != Some(&value) {
                        self.value = Some(value.clone());
                        cx.emit(SelectChanged(value));
                    }
                }
            }
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        let handled = match key {
            "down" | "up" if !self.open => {
                self.set_open(true, cx);
                true
            }
            "down" => {
                self.move_highlight(1, cx);
                true
            }
            "up" => {
                self.move_highlight(-1, cx);
                true
            }
            "home" if self.open => {
                if let Some(&first) = self.visible(cx).first() {
                    self.highlighted = first;
                }
                cx.notify();
                true
            }
            "end" if self.open => {
                if let Some(&last) = self.visible(cx).last() {
                    self.highlighted = last;
                }
                cx.notify();
                true
            }
            "backspace" if self.open && self.searchable => {
                self.search(
                    |q| {
                        q.pop();
                    },
                    cx,
                );
                true
            }
            "space" if self.open && self.searchable && !self.query.is_empty() => {
                self.search(|q| q.push(' '), cx);
                true
            }
            "enter" | "space" if self.open => {
                if let Some(i) = self.current(cx) {
                    self.choose(i, window, cx);
                }
                true
            }
            "enter" | "space" => {
                self.set_open(true, cx);
                true
            }
            "escape" if self.open => {
                self.set_open(false, cx);
                true
            }
            "tab" if self.open => {
                self.set_open(false, cx);
                false
            }
            _ if key.chars().count() == 1 && !m.control && !m.alt && self.open && self.searchable => {
                let typed = event
                    .keystroke
                    .key_char
                    .clone()
                    .unwrap_or_else(|| key.to_string());
                self.search(|q| q.push_str(&typed), cx);
                true
            }
            _ if key.chars().count() == 1 && !m.control && !m.alt => {
                self.type_ahead(key, cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }
}

impl Focusable for Select {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Select {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let name = tr(&self.name, cx);
        let chosen = self.chosen_index().and_then(|i| self.options.get(i));
        let shown = chosen
            .map(|o| (tr(&o.label, cx), o.icon))
            .or_else(|| self.placeholder.as_ref().map(|p| (tr(p, cx), None)));
        let is_placeholder = chosen.is_none();
        let trigger = text_size(
            div()
                .id(self.id.clone())
                .accessible(Role::ComboBox, name.clone())
                .aria_expanded(self.open)
                .when_some(
                    chosen.map(|o| tr(&o.label, cx)),
                    StatefulInteractiveElement::aria_value,
                )
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::on_key))
                .flex()
                .items_center()
                .gap(px(6.0))
                .h(px(nexora_ui::scale::row(28.0)))
                .px(px(8.0))
                .w_full()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg)
                .text_color(if is_placeholder {
                    theme.palette.text_faint
                } else {
                    theme.palette.text
                })
                .when(self.disabled, |d| d.opacity(0.5))
                .when(!self.disabled, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.border_color(theme.palette.border_strong))
                        .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                            // Enter and Space are handled by `on_key`: their
                            // click would open the list again after a choice.
                            if e.is_keyboard() {
                                return;
                            }
                            window.focus(&this.focus, cx);
                            this.set_open(!this.open, cx);
                        }))
                })
                .focus_visible(move |s| s.border_color(ring)),
            text::SM,
        )
        .when_some(shown.as_ref().and_then(|(_, icon)| *icon), |d, icon| {
            d.child(Icon::new(icon).size(IconSize::Sm))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .when_some(shown.map(|(label, _)| label), ParentElement::child),
        )
        .child(Icon::new(IconName::ChevronDown).size(IconSize::Sm));

        let list = self.open.then(|| self.list(&name, cx));

        div()
            .flex()
            .flex_col()
            .w_full()
            .child(trigger)
            .when_some(list, ParentElement::child)
    }
}

impl Select {
    #[allow(
        clippy::too_many_lines,
        reason = "the search row, the empty row and the options"
    )]
    fn list(&self, name: &SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = theme(cx);
        {
            let visible = self.visible(cx);
            let search = self.searchable.then(|| {
                let empty = self.query.is_empty();
                text_size(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .h(px(nexora_ui::scale::row(28.0)))
                        .px(px(8.0))
                        .mb(px(4.0))
                        .border_b_1()
                        .border_color(theme.palette.border)
                        .text_color(if empty {
                            theme.palette.text_faint
                        } else {
                            theme.palette.text
                        }),
                    text::SM,
                )
                .child(Icon::new(IconName::Search).size(IconSize::Sm))
                .child(if empty {
                    tr(&msg!("ui-combobox-search").into(), cx)
                } else {
                    SharedString::from(self.query.clone())
                })
            });
            let none = (self.searchable && visible.is_empty()).then(|| {
                text_size(div().px(px(8.0)).py(px(6.0)), text::SM)
                    .text_color(theme.palette.text_faint)
                    .child(tr(&msg!("ui-combobox-empty").into(), cx))
            });
            let rows: Vec<_> = visible
                .into_iter()
                .filter_map(|i| self.options.get(i).map(|o| (i, o)))
                .map(|(i, option)| {
                    let label = tr(&option.label, cx);
                    let selected = self.value.as_ref() == Some(&option.value);
                    let highlighted = i == self.highlighted;
                    text_size(
                        div()
                            .id(i)
                            .accessible(Role::ListBoxOption, label.clone())
                            .aria_selected(selected)
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(nexora_ui::scale::row(28.0)))
                            .px(px(8.0))
                            .rounded(px(radius::SM))
                            .cursor_pointer()
                            .text_color(theme.palette.text)
                            .when(highlighted, |d| d.bg(theme.palette.surface_hover))
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if this.highlighted != i {
                                    this.highlighted = i;
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| this.choose(i, window, cx))),
                        text::SM,
                    )
                    .when_some(option.icon, |d, icon| d.child(Icon::new(icon).size(IconSize::Sm)))
                    .child(div().flex_1().child(label))
                    .when(selected, |d| {
                        d.child(
                            Icon::new(IconName::Check)
                                .size(IconSize::Sm)
                                .color(theme.accent_text()),
                        )
                    })
                })
                .collect();
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.0))
                    .child(
                        div()
                            .id("select-list")
                            .accessible(Role::ListBox, name.clone())
                            .occlude()
                            .mt(px(4.0))
                            .min_w(px(180.0))
                            .max_h(px(320.0))
                            .overflow_y_scroll()
                            .p(px(4.0))
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(theme.palette.border)
                            .bg(theme.palette.bg_elevated)
                            .shadow_lg()
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.set_open(false, cx)))
                            .children(search)
                            .children(none)
                            .children(rows)
                            .scrollbar(),
                    ),
            )
            .with_priority(dropdown_priority(cx))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_keeps_the_labels_containing_the_letters() {
        let labels: Vec<String> = ["AbdelRMB/NEXORA", "owner/monitoring", "Nexus"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(search_matches(&labels, "nex"), vec![0, 2]);
        assert_eq!(search_matches(&labels, "MONI"), vec![1]);
        assert_eq!(search_matches(&labels, ""), vec![0, 1, 2]);
        assert_eq!(search_matches(&labels, "zzz"), Vec::<usize>::new());
    }

    #[test]
    fn typeahead_finds_the_next_label_starting_with_the_letters() {
        let labels: Vec<String> = ["System", "Dark", "Light", "Default"].map(String::from).to_vec();
        assert_eq!(typeahead_match(&labels, "d", 0), Some(1));
        assert_eq!(
            typeahead_match(&labels, "d", 2),
            Some(3),
            "searches from the given index"
        );
        assert_eq!(typeahead_match(&labels, "D", 4), Some(1), "wraps");
        assert_eq!(typeahead_match(&labels, "li", 0), Some(2));
        assert_eq!(typeahead_match(&labels, "x", 0), None);
    }
}
