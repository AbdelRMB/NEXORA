//! The language server of the file: asked before it starts, its state, and
//! the problems it finds, drawn in the text.

use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
};
use nexora_core::Event;
use nexora_i18n::{Msg, Text, msg};
use nexora_lsp::{Changed, Phase, Problem, Severity, Status};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::editor::{Level, Squiggle};
use nexora_widgets::menu::{MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconName, IconSize};

use super::preview::{FilePreview, PreviewEvent};

/// The pause in typing before the server gets the text.
const PAUSE: Duration = Duration::from_millis(120);

/// How a problem is drawn.
pub(super) const fn level(severity: Severity) -> Level {
    match severity {
        Severity::Error => Level::Error,
        Severity::Warning => Level::Warning,
        Severity::Info => Level::Info,
        Severity::Hint => Level::Hint,
    }
}

pub(super) const fn icon(severity: Severity) -> IconName {
    match severity {
        Severity::Error => IconName::CircleX,
        Severity::Warning => IconName::AlertTriangle,
        Severity::Info | Severity::Hint => IconName::Info,
    }
}

/// The first line of a message: the rest explains it.
pub(super) fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or_default().trim().to_string()
}

/// What the state of a server is called.
fn state(status: &Status) -> Text {
    let server = status.server.clone();
    match (&status.phase, &status.busy) {
        (Phase::Starting, _) => msg!("files-help-starting", server = server).into(),
        (Phase::Missing, _) => msg!("files-help-missing", server = server).into(),
        (Phase::Failed(_), _) => msg!("files-help-failed", server = server).into(),
        (_, Some(busy)) => msg!("files-help-busy", server = server, work = busy.clone()).into(),
        _ => Text::data(server),
    }
}

impl FilePreview {
    /// Something changed for a server or a file.
    pub(super) fn on_code_changed(&mut self, event: &Event, cx: &mut Context<Self>) {
        let Some(change) = event.payload::<Changed>() else {
            return;
        };
        if change.project == self.project && change.path.as_ref().is_none_or(|p| *p == self.path) {
            self.read_found(cx);
        }
        if change.project == self.project {
            self.ask_hints(cx);
            cx.notify();
        }
    }

    /// Shows the file to its server, or takes it back.
    pub(super) fn follow_server(&mut self, cx: &mut Context<Self>) {
        let wanted = self.editing.is_some().then(|| self.path.clone());
        if self.helped == wanted && self.helped.is_some() {
            self.send_text(cx);
            return;
        }
        self.leave_server();
        if let Some(path) = wanted {
            let text = self.editor.read(cx).text();
            if self.code_help.show(&self.project, &path, &text) {
                self.helped = Some(path);
            }
        }
        self.read_found(cx);
        self.hints_later(cx);
    }

    /// The file is not shown any more.
    pub(super) fn leave_server(&mut self) {
        self.sending = None;
        if let Some(path) = self.helped.take() {
            self.code_help.close(&self.project, &path);
        }
    }

    /// Gives the text to the server now.
    pub(super) fn send_text(&mut self, cx: &Context<Self>) {
        self.sending = None;
        if let Some(path) = &self.helped {
            let text = self.editor.read(cx).text();
            self.code_help.change(&self.project, path, &text);
        }
    }

    /// Gives the text to the server once typing pauses.
    pub(super) fn send_text_soon(&mut self, cx: &mut Context<Self>) {
        if self.helped.is_none() {
            return;
        }
        self.sending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| this.send_text(cx));
        }));
    }

    /// Reads the problems of the file.
    fn read_found(&mut self, cx: &mut Context<Self>) {
        self.found = match &self.helped {
            Some(path) => self.code_help.problems(&self.project, path),
            None => Vec::new(),
        };
        let marks = self
            .found
            .iter()
            .map(|p| Squiggle {
                start: (p.range.start.line, p.range.start.unit),
                end: (p.range.end.line, p.range.end.unit),
                level: level(p.severity),
                pale: p.unnecessary,
            })
            .collect();
        self.editor.update(cx, |e, cx| e.set_squiggles(marks, cx));
        self.tell_author(cx);
    }

    /// The worst problem of the line of the cursor.
    pub(super) fn problem_here(&self, cx: &gpui::App) -> Option<&Problem> {
        let line = self.editor.read(cx).position().0.checked_sub(1)?;
        self.found
            .iter()
            .filter(|p| p.range.start.line == line && p.severity < Severity::Hint)
            .min_by_key(|p| p.severity)
    }

    /// The problem of the line of the cursor, read out by screen readers.
    pub(super) fn problem_told(&self, cx: &gpui::App) -> SharedString {
        self.problem_here(cx).map_or_else(SharedString::default, |p| {
            let text = first_line(&p.message);
            let told = match p.severity {
                Severity::Error => msg!("files-problems-error", text = text),
                _ => msg!("files-problems-warning", text = text),
            };
            t(&told, cx)
        })
    }

    fn allow_server(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Err(e) = self.code_help.allow(&self.project, on) {
            Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
        }
        // The settings changed: every file open follows.
        cx.notify();
    }

    /// The settings changed: the servers may be allowed or not.
    pub(super) fn follow_choice(&mut self, cx: &mut Context<Self>) {
        let allowed = self.code_help.allowed(&self.project) == Some(true);
        if allowed != self.helped.is_some() {
            self.follow_server(cx);
            cx.notify();
        }
    }

    /// Asks before the first server of the project.
    pub(super) fn server_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.editing.is_none() || self.code_help.allowed(&self.project).is_some() {
            return None;
        }
        let server = self.code_help.server_for(&self.project, &self.path)?;
        let button = |id: &'static str, label: Msg| Button::new(id, label).size(ButtonSize::Sm);
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .px(px(16.0))
                .py(px(6.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.info.alpha(0.10))
                .text_size(text_px(text::SM.size))
                .child(
                    Icon::new(IconName::Info)
                        .size(IconSize::Sm)
                        .color(theme.palette.info),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(t(&msg!("files-help-ask", server = server), cx)),
                )
                .child(
                    button("file-help-no", msg!("files-help-no"))
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.allow_server(false, cx))),
                )
                .child(
                    button("file-help-yes", msg!("files-help-yes"))
                        .on_click(cx.listener(|this, _, _, cx| this.allow_server(true, cx))),
                )
                .into_any_element(),
        )
    }

    /// The problems of the project and the state of the server, at the end
    /// of the facts of the file.
    pub(super) fn server_state(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let Some(server) = self.code_help.server_for(&self.project, &self.path) else {
            return out;
        };
        if self.editing.is_none() {
            return out;
        }
        let allowed = self.code_help.allowed(&self.project);
        if allowed == Some(true) {
            let all = self.code_help.all_problems(&self.project);
            let count = |s: Severity| all.values().flatten().filter(|p| p.severity == s).count();
            let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
            out.push(
                Button::new(
                    "file-problems",
                    msg!("files-problems-count", errors = errors, warnings = warnings),
                )
                .size(ButtonSize::Xs)
                .icon(if errors > 0 {
                    icon(Severity::Error)
                } else {
                    icon(Severity::Warning)
                })
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Problems)))
                .into_any_element(),
            );
        }
        if allowed.is_some() {
            let label = match self.status() {
                Some(status) => state(&status),
                None => msg!("files-help-off", server = server).into(),
            };
            out.push(
                Button::new("file-server", label)
                    .size(ButtonSize::Xs)
                    .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                        this.open_server_menu(e.position(), window, cx);
                    }))
                    .into_any_element(),
            );
        }
        out
    }

    fn status(&self) -> Option<Status> {
        self.code_help.status(&self.project, self.helped.as_ref()?)
    }

    fn open_server_menu(
        &mut self,
        at: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let item =
            |id: &'static str, label: Msg, icon| -> MenuEntry { MenuItem::new(id, label).icon(icon).into() };
        let mut entries = Vec::new();
        if let Some(status) = self.status() {
            if status.phase == Phase::Missing && !status.install.is_empty() {
                entries.push(item("install", msg!("files-help-install"), IconName::Copy));
            }
            entries.push(item("restart", msg!("files-help-restart"), IconName::RotateCw));
            entries.push(item("log", msg!("files-help-log"), IconName::FileText));
            entries.push(MenuEntry::Separator);
            entries.push(item("off", msg!("files-help-stop"), IconName::X));
        } else {
            entries.push(item("on", msg!("files-help-start"), IconName::Play));
        }
        self.help_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    pub(super) fn on_server_menu(&mut self, chosen: &MenuChosen, cx: &mut Context<Self>) {
        let path = self.path.clone();
        match chosen.0.as_ref() {
            "on" => self.allow_server(true, cx),
            "off" => self.allow_server(false, cx),
            "restart" => self.code_help.restart(&self.project, &path),
            "install" => {
                let command = self.status().map_or("", |s| s.install);
                cx.write_to_clipboard(ClipboardItem::new_string(command.to_string()));
                Toasts::success(
                    msg!("files-help-copied", command = command),
                    ToastOptions::default(),
                    cx,
                );
            }
            "log" => {
                let log = self.code_help.log(&self.project, &path).join("\n");
                self.server_log = Some(SharedString::from(log));
            }
            _ => {}
        }
        cx.notify();
    }

    /// What the server said, over the text.
    pub(super) fn log_panel(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        use gpui::{InteractiveElement, StatefulInteractiveElement};
        let log = self.server_log.clone()?;
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .max_h(px(220.0))
                .border_t_1()
                .border_color(theme.palette.border)
                .bg(theme.palette.surface)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(16.0))
                        .py(px(4.0))
                        .text_size(text_px(text::SM.size))
                        .child(div().flex_1().child(t(&msg!("files-help-log"), cx)))
                        .child(
                            nexora_widgets::IconButton::new(
                                "file-log-close",
                                IconName::X,
                                msg!("files-help-closeLog"),
                            )
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.server_log = None;
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .id("file-server-log")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(16.0))
                        .pb(px(8.0))
                        .font(nexora_ui::fonts::mono())
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.text_muted)
                        .child(if log.is_empty() {
                            t(&msg!("files-help-noLog"), cx)
                        } else {
                            log
                        }),
                )
                .into_any_element(),
        )
    }
}
