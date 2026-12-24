//! The dialog that asks for the variables of a snippet, then copies it.

use std::collections::BTreeMap;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_i18n::{Text, msg};
use nexora_snippets::{Snippet, Variable, fill, variables};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonVariant, IconName};

use crate::dialogs::DialogDone;
use crate::snippets::Snippets;

/// Lines of the code shown at most.
const MAX_LINES: usize = 100;

/// The dialog.
pub(crate) struct FillDialog {
    snippets: Snippets,
    snippet: Snippet,
    fields: Vec<(Variable, Entity<TextField>)>,
    preview: Entity<CodeBlock>,
    cancel: FocusHandle,
    copy: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for FillDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FillDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<DialogDone> for FillDialog {}

fn first_lines(code: &str) -> String {
    code.trim_end()
        .lines()
        .take(MAX_LINES)
        .collect::<Vec<_>>()
        .join("\n")
}

impl FillDialog {
    /// Opens the dialog, the focus in the first variable.
    pub(crate) fn new(
        snippets: Snippets,
        snippet: Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        let fields: Vec<_> = variables(&snippet.code)
            .into_iter()
            .map(|variable| {
                let name = Text::data(variable.name.clone());
                let field = cx.new(|cx| TextField::new(name.clone(), name, window, cx));
                subscriptions.push(cx.subscribe(&field, |this: &mut Self, _, _: &Changed, cx| {
                    this.refresh(cx);
                }));
                subscriptions.push(cx.subscribe_in(
                    &field,
                    window,
                    |this: &mut Self, _, _: &Submitted, window, cx| this.finish(window, cx),
                ));
                (variable, field)
            })
            .collect();
        let (cancel, copy) = (cx.focus_handle(), cx.focus_handle());
        let mut handles: Vec<_> = fields.iter().map(|(_, f)| f.focus_handle(cx)).collect();
        handles.extend([cancel.clone(), copy.clone()]);
        let first = handles[0].clone();
        dialog::open(handles, window, cx);
        window.focus(&first, cx);
        let shown = first_lines(&fill(&snippet.code, &BTreeMap::new()));
        let language = snippet.language.clone();
        Self {
            snippets,
            snippet,
            fields,
            preview: cx.new(|cx| CodeBlock::new(shown, language, cx).no_copy()),
            cancel,
            copy,
            _subscriptions: subscriptions,
        }
    }

    fn filled(&self, cx: &gpui::App) -> String {
        let values = self
            .fields
            .iter()
            .map(|(v, field)| (v.number, field.read(cx).text(cx).to_string()))
            .collect();
        fill(&self.snippet.code, &values)
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let shown = first_lines(&self.filled(cx));
        let language = self.snippet.language.clone();
        self.preview.update(cx, |p, cx| p.set_code(shown, language, cx));
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.filled(cx);
        super::copy_text(&self.snippets, &self.snippet, code, cx);
        Self::close(window, cx);
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(DialogDone(None));
    }
}

impl Render for FillDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("fill-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("fill-copy", msg!("snippets-copy"))
                    .variant(ButtonVariant::Primary)
                    .icon(IconName::Copy)
                    .track_focus(&self.copy)
                    .on_click(cx.listener(|this, _, window, cx| this.finish(window, cx))),
            );
        Dialog::new(msg!("snippets-fillTitle", title = self.snippet.title.clone()))
            .description(msg!("snippets-fillDescription"))
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .children(
                        self.fields
                            .iter()
                            .map(|(v, field)| Field::new(Text::data(v.name.clone()), field.clone())),
                    )
                    .child(
                        div()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&msg!("snippets-fillPreview"), cx)),
                    )
                    .child(
                        div()
                            .id("fill-preview")
                            .max_h(px(220.0))
                            .overflow_y_scroll()
                            .child(self.preview.clone())
                            .scrollbar(),
                    ),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}
