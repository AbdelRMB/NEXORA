//! Feedback and small data displays: spinner, skeleton, progress bar, badge,
//! tag, status dot, and the empty, error and offline states of a view.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, ClickEvent, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, relative,
};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;
use nexora_ui::theme::{Rgb, Theme, radius, text};

use crate::IconName;
use crate::button::{Button, ButtonVariant, IconButton, OnClick};
use crate::icon::{Icon, IconSize};
use crate::style::{text_size, theme, tr};

/// A busy indicator. With a label it is announced; without, decorative.
#[derive(Debug, IntoElement)]
pub struct Spinner {
    size: IconSize,
    label: Option<Text>,
}

impl Spinner {
    /// A small spinner.
    #[must_use]
    pub fn new() -> Self {
        Self {
            size: IconSize::Sm,
            label: None,
        }
    }

    /// The size.
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// Announced as `label`.
    #[must_use]
    pub fn label(mut self, label: impl Into<Text>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let icon = Icon::new(IconName::LoaderCircle).size(self.size).spin();
        let icon = match self.label {
            Some(label) => icon.label(label),
            None => icon,
        };
        late("spinner-late", div().flex_none().child(icon))
    }
}

/// What says that something is coming waits this long before it shows: most
/// of the time the content is there first, and nothing blinks.
const PATIENCE: Duration = Duration::from_millis(400);

/// `element`, invisible until [`PATIENCE`] is over. Its place is kept.
fn late(id: impl Into<ElementId>, element: gpui::Div) -> impl IntoElement {
    element.with_animation(id, Animation::new(PATIENCE), |d, delta| {
        d.opacity(if delta < 1.0 { 0.0 } else { 1.0 })
    })
}

/// A placeholder that pulses while content loads (hidden from screen readers).
#[derive(Debug, IntoElement)]
pub struct Skeleton {
    id: ElementId,
    width: Option<f32>,
    height: f32,
}

impl Skeleton {
    /// A line of `height` pixels, full width.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, height: f32) -> Self {
        Self {
            id: id.into(),
            width: None,
            height,
        }
    }

    /// A fixed width.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "late".into());
        late(id, div().w_full().child(self.block(cx)))
    }
}

impl Skeleton {
    fn block(self, cx: &App) -> gpui::AnyElement {
        let theme = theme(cx);
        let block = div()
            .h(px(self.height))
            .map(|d| match self.width {
                Some(w) => d.w(px(w)),
                None => d.w_full(),
            })
            .rounded(px(radius::MD))
            .bg(theme.palette.surface);
        if theme.reduce_motion {
            block.into_any_element()
        } else {
            block
                .with_animation(
                    self.id,
                    Animation::new(Duration::from_millis(2000)).repeat(),
                    |d, delta| {
                        // Like `animate-pulse`: full, half, full.
                        let opacity = 1.0 - 0.5 * (1.0 - (delta * 2.0 - 1.0).abs());
                        d.opacity(opacity)
                    },
                )
                .into_any_element()
        }
    }
}

/// A progress bar, announced with its value; `None` is indeterminate.
#[derive(Debug, IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    value: Option<f64>,
    max: f64,
    label: Text,
}

impl ProgressBar {
    /// `value` out of `max` (`None`: indeterminate), named `label`.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, value: Option<f64>, max: f64, label: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            value,
            max,
            label: label.into(),
        }
    }

    /// The filled fraction, from 0 to 1.
    #[must_use]
    pub fn fraction(&self) -> Option<f32> {
        // A fraction for drawing: precision is irrelevant.
        #[allow(clippy::cast_possible_truncation)]
        self.value.map(|v| {
            if self.max > 0.0 {
                (v / self.max).clamp(0.0, 1.0) as f32
            } else {
                0.0
            }
        })
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let fraction = self.fraction();
        let label = tr(&self.label, cx);
        div()
            .id(self.id)
            .accessible(Role::ProgressIndicator, label)
            .when_some(self.value, |d, v| {
                d.aria_numeric_value(v)
                    .aria_min_numeric_value(0.0)
                    .aria_max_numeric_value(self.max)
            })
            .relative()
            .h(px(6.0))
            .w_full()
            .overflow_hidden()
            .rounded_full()
            .bg(theme.palette.surface)
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(theme.accent.color)
                    .map(|d| match fraction {
                        Some(f) => d.w(relative(f)),
                        None => d.w(relative(1.0 / 3.0)).opacity(0.6),
                    }),
            )
    }
}

/// The colour of a status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Neutral.
    #[default]
    Neutral,
    /// The accent.
    Accent,
    /// Success.
    Success,
    /// Warning.
    Warning,
    /// Danger.
    Danger,
    /// Information.
    Info,
}

impl Tone {
    /// Foreground and background of the tone.
    #[must_use]
    pub fn colors(self, theme: &Theme) -> (Hsla, Hsla) {
        let p = theme.palette;
        let soft = |c: Rgb| -> (Hsla, Hsla) { (c.into(), c.alpha(0.15).into()) };
        match self {
            Tone::Neutral => (p.text_muted.into(), p.surface.into()),
            Tone::Accent => (theme.accent_text().into(), theme.accent_subtle().into()),
            Tone::Success => soft(p.success),
            Tone::Warning => soft(p.warning),
            Tone::Danger => soft(p.danger),
            Tone::Info => soft(p.info),
        }
    }
}

/// A small rounded count or label.
#[derive(Debug, IntoElement)]
pub struct Badge {
    text: Text,
    tone: Tone,
    shrink: bool,
}

impl Badge {
    /// A neutral badge.
    #[must_use]
    pub fn new(text: impl Into<Text>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Neutral,
            shrink: false,
        }
    }

    /// Gives way when the room is short: the text ends with an ellipsis
    /// instead of being cut.
    #[must_use]
    pub fn shrink(mut self) -> Self {
        self.shrink = true;
        self
    }

    /// The tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let (fg, bg) = self.tone.colors(&theme);
        text_size(
            div()
                .flex()
                .when(self.shrink, |d| {
                    d.flex_shrink_1().min_w_0().max_w_full().overflow_hidden()
                })
                .when(!self.shrink, Styled::flex_none)
                .items_center()
                .justify_center()
                .h(px(18.0))
                .min_w(px(18.0))
                .px(px(6.0))
                .rounded_full()
                .bg(bg)
                .text_color(fg)
                .font_weight(FontWeight::MEDIUM),
            text::XS2,
        )
        .child(div().min_w_0().truncate().child(tr(&self.text, cx)))
    }
}

/// A label in a colour chosen by the user (`#rrggbb`), removable.
#[derive(IntoElement)]
pub struct Tag {
    id: ElementId,
    text: Text,
    color: Option<Rgb>,
    on_remove: Option<OnClick>,
}

impl std::fmt::Debug for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tag")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl Tag {
    /// A tag showing `text` (usually data: the tag name).
    #[must_use]
    pub fn new(id: impl Into<ElementId>, text: impl Into<Text>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            color: None,
            on_remove: None,
        }
    }

    /// Its colour.
    #[must_use]
    pub fn color(mut self, color: Option<Rgb>) -> Self {
        self.color = color;
        self
    }

    /// Shows a remove button.
    #[must_use]
    pub fn on_remove(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for Tag {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let name = tr(&self.text, cx);
        let (border, bg): (Hsla, Hsla) = match self.color {
            Some(c) => (c.alpha(0.45).into(), c.alpha(0.14).into()),
            None => (theme.palette.border.into(), gpui::transparent_black()),
        };
        let remove = self.on_remove.map(|handler| {
            let id: SharedString = format!("{:?}-remove", self.id).into();
            IconButton::new(
                ElementId::Name(id),
                IconName::X,
                msg!("ui-multiSelect-remove", label = name.to_string()),
            )
            .size(crate::ButtonSize::Xs)
            .no_tooltip()
            .on_click(move |e, w, cx| handler(e, w, cx))
        });
        text_size(
            div()
                .id(self.id)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(border)
                .bg(bg)
                .text_color(theme.palette.text),
            text::XS,
        )
        .when_some(self.color, |d, c| {
            d.child(div().size(px(6.0)).rounded_full().bg(c))
        })
        .child(name)
        .when_some(remove, ParentElement::child)
    }
}

/// A coloured dot, optionally named for screen readers.
#[derive(Debug, IntoElement)]
pub struct StatusDot {
    tone: Tone,
    label: Option<Text>,
}

impl StatusDot {
    /// A dot of `tone`.
    #[must_use]
    pub fn new(tone: Tone) -> Self {
        Self { tone, label: None }
    }

    /// Named `label`.
    #[must_use]
    pub fn label(mut self, label: impl Into<Text>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let (fg, _) = self.tone.colors(&theme);
        let dot = div().size(px(8.0)).flex_none().rounded_full().bg(fg);
        match self.label.map(|l| tr(&l, cx)) {
            Some(label) => dot
                .id(ElementId::Name(format!("dot:{label}").into()))
                .accessible(Role::Image, label)
                .into_any_element(),
            None => dot.into_any_element(),
        }
    }
}

/// A state written next to its dot: quieter than a [`Badge`] in the rows of
/// a list, where many are shown at once.
#[derive(Debug, IntoElement)]
pub struct StatusText {
    tone: Tone,
    text: Text,
}

impl StatusText {
    /// `text` next to a dot of `tone`.
    #[must_use]
    pub fn new(tone: Tone, text: impl Into<Text>) -> Self {
        Self {
            tone,
            text: text.into(),
        }
    }
}

impl RenderOnce for StatusText {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        text_size(div(), text::XS)
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(8.0))
            .text_color(theme.palette.text_muted)
            .child(StatusDot::new(self.tone))
            .child(div().min_w_0().truncate().child(tr(&self.text, cx)))
    }
}

/// An empty view or list: icon, title, explanation and an optional action.
#[derive(IntoElement)]
pub struct EmptyState {
    icon: IconName,
    title: Text,
    description: Option<Text>,
    action: Option<gpui::AnyElement>,
}

impl std::fmt::Debug for EmptyState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmptyState")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl EmptyState {
    /// An empty state with `icon` and `title`.
    #[must_use]
    pub fn new(icon: IconName, title: impl Into<Text>) -> Self {
        Self {
            icon,
            title: title.into(),
            description: None,
            action: None,
        }
    }

    /// An explanation below the title.
    #[must_use]
    pub fn description(mut self, description: impl Into<Text>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An action (usually a button).
    #[must_use]
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .p(px(24.0))
            .size_full()
            .child(
                div().pb(px(8.0)).child(
                    Icon::new(self.icon)
                        .size(IconSize::Lg)
                        .color(theme.palette.text_faint),
                ),
            )
            .child({
                let title = tr(&self.title, cx);
                text_size(div(), text::BASE)
                    .id(ElementId::Name(format!("empty-title-{title}").into()))
                    .accessible(Role::Heading, title.clone())
                    .aria_level(2)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.palette.text)
                    .child(title)
            })
            .when_some(self.description, |d, desc| {
                let desc = tr(&desc, cx);
                d.child(
                    text_size(div(), text::SM)
                        .id(ElementId::Name(format!("empty-description-{desc}").into()))
                        .accessible(Role::Label, desc.clone())
                        .aria_value(desc.clone())
                        .max_w(px(440.0))
                        .text_center()
                        .text_color(theme.palette.text_muted)
                        .child(desc),
                )
            })
            .when_some(self.action, |d, a| d.child(div().pt(px(8.0)).child(a)))
    }
}

/// A view that failed: translated error, technical details on demand, and a
/// retry button.
#[derive(IntoElement)]
pub struct ErrorState {
    id: ElementId,
    message: Text,
    /// The code and its parameters, one per line: never shown translated.
    details: SharedString,
    title: Option<Text>,
    on_retry: Option<OnClick>,
}

impl std::fmt::Debug for ErrorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ErrorState")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl ErrorState {
    /// The state of an application error.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, error: &nexora_core::AppError) -> Self {
        let mut details = error.code().to_string();
        for (key, value) in error.params() {
            details.extend(["\n", key.as_str(), ": ", value.as_str()]);
        }
        Self {
            id: id.into(),
            message: nexora_i18n::Msg::error(error).into(),
            details: details.into(),
            title: None,
            on_retry: None,
        }
    }

    /// A title instead of « Something went wrong ».
    #[must_use]
    pub fn title(mut self, title: impl Into<Text>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Shows a retry button.
    #[must_use]
    pub fn on_retry(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_retry = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for ErrorState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let open = window.use_keyed_state(
            ElementId::Name(format!("{:?}-details-open", self.id).into()),
            cx,
            |_, _| false,
        );
        let shown = *open.read(cx);
        let toggle = Button::new(
            ElementId::Name(format!("{:?}-details", self.id).into()),
            msg!("ui-errorState-details"),
        )
        .icon(if shown {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        })
        .variant(ButtonVariant::Ghost)
        .size(crate::button::ButtonSize::Xs)
        .on_click(move |_, _, cx| {
            open.update(cx, |o, cx| {
                *o = !*o;
                cx.notify();
            });
        });
        let details = shown.then(|| {
            text_size(div(), text::XS)
                .max_w(px(420.0))
                .p(px(8.0))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.bg_subtle)
                .text_color(theme.palette.text_muted)
                .font(nexora_ui::fonts::mono())
                .whitespace_normal()
                .child(self.details.clone())
        });
        let title = self.title.unwrap_or_else(|| msg!("ui-errorState-title").into());
        let retry = self.on_retry.map(|handler| {
            Button::new(
                ElementId::Name(format!("{:?}-retry", self.id).into()),
                msg!("ui-errorState-retry"),
            )
            .icon(IconName::RotateCw)
            .variant(ButtonVariant::Secondary)
            .on_click(move |e, w, cx| handler(e, w, cx))
        });
        div()
            .id(self.id)
            .role(Role::Alert)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .p(px(32.0))
            .size_full()
            .child(
                Icon::new(IconName::CircleX)
                    .size(IconSize::Lg)
                    .color(theme.palette.danger),
            )
            .child(
                text_size(div(), text::BASE)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.palette.text)
                    .child(tr(&title, cx)),
            )
            .child(
                text_size(div(), text::SM)
                    .max_w(px(420.0))
                    .text_center()
                    .text_color(theme.palette.text_muted)
                    .child(tr(&self.message, cx)),
            )
            .when_some(retry, |d, r| d.child(div().pt(px(8.0)).child(r)))
            .child(toggle)
            .children(details)
    }
}

/// The banner shown while the computer is offline.
#[derive(Debug, IntoElement)]
pub struct OfflineBanner;

impl RenderOnce for OfflineBanner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = theme(cx);
        let (fg, bg) = Tone::Warning.colors(&theme);
        text_size(
            div()
                .id("offline-banner")
                .role(Role::Status)
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(6.0))
                .bg(bg)
                .text_color(fg),
            text::XS,
        )
        .child(Icon::new(IconName::WifiOff).size(IconSize::Sm).color(fg))
        .child(nexora_ui::i18n::t(&msg!("ui-offline-message"), cx))
    }
}
