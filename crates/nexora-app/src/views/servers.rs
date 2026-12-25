//! The local servers: the ports programs listen to, the project of each
//! one, and what can be done with it. Read only while they are shown.

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, Role, Styled, Subscription, Task, Window, div,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, msg};
use nexora_monitoring::servers::Server;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, Spinner, Tone};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use crate::stats::Stats;

/// Between two readings of the ports.
const EVERY: Duration = Duration::from_secs(4);

/// The list of the local servers.
pub struct ServersView {
    stats: Stats,
    found: Option<Result<Vec<Server>, AppError>>,
    /// The services of Windows and of the other programs too.
    every: bool,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _reading: Task<()>,
}

impl std::fmt::Debug for ServersView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServersView")
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

impl ServersView {
    /// The servers, read again and again.
    pub fn new(stats: Stats, cx: &mut Context<Self>) -> Self {
        let service = stats.clone();
        let reading = cx.spawn(async move |this, cx| {
            loop {
                let stats = service.clone();
                let found = cx.background_spawn(async move { stats.servers() }).await;
                let shown = this.update(cx, |this, cx| {
                    this.found = Some(found);
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                cx.background_executor().timer(EVERY).await;
            }
        });
        Self {
            stats,
            found: None,
            every: false,
            confirm: None,
            _reading: reading,
        }
    }

    fn ask_stop(&mut self, server: &Server, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("views-servers-stopTitle", program = server.program.clone()),
            msg!("views-servers-stop"),
        );
        spec.consequences = vec![
            msg!("views-servers-stopPort", port = server.port.to_string()).into(),
            msg!("views-servers-stopLost").into(),
        ];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let (pid, started) = (server.pid, server.started);
        let answered = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if let (ConfirmOutcome::Confirmed, Some(started)) = (outcome, started) {
                    this.stop(pid, started, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn stop(&self, pid: u32, started: u64, cx: &mut Context<Self>) {
        let stats = self.stats.clone();
        let task = cx.background_spawn(async move {
            let stopped = stats.stop_server(pid, started);
            // Its port is free a moment after.
            std::thread::sleep(Duration::from_millis(200));
            (stopped, stats.servers())
        });
        cx.spawn(async move |this, cx| {
            let (stopped, found) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.found = Some(found);
                match stopped {
                    // It ended by itself: what was asked.
                    Err(e) if e.code() != ErrorCode::NotFound => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                    _ => {
                        Toasts::success(msg!("views-servers-stopped"), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn row(server: &Server, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let (port, pid) = (server.port, server.pid);
        let url = format!("http://localhost:{port}");
        let copied = url.clone();
        let place = match (&server.project, &server.terminal) {
            (Some(project), _) => project.clone(),
            (None, Some(terminal)) => terminal.clone(),
            (None, None) => String::new(),
        };
        let button = |id: &'static str, icon: IconName, label: Msg| {
            IconButton::new((id, usize::from(port) << 32 | pid as usize), icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        let stopped = server.clone();
        div()
            .id(("server", usize::from(port) << 32 | pid as usize))
            .accessible(
                Role::ListItem,
                format!("{port} {} {place}", server.program).trim().to_string(),
            )
            .flex()
            .items_center()
            .gap(px(12.0))
            .h(px(32.0))
            .child(
                div()
                    .w(px(56.0))
                    .flex_none()
                    .font_family(nexora_ui::fonts::MONO)
                    .child(port.to_string()),
            )
            .child(
                div()
                    .w(px(160.0))
                    .flex_none()
                    .truncate()
                    .child(server.program.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(p.text_muted)
                    .child(place),
            )
            .children((!server.local).then(|| Badge::new(msg!("views-servers-network")).tone(Tone::Warning)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(2.0))
                    .child(
                        button("server-open", IconName::ExternalLink, msg!("views-servers-open"))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .child(
                        button("server-copy", IconName::Copy, msg!("views-servers-copy")).on_click(
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                Toasts::success(msg!("views-servers-copied"), ToastOptions::default(), cx);
                            },
                        ),
                    )
                    .child(
                        button("server-stop", IconName::CircleX, msg!("views-servers-stop"))
                            .disabled(server.started.is_none())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask_stop(&stopped, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn list(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let said = |text: gpui::SharedString| div().text_color(p.text_muted).child(text).into_any_element();
        let servers = match &self.found {
            None => return div().child(Spinner::new()).into_any_element(),
            Some(Err(e)) => return said(t(&Msg::error(e), cx)),
            Some(Ok(servers)) => servers,
        };
        let shown: Vec<&Server> = servers.iter().filter(|s| self.every || s.development).collect();
        if shown.is_empty() {
            return said(t(&msg!("views-servers-none"), cx));
        }
        div()
            .id("servers-list")
            .accessible(Role::List, t(&msg!("views-servers-title"), cx))
            .flex()
            .flex_col()
            .children(shown.into_iter().map(|s| Self::row(s, theme, cx)))
            .into_any_element()
    }
}

/// The title of the list, for the card it is in.
pub(crate) const fn title() -> Msg {
    msg!("views-servers-title")
}

impl Render for ServersView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .text_size(text_px(text::SM.size))
            .child(self.list(&theme, cx))
            .child(div().flex().child(
                Checkbox::new("servers-every", msg!("views-servers-every"), self.every).on_change(
                    move |on, _, cx: &mut App| {
                        let _ = this.update(cx, |this, cx| {
                            this.every = on;
                            cx.notify();
                        });
                    },
                ),
            ))
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}
