//! The dashboard: first steps and information about this build.

use gpui::{
    App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use nexora_i18n::{Msg, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use crate::chrome::keys_of;
use crate::commands::Action;
use crate::nav::Page;
use crate::shell::Shell;

/// Version of the application.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Commit the application was built from, given by the release build
/// (`NEXORA_COMMIT`); `unknown` otherwise, as in the Go version.
pub const COMMIT: &str = match option_env!("NEXORA_COMMIT") {
    Some(commit) => commit,
    None => "unknown",
};

/// Operating system and processor, such as `windows · x86_64`.
#[must_use]
pub fn platform() -> String {
    format!("{} · {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The dashboard.
#[derive(Debug)]
pub struct Dashboard {
    shell: WeakEntity<Shell>,
}

impl Dashboard {
    /// The dashboard of `shell`.
    #[must_use]
    pub fn new(shell: WeakEntity<Shell>) -> Self {
        Self { shell }
    }

    fn step(
        &self,
        id: &'static str,
        icon: IconName,
        label: Msg,
        action: Action,
        cx: &App,
    ) -> impl IntoElement {
        let shell = self.shell.clone();
        let keys = keys_of(id, cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                Button::new(id, label)
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(icon)
                    .on_click(move |_, window, cx| {
                        let _ = shell.update(cx, |s, cx| s.run(action, window, cx));
                    }),
            )
            .children(keys.map(KbdSequence::new))
    }
}

fn card(id: &'static str, title: &Msg, body: impl IntoElement, theme: &Theme, cx: &App) -> impl IntoElement {
    let title = t(title, cx);
    div()
        .id(id)
        .accessible(Role::Group, title.clone())
        .flex_1()
        .min_w(px(320.0))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(theme.palette.border)
        .bg(theme.palette.bg_subtle)
        .child(
            div()
                .id("title")
                .accessible(Role::Heading, title.clone())
                .aria_level(2)
                .px(px(12.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(theme.palette.border)
                .text_size(px(text::XS.size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.palette.text_muted)
                .child(title),
        )
        .child(div().p(px(12.0)).child(body))
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let steps = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(self.step(
                "palette.open",
                IconName::Command,
                msg!("commands-palette-open"),
                Action::Palette,
                cx,
            ))
            .child(self.step(
                "shortcuts.help",
                IconName::Keyboard,
                msg!("commands-shortcuts-help"),
                Action::ShortcutsHelp,
                cx,
            ))
            .child(self.step(
                "sidebar.customize",
                IconName::Settings,
                msg!("commands-layout-customizeSidebar"),
                Action::CustomizeSidebar,
                cx,
            ));
        let rows: [(Msg, SharedString); 3] = [
            (msg!("views-dashboard-version"), VERSION.into()),
            (msg!("views-dashboard-commit"), COMMIT.into()),
            (msg!("views-dashboard-platform"), platform().into()),
        ];
        let build = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .children(rows.into_iter().enumerate().map(|(i, (label, value))| {
                let label = t(&label, cx);
                div()
                    .id(("build", i))
                    .accessible(Role::Label, format!("{label} {value}"))
                    .aria_value(format!("{label} {value}"))
                    .flex()
                    .gap(px(16.0))
                    .child(
                        div()
                            .w(px(96.0))
                            .text_color(theme.palette.text_faint)
                            .child(label),
                    )
                    .child(
                        div()
                            .font(nexora_ui::fonts::mono())
                            .text_size(px(text::XS.size))
                            .child(value),
                    )
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                ViewHeader::new(Page::Dashboard.icon(), Page::Dashboard.label())
                    .description(msg!("views-dashboard-description")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .child(card(
                        "getting-started",
                        &msg!("views-dashboard-gettingStarted"),
                        steps,
                        &theme,
                        cx,
                    ))
                    .child(card("build", &msg!("views-dashboard-build"), build, &theme, cx)),
            )
    }
}
