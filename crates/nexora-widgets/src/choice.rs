//! Choices: checkbox, switch, radio group and segmented control. They are
//! controlled: the view keeps the value and receives the new one.
//! A click, Space or Enter toggles; arrows move inside a group.

use std::rc::Rc;

use gpui::{
    App, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Toggled, Window, div,
    prelude::FluentBuilder,
};
use nexora_i18n::Text;
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{radius, text};

use crate::IconName;
use crate::icon::{Icon, IconSize};
use crate::style::{ring, text_size, theme, tr};

/// Receives the new value of a control.
pub type OnChange<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A checkbox with its label.
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: Text,
    checked: bool,
    disabled: bool,
    on_change: Option<OnChange<bool>>,
    focus: Option<FocusHandle>,
}

impl std::fmt::Debug for Checkbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checkbox")
            .field("checked", &self.checked)
            .finish_non_exhaustive()
    }
}

impl Checkbox {
    /// A checkbox named `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<Text>, checked: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked,
            disabled: false,
            on_change: None,
            focus: None,
        }
    }

    /// Takes the focus through `focus` (a dialog lists it in its Tab order).
    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Refuses changes.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Receives the new state.
    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let label = tr(&self.label, cx);
        let checked = self.checked;
        let ring = ring(&theme);
        let (bg, border): (Hsla, Hsla) = if checked {
            (theme.accent.color.into(), theme.accent.color.into())
        } else {
            (theme.palette.bg.into(), theme.palette.border_strong.into())
        };
        text_size(
            div()
                .id(self.id)
                .accessible(Role::CheckBox, label.clone())
                .aria_toggled(if checked { Toggled::True } else { Toggled::False })
                .when(!self.disabled, |d| match self.focus.as_ref() {
                    Some(focus) => d.track_focus(&focus.clone().tab_stop(true)).cursor_pointer(),
                    None => d.tab_index(0).cursor_pointer(),
                })
                .when(self.disabled, |d| d.opacity(0.5))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(theme.palette.text),
            text::SM,
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(16.0))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(border)
                .bg(bg)
                .when(checked, |d| {
                    d.child(
                        Icon::new(IconName::Check)
                            .size(IconSize::Xs)
                            .color(theme.accent.fg),
                    )
                }),
        )
        // A long label wraps instead of leaving its container.
        .child(div().flex_1().min_w_0().child(label))
        .focus_visible(move |s| s.text_color(ring))
        .when_some(self.on_change.filter(|_| !self.disabled), |d, handler| {
            d.on_click(move |_, window, cx| handler(!checked, window, cx))
        })
    }
}

/// An on/off switch with its label and an optional description.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: Text,
    description: Option<Text>,
    on: bool,
    disabled: bool,
    bare: bool,
    on_change: Option<OnChange<bool>>,
    focus: Option<FocusHandle>,
}

impl std::fmt::Debug for Switch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Switch")
            .field("on", &self.on)
            .finish_non_exhaustive()
    }
}

impl Switch {
    /// A switch named `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, label: impl Into<Text>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            on,
            disabled: false,
            bare: false,
            on_change: None,
            focus: None,
        }
    }

    /// Draws the switch alone: what it is about is written beside it, and
    /// its label is only read by assistive tools.
    #[must_use]
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// A line below the label.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Takes the focus through `focus` (a dialog lists it in its Tab order).
    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Refuses changes.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Receives the new state.
    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let label = tr(&self.label, cx);
        let on = self.on;
        let ring = ring(&theme);
        let track: Hsla = if on {
            theme.accent.color.into()
        } else {
            theme.palette.border_strong.into()
        };
        div()
            .id(self.id)
            .accessible(Role::Switch, label.clone())
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .when(!self.disabled, |d| match self.focus.as_ref() {
                Some(focus) => d.track_focus(&focus.clone().tab_stop(true)).cursor_pointer(),
                None => d.tab_index(0).cursor_pointer(),
            })
            .when(self.disabled, |d| d.opacity(0.5))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .when(!self.bare, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            text_size(div(), text::SM)
                                .text_color(theme.palette.text)
                                .child(label),
                        )
                        .when_some(self.description, |d, desc| {
                            d.child(
                                text_size(div(), text::XS)
                                    .text_color(theme.palette.text_muted)
                                    .child(tr(&desc, cx)),
                            )
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .w(px(32.0))
                    .h(px(18.0))
                    .p(px(2.0))
                    .rounded_full()
                    .bg(track)
                    .when(on, Styled::justify_end)
                    .child(div().size(px(14.0)).rounded_full().bg(gpui::white())),
            )
            .focus_visible(move |s| s.border_color(ring))
            .when_some(self.on_change.filter(|_| !self.disabled), |d, handler| {
                d.on_click(move |_, window, cx| handler(!on, window, cx))
            })
    }
}

/// An option of a radio group or segmented control.
#[derive(Clone, Debug)]
pub struct Choice {
    /// The value given back when chosen.
    pub value: SharedString,
    /// Its label.
    pub label: Text,
    /// An explanation below the label (radio groups only).
    pub description: Option<Text>,
}

impl Choice {
    /// An option `value` labelled `label`.
    #[must_use]
    pub fn new(value: impl Into<SharedString>, label: impl Into<Text>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
        }
    }

    /// An explanation.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// The value after `current` in `options` (wrapping), for arrow keys.
#[must_use]
pub fn step(options: &[Choice], current: &str, forward: bool) -> Option<SharedString> {
    let n = options.len();
    if n == 0 {
        return None;
    }
    let i = options.iter().position(|o| o.value == current).unwrap_or(0);
    let next = if forward { (i + 1) % n } else { (i + n - 1) % n };
    Some(options[next].value.clone())
}

fn arrow_handler(
    options: Rc<Vec<Choice>>,
    current: SharedString,
    handler: OnChange<SharedString>,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let forward = match event.keystroke.key.as_str() {
            "down" | "right" => true,
            "up" | "left" => false,
            _ => return,
        };
        if let Some(value) = step(&options, &current, forward) {
            cx.stop_propagation();
            handler(value, window, cx);
        }
    }
}

/// Exclusive options, one per line, moved through with the arrows.
#[derive(IntoElement)]
pub struct RadioGroup {
    id: ElementId,
    label: Text,
    options: Vec<Choice>,
    value: SharedString,
    on_change: Option<OnChange<SharedString>>,
}

impl std::fmt::Debug for RadioGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RadioGroup")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

impl RadioGroup {
    /// A group named `label` whose chosen option is `value`.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<Text>,
        options: Vec<Choice>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            value: value.into(),
            on_change: None,
        }
    }

    /// Receives the chosen value.
    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for RadioGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let options = Rc::new(self.options);
        let rows: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(i, option)| {
                let chosen = option.value == self.value;
                let label = tr(&option.label, cx);
                let value = option.value.clone();
                let handler = self.on_change.clone();
                let border: Hsla = if chosen {
                    theme.accent.color.into()
                } else {
                    theme.palette.border_strong.into()
                };
                div()
                    .id(i)
                    .accessible(Role::RadioButton, label.clone())
                    .aria_selected(chosen)
                    .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(options.len())
                    // Only the chosen option is in the Tab order, like a native group.
                    .when(chosen, |d| d.tab_index(0))
                    .cursor_pointer()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .mt(px(2.0))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(16.0))
                            .rounded_full()
                            .border_1()
                            .border_color(border)
                            .when(chosen, |d| {
                                d.child(div().size(px(8.0)).rounded_full().bg(theme.accent.color))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                text_size(div(), text::SM)
                                    .text_color(theme.palette.text)
                                    .child(label),
                            )
                            .when_some(option.description.as_ref(), |d, desc| {
                                d.child(
                                    text_size(div(), text::XS)
                                        .text_color(theme.palette.text_muted)
                                        .child(tr(desc, cx)),
                                )
                            }),
                    )
                    .focus_visible(move |s| s.text_color(ring))
                    .when_some(handler, |d, handler| {
                        d.on_click(move |_, window, cx| handler(value.clone(), window, cx))
                    })
            })
            .collect();
        let group = div()
            .id(self.id)
            .accessible(Role::RadioGroup, tr(&self.label, cx))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(rows);
        match self.on_change {
            Some(handler) => group
                .on_key_down(arrow_handler(options, self.value, handler))
                .into_any_element(),
            None => group.into_any_element(),
        }
    }
}

/// Exclusive options side by side (theme, list or cards…).
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    label: Text,
    options: Vec<Choice>,
    value: SharedString,
    on_change: Option<OnChange<SharedString>>,
    fill: bool,
    focus: Option<FocusHandle>,
}

impl std::fmt::Debug for SegmentedControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentedControl")
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}

impl SegmentedControl {
    /// A control named `label` whose chosen option is `value`.
    #[must_use]
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<Text>,
        options: Vec<Choice>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            value: value.into(),
            on_change: None,
            fill: false,
            focus: None,
        }
    }

    /// Receives the chosen value.
    #[must_use]
    pub fn on_change(mut self, handler: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// The chosen option takes the focus through `focus` (a dialog lists it
    /// in its Tab order); the arrows change the choice.
    #[must_use]
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// Takes the whole width, shared by the options: a long label ends
    /// with an ellipsis instead of overflowing a narrow panel.
    #[must_use]
    pub const fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let ring = ring(&theme);
        let options = Rc::new(self.options);
        let segments: Vec<_> = options
            .iter()
            .enumerate()
            .map(|(i, option)| {
                let chosen = option.value == self.value;
                let label = tr(&option.label, cx);
                let value = option.value.clone();
                let handler = self.on_change.clone();
                text_size(
                    div()
                        .id(i)
                        .accessible(Role::RadioButton, label.clone())
                        .aria_selected(chosen)
                        .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
                        .when(chosen, |d| match &self.focus {
                            Some(focus) => d.track_focus(&focus.clone().tab_index(0).tab_stop(true)),
                            None => d.tab_index(0),
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        // Each option is as wide as its label, the room left shared.
                        .when(self.fill, |d| {
                            d.flex_grow(1.0).flex_shrink_1().min_w_0().justify_center()
                        })
                        .h(px(24.0))
                        .px(px(if self.fill { 6.0 } else { 10.0 }))
                        .rounded(px(radius::SM))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .font_weight(FontWeight::MEDIUM)
                        .map(|d| {
                            if chosen {
                                d.bg(theme.palette.bg_elevated)
                                    .text_color(theme.palette.text)
                                    .shadow_sm()
                            } else {
                                d.text_color(theme.palette.text_muted)
                                    .hover(|s| s.text_color(theme.palette.text))
                            }
                        }),
                    text::XS,
                )
                .child(div().min_w_0().truncate().child(label))
                .focus_visible(move |s| s.border_color(ring))
                .when_some(handler, |d, handler| {
                    d.on_click(move |_, window, cx| handler(value.clone(), window, cx))
                })
            })
            .collect();
        let group = div()
            .id(self.id)
            .accessible(Role::RadioGroup, tr(&self.label, cx))
            .flex()
            .map(|d| {
                if self.fill {
                    d.w_full()
                } else {
                    d.flex_none().self_start()
                }
            })
            .items_center()
            .gap(px(2.0))
            .p(px(2.0))
            .rounded(px(radius::MD))
            .bg(theme.palette.surface)
            .children(segments);
        match self.on_change {
            Some(handler) => group
                .on_key_down(arrow_handler(options, self.value, handler))
                .into_any_element(),
            None => group.into_any_element(),
        }
    }
}
