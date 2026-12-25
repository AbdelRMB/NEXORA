//! What a file of snippets would bring, before anything is written.

use gpui::{
    AppContext, Context, EventEmitter, FocusHandle, IntoElement, ParentElement, Render, Styled, Window, div,
};
use nexora_i18n::{Text, msg};
use nexora_snippets::{Duplicates, Library, Plan};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, RadioGroup};
use nexora_widgets::dialog::{self, Dialog};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonVariant};

use super::failed;
use crate::snippets::Snippets;

/// The dialog is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Imported;

/// The dialog.
pub(super) struct ImportDialog {
    snippets: Snippets,
    from: Text,
    library: Library,
    plan: Plan,
    duplicates: Duplicates,
    cancel: FocusHandle,
    import: FocusHandle,
    busy: bool,
}

impl std::fmt::Debug for ImportDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportDialog")
            .field("plan", &self.plan)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<Imported> for ImportDialog {}

fn code(duplicates: Duplicates) -> &'static str {
    match duplicates {
        Duplicates::Skip => "skip",
        Duplicates::Replace => "replace",
        Duplicates::Both => "both",
    }
}

impl ImportDialog {
    pub(super) fn new(
        snippets: Snippets,
        from: Text,
        library: Library,
        plan: Plan,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (cancel, import) = (cx.focus_handle(), cx.focus_handle());
        dialog::open(vec![import.clone(), cancel.clone()], window, cx);
        Self {
            snippets,
            from,
            library,
            plan,
            duplicates: Duplicates::default(),
            cancel,
            import,
            busy: false,
        }
    }

    fn close(window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(Imported);
    }

    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let (snippets, library, how) = (self.snippets.clone(), self.library.clone(), self.duplicates);
        let task = cx.background_spawn(async move { snippets.import(&library, how) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(done) => {
                        let count = done.added + done.replaced;
                        Toasts::success(
                            msg!("snippets-imported", count = count),
                            ToastOptions::default(),
                            cx,
                        );
                        Self::close(window, cx);
                    }
                    Err(e) => failed(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for ImportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.global::<Theme>().palette.text_muted;
        let this = cx.entity().downgrade();
        let choices = (self.plan.duplicates > 0).then(|| {
            let options = vec![
                Choice::new("skip", msg!("snippets-duplicates-skip")),
                Choice::new("replace", msg!("snippets-duplicates-replace")),
                Choice::new("both", msg!("snippets-duplicates-both")),
            ];
            let this = this.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(t(&msg!("snippets-importThere", count = self.plan.duplicates), cx))
                .child(
                    RadioGroup::new(
                        "snippets-duplicates",
                        msg!("snippets-importThere", count = self.plan.duplicates),
                        options,
                        code(self.duplicates),
                    )
                    .on_change(move |value, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.duplicates = match value.as_ref() {
                                "replace" => Duplicates::Replace,
                                "both" => Duplicates::Both,
                                _ => Duplicates::Skip,
                            };
                            cx.notify();
                        });
                    }),
                )
        });
        let nothing = self.plan.new == 0 && self.duplicates == Duplicates::Skip;
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("import-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .track_focus(&self.cancel)
                    .on_click(cx.listener(|_, _, window, cx| Self::close(window, cx))),
            )
            .child(
                Button::new("import-run", msg!("snippets-importRun"))
                    .variant(ButtonVariant::Primary)
                    .disabled(nothing)
                    .loading(self.busy)
                    .track_focus(&self.import)
                    .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
            );
        Dialog::new(Text::from(msg!("snippets-importTitle")))
            .body(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .text_size(text_px(text::SM.size))
                    .child(
                        div()
                            .truncate()
                            .text_color(muted)
                            .child(nexora_ui::i18n::text(&self.from, cx)),
                    )
                    .child(t(&msg!("snippets-importNew", count = self.plan.new), cx))
                    .children(choices),
            )
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |_, cx| Self::close(window, cx));
            })
    }
}
