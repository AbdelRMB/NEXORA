//! The outline of the file shown: its functions, types, headings…, beside
//! its text. The palette lists the same symbols (Ctrl+Shift+O).

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, uniform_list,
};
use nexora_i18n::{Msg, msg};
use nexora_settings::definitions as keys;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::code::{Symbol, SymbolKind, outline};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Icon, IconName, IconSize};

use super::preview::FilePreview;

/// Width of the outline.
const WIDTH: f32 = 240.0;
/// Under this width of the window, the text keeps all the room.
const ROOM: f32 = 1000.0;
/// Pause in the typing before the text is read again.
const PAUSE: Duration = Duration::from_millis(300);

/// The icon of a symbol.
pub(crate) const fn icon_of(kind: SymbolKind) -> IconName {
    match kind {
        SymbolKind::Function => IconName::Code,
        SymbolKind::Type => IconName::Box,
        SymbolKind::Module => IconName::Layers,
        SymbolKind::Value => IconName::CircleDot,
        SymbolKind::Heading => IconName::Heading,
    }
}

/// The symbol that holds `line` (from 1): the last one that starts before.
fn current(symbols: &[Symbol], line: usize) -> Option<usize> {
    symbols.partition_point(|s| s.line <= line).checked_sub(1)
}

impl FilePreview {
    /// The text edited and its language, to read its symbols.
    pub(super) fn readable(&self, cx: &gpui::App) -> Option<(String, String)> {
        self.editing.is_some().then(|| {
            (
                self.editor.read(cx).lines().join("\n"),
                super::language_of(&self.path),
            )
        })
    }

    pub(super) fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        let on = !self.settings.bool(keys::EDITOR_OUTLINE);
        if let Err(e) = self
            .settings
            .set(&[(keys::EDITOR_OUTLINE, serde_json::json!(on))])
        {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        self.read_outline(Duration::ZERO, cx);
        cx.notify();
    }

    /// Reads the outline again once typing pauses, if it is shown.
    pub(super) fn outline_later(&mut self, cx: &mut Context<Self>) {
        self.read_outline(PAUSE, cx);
    }

    pub(super) fn read_outline(&mut self, pause: Duration, cx: &mut Context<Self>) {
        if !self.settings.bool(keys::EDITOR_OUTLINE) {
            self.outline = None;
            self.outlining = None;
            return;
        }
        self.outlining = Some(cx.spawn(async move |this, cx| {
            if !pause.is_zero() {
                cx.background_executor().timer(pause).await;
            }
            let Ok(Some((text, language))) = this.update(cx, |this, cx| this.readable(cx)) else {
                return;
            };
            let symbols = cx
                .background_spawn(async move { outline(&text, &language) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.outline = Some(Rc::new(symbols));
                cx.notify();
            });
        }));
    }

    /// The outline beside the text, when there is room.
    pub(super) fn outline_panel(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let symbols = self.outline.clone().filter(|_| {
            self.reads_text()
                && self.settings.bool(keys::EDITOR_OUTLINE)
                && nexora_ui::scale::logical(window.viewport_size().width) >= ROOM
        })?;
        let p = theme.palette;
        let here = current(&symbols, self.editor.read(cx).position().0);
        let body = if symbols.is_empty() {
            div()
                .px(px(12.0))
                .py(px(8.0))
                .text_color(p.text_faint)
                .child(t(&msg!("files-outline-empty"), cx))
                .into_any_element()
        } else {
            uniform_list(
                "file-outline",
                symbols.len(),
                cx.processor(move |_, range: Range<usize>, _, cx| {
                    let theme = cx.global::<Theme>().clone();
                    range
                        .map(|i| symbol_row(i, &symbols[i], here == Some(i), &theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .px(px(4.0))
            .scrollbar()
            .into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(WIDTH))
                .h_full()
                .border_l_1()
                .border_color(p.border)
                .text_size(text_px(text::XS.size))
                .child(
                    div()
                        .flex_none()
                        .px(px(12.0))
                        .py(px(6.0))
                        .text_color(p.text_muted)
                        .child(t(&msg!("files-outline-title"), cx)),
                )
                .child(body)
                .into_any_element(),
        )
    }
}

fn symbol_row(
    i: usize,
    symbol: &Symbol,
    here: bool,
    theme: &Theme,
    cx: &mut Context<FilePreview>,
) -> AnyElement {
    let p = theme.palette;
    let (line, column) = (symbol.line, symbol.column);
    let name = SharedString::from(symbol.name.clone());
    #[allow(clippy::cast_precision_loss, reason = "a few levels")]
    let indent = symbol.depth.min(8) as f32 * 12.0;
    div()
        .id(("outline", i))
        .accessible(Role::Button, name.clone())
        .flex()
        .items_center()
        .gap(px(6.0))
        .w_full()
        .h(px(24.0))
        .pl(px(8.0 + indent))
        .pr(px(8.0))
        .rounded(px(radius::SM))
        .cursor_pointer()
        .hover(|s| s.bg(p.surface_hover))
        .when(here, |d| d.bg(p.surface_hover))
        .text_color(if here { p.text } else { p.text_muted })
        .child(
            Icon::new(icon_of(symbol.kind))
                .size(IconSize::Xs)
                .color(p.text_faint),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.go_to(line, column, cx);
            this.focus_text(window, cx);
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_is_in_the_last_symbol_started() {
        let at = |line| Symbol {
            name: String::new(),
            kind: SymbolKind::Function,
            line,
            column: 1,
            depth: 0,
        };
        let symbols = [at(3), at(8)];
        assert_eq!(current(&symbols, 1), None);
        assert_eq!(current(&symbols, 3), Some(0));
        assert_eq!(current(&symbols, 20), Some(1));
    }
}
