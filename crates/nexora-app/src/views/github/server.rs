//! Settings › GitHub › Server: github.com or the server of a company.
//! Changing it disconnects every account, then starts NEXORA again.

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, WeakEntity,
    Window, div,
};
use nexora_core::github_host::{self, GitHubHost};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant};

use crate::github::GitHubService;
use crate::shell::Shell;

/// The server of the settings.
pub(crate) struct ServerSettings {
    github: GitHubService,
    shell: WeakEntity<Shell>,
    host: Entity<TextField>,
    client: Entity<TextField>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    busy: bool,
    _changes: [Subscription; 2],
}

impl ServerSettings {
    /// The section, filled with the server in use.
    pub(crate) fn new(
        github: GitHubService,
        shell: WeakEntity<Shell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field =
            |name: Msg, placeholder: Text, value: &str, window: &mut Window, cx: &mut Context<Self>| {
                let value = value.to_string();
                cx.new(|cx| {
                    let mut field = TextField::new(name, placeholder, window, cx);
                    field.set_text(&value, window, cx);
                    field
                })
            };
        let host = field(
            msg!("github-server-host"),
            Text::data("github.com"),
            // Empty for github.com, shown as the example.
            Some(github_host::current())
                .filter(|h| !h.is_public())
                .map_or("", GitHubHost::name),
            window,
            cx,
        );
        let client_id = github.client_id();
        let client = field(
            msg!("github-server-client"),
            Text::data(""),
            &client_id,
            window,
            cx,
        );
        let changes = [
            cx.subscribe(&host, |_, _, _: &Changed, cx| cx.notify()),
            cx.subscribe(&client, |_, _, _: &Changed, cx| cx.notify()),
        ];
        Self {
            github,
            shell,
            host,
            client,
            confirm: None,
            busy: false,
            _changes: changes,
        }
    }

    fn ask(&mut self, host: &GitHubHost, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(
            msg!("github-server-confirmTitle", host = host.name()),
            msg!("github-server-confirm"),
        );
        spec.consequences = vec![
            msg!("github-server-disconnects").into(),
            msg!("github-server-restarts").into(),
        ];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let host = host.clone();
        let answered = cx.subscribe_in(
            &dialog,
            window,
            move |this, _, outcome: &ConfirmOutcome, window, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.change(host.clone(), window, cx);
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn change(&mut self, host: GitHubHost, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        let github = self.github.clone();
        let client = self.client.read(cx).text(cx).trim().to_string();
        let task = cx.background_spawn(async move { github.change_server(&host, &client) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        if let Some(shell) = this.shell.upgrade() {
                            shell.update(cx, |s, cx| s.restart(window, cx));
                        }
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for ServerSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.global::<Theme>().palette.text_muted;
        let typed = GitHubHost::parse(self.host.read(cx).text(cx));
        let client = self.client.read(cx).text(cx).trim().to_string();
        let company = typed.as_ref().is_some_and(|h| !h.is_public());
        let changed = typed
            .as_ref()
            .is_some_and(|h| h != github_host::current() || (company && client != self.github.client_id()));
        let host = Field::new(
            msg!("github-server-host"),
            div().w(px(420.0)).max_w_full().child(self.host.clone()),
        )
        .error(typed.is_none().then(|| msg!("github-server-invalid").into()));
        // Nobody could connect to it.
        let missing = company && client.is_empty();
        let target = typed.unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(host)
            .children(company.then(|| {
                Field::new(
                    msg!("github-server-client"),
                    div().w(px(420.0)).max_w_full().child(self.client.clone()),
                )
                .description(msg!("github-server-clientHint"))
            }))
            .child(
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(muted)
                    .child(t(&msg!("github-server-note"), cx)),
            )
            .child(
                Button::new("github-server-change", msg!("github-server-change"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .loading(self.busy)
                    .disabled(!changed || missing || self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| this.ask(&target, window, cx))),
            )
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}
