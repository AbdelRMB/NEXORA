//! The packages made from a repository, and the versions of one of them.

use gpui::{
    AnyElement, Context, FocusHandle, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Package, PackageVersion};
use nexora_i18n::{Text, msg};
use nexora_ui::scale::px;
use nexora_ui::theme::Theme;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::Badge;
use nexora_widgets::{ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::conversation::Loading;
use super::super::section::{Section, State, group, line, notice};
use crate::github::{DeleteVersion, GitHubService, RepoPackages};

/// The packages.
pub(super) struct Packages {
    /// The query is the kind and the name of the package chosen.
    state: State<RepoPackages, Option<(String, String)>>,
}

impl std::fmt::Debug for Packages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Packages").finish_non_exhaustive()
    }
}

impl Section for Packages {
    type Data = RepoPackages;
    type Change = DeleteVersion;
    type Query = Option<(String, String)>;

    fn state(&self) -> &State<RepoPackages, Self::Query> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoPackages, Self::Query> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, query: &Self::Query) -> Result<RepoPackages, AppError> {
        github.repo_packages(project, query.as_ref())
    }

    fn apply(github: &GitHubService, project: &str, change: DeleteVersion) -> Result<(), AppError> {
        github.delete_package_version(project, &change)
    }
}

/// The hash of an image is long: its beginning is enough.
fn short(name: &str) -> String {
    match name.strip_prefix("sha256:").and_then(|h| h.get(..12)) {
        Some(start) => start.to_string(),
        None => name.to_string(),
    }
}

impl Packages {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            state: State::new(github, project, home),
        };
        this.load(window, cx);
        this
    }

    fn choose(&mut self, query: Option<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        self.state.query = query;
        self.state.data = Loading::Idle;
        self.state.error = None;
        // The button pressed goes away.
        window.focus(&self.state.home, cx);
        self.load(window, cx);
    }

    fn package(i: usize, p: &Package, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, icon: IconName, label| {
            IconButton::new((id, i), icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        let about = RelativeTime::new(("github-package-at", i), p.at).into_any_element();
        let (url, chosen) = (p.url.clone(), (p.kind.clone(), p.name.clone()));
        line(p.name.clone(), Some(about), theme)
            .child(Badge::new(Text::data(p.kind.clone())))
            .child(Badge::new(if p.public {
                msg!("github-visibility-public")
            } else {
                msg!("github-visibility-private")
            }))
            .child(Badge::new(msg!("github-package-versions", count = p.versions)))
            .child(
                button(
                    "github-package-site",
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .on_click(move |_, _, cx| super::super::external::open(&url, cx)),
            )
            .child(
                button(
                    "github-package-open",
                    IconName::ArrowRight,
                    msg!("github-package-open", name = p.name.clone()),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.choose(Some(chosen.clone()), window, cx);
                })),
            )
            .into_any_element()
    }

    fn version(
        &self,
        i: usize,
        of: &(String, String),
        v: &PackageVersion,
        can_delete: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = v.tags.first().cloned().unwrap_or_else(|| short(&v.name));
        let about = RelativeTime::new(("github-version-at", i), v.at).into_any_element();
        let change = DeleteVersion(of.0.clone(), of.1.clone(), v.id);
        let others = v.tags.iter().skip(1).cloned();
        line(name.clone(), Some(about), theme)
            .children(others.map(|tag| Badge::new(Text::data(tag))))
            .when(can_delete, |d| {
                d.child(
                    IconButton::new(
                        ("github-version-delete", i),
                        IconName::Trash2,
                        msg!("github-package-delete", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut spec = Confirmation::new(
                            msg!("github-package-deleteTitle", name = name.clone()),
                            msg!("github-integration-deleteAction"),
                        );
                        spec.consequences = vec![msg!("github-package-deleteWhat").into()];
                        let done = msg!("github-package-deleted", name = name.clone());
                        this.ask(spec, change.clone(), done, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn content(&self, data: &RepoPackages, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !data.can_read {
            return notice(&msg!("github-account-scope", scope = "read:packages"), theme, cx)
                .into_any_element();
        }
        let Some(chosen) = &self.state.query else {
            let rows = data.packages.iter().enumerate();
            let rows = rows.map(|(i, p)| Self::package(i, p, theme, cx)).collect();
            return group(
                &msg!("github-package-title"),
                &msg!("github-package-none"),
                rows,
                theme,
                cx,
            )
            .into_any_element();
        };
        let rows = data.versions.iter().enumerate();
        let rows = rows
            .map(|(i, v)| self.version(i, chosen, v, data.can_delete, theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        IconButton::new(
                            "github-package-back",
                            IconName::ArrowLeft,
                            msg!("github-explore-back"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| this.choose(None, window, cx))),
                    )
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(chosen.1.clone())),
            )
            .child(group(
                &msg!("github-package-versionsTitle"),
                &msg!("github-package-noVersion"),
                rows,
                theme,
                cx,
            ))
            .when(!data.can_delete, |d| {
                d.child(notice(
                    &msg!("github-package-deleteScope", scope = "delete:packages"),
                    theme,
                    cx,
                ))
            })
            .into_any_element()
    }
}

impl Render for Packages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = self.state.ready().map(|data| self.content(data, &theme, cx));
        self.frame("github-insights-packages", content, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn the_hash_of_an_image_is_shortened() {
        assert_eq!(short("sha256:0123456789abcdef"), "0123456789ab");
        assert_eq!(short("1.2.0"), "1.2.0");
    }
}
