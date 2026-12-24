//! The *Dependencies* tab of a project: what its manifests declare, as
//! written. Nothing is installed nor asked to a registry.

use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, Styled, Subscription, Window, div, uniform_list,
};
use nexora_i18n::{Msg, msg};
use nexora_projects::dependencies::{Dependency, Manifest, Scope, manifests};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

/// A line of the list.
#[derive(Clone, Debug)]
enum Line {
    /// A manifest, and how many of its dependencies are shown; `None` when
    /// it is not valid.
    File(String, Option<usize>),
    /// A dependency.
    Dependency(Dependency),
}

fn scope_label(scope: Scope) -> Msg {
    match scope {
        Scope::Runtime => msg!("views-dependencies-scope-runtime"),
        Scope::Dev => msg!("views-dependencies-scope-dev"),
        Scope::Build => msg!("views-dependencies-scope-build"),
        Scope::Peer => msg!("views-dependencies-scope-peer"),
        Scope::Optional => msg!("views-dependencies-scope-optional"),
    }
}

/// The lines of the manifests, with the dependencies whose name has
/// `search`; a manifest without any is left out.
fn lines(manifests: &[Manifest], search: &str) -> Vec<Line> {
    let search = search.to_lowercase();
    let mut out = Vec::new();
    for manifest in manifests {
        let Some(list) = &manifest.dependencies else {
            if search.is_empty() {
                out.push(Line::File(manifest.file.clone(), None));
            }
            continue;
        };
        let kept: Vec<&Dependency> = list
            .iter()
            .filter(|d| d.name.to_lowercase().contains(&search))
            .collect();
        if !kept.is_empty() {
            out.push(Line::File(manifest.file.clone(), Some(kept.len())));
            out.extend(kept.into_iter().cloned().map(Line::Dependency));
        }
    }
    out
}

/// The dependencies of a project.
pub struct DependenciesView {
    root: PathBuf,
    manifests: Option<Vec<Manifest>>,
    search: Entity<SearchInput>,
    text: String,
    _subscription: Subscription,
}

impl std::fmt::Debug for DependenciesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DependenciesView").finish_non_exhaustive()
    }
}

impl DependenciesView {
    /// The dependencies of the project in `root`, read in the background.
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            SearchInput::new(
                msg!("views-dependencies-search"),
                msg!("views-dependencies-search"),
                window,
                cx,
            )
        });
        let subscription = cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
            this.text = e.0.trim().to_string();
            cx.notify();
        });
        let mut this = Self {
            root,
            manifests: None,
            search,
            text: String::new(),
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let task = cx.background_spawn(async move { manifests(&root) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.manifests = Some(found);
                cx.notify();
            });
        })
        .detach();
    }

    fn line(line: &Line, i: usize, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let row = div()
            .id(("dependency", i))
            .flex()
            .items_center()
            .w_full()
            .h(px(nexora_ui::scale::row(30.0)))
            .px(px(16.0))
            .gap(px(8.0))
            .text_size(text_px(text::SM.size));
        match line {
            Line::File(file, count) => row
                .accessible(Role::Heading, file.clone())
                .bg(p.bg_subtle)
                .border_b_1()
                .border_color(p.border)
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    Icon::new(IconName::FileCode2)
                        .size(IconSize::Sm)
                        .color(p.text_muted),
                )
                .child(div().min_w_0().truncate().child(file.clone()))
                .child(match count {
                    Some(count) => div()
                        .flex_none()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(p.text_muted)
                        .child(count.to_string())
                        .into_any_element(),
                    None => Badge::new(msg!("views-dependencies-invalid"))
                        .tone(Tone::Danger)
                        .into_any_element(),
                })
                .into_any_element(),
            Line::Dependency(d) => {
                let version = if d.version.is_empty() {
                    t(&msg!("views-dependencies-anyVersion"), cx).to_string()
                } else {
                    d.version.clone()
                };
                row.accessible(Role::ListItem, format!("{} {version}", d.name))
                    .pl(px(40.0))
                    .child(div().flex_1().min_w_0().truncate().child(d.name.clone()))
                    .child(
                        div()
                            .w(px(280.0))
                            .flex_none()
                            .truncate()
                            .font_family(nexora_ui::fonts::MONO)
                            .text_size(text_px(text::XS.size))
                            .text_color(p.text_muted)
                            .child(version),
                    )
                    .child(div().w(px(120.0)).flex().flex_none().child(
                        Badge::new(scope_label(d.scope)).tone(if d.scope == Scope::Runtime {
                            Tone::Info
                        } else {
                            Tone::Neutral
                        }),
                    ))
                    .into_any_element()
            }
        }
    }
}

impl Render for DependenciesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let centred = |child: AnyElement| {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(child)
                .into_any_element()
        };
        let Some(manifests) = &self.manifests else {
            return div().p(px(16.0)).child(Spinner::new()).into_any_element();
        };
        if manifests.is_empty() {
            return div()
                .flex()
                .size_full()
                .child(centred(
                    EmptyState::new(IconName::FileCode2, msg!("views-dependencies-none"))
                        .description(msg!("views-dependencies-noneHint"))
                        .into_any_element(),
                ))
                .into_any_element();
        }
        let shown = lines(manifests, &self.text);
        let count = shown.iter().filter(|l| matches!(l, Line::Dependency(_))).count();
        let body = if shown.is_empty() {
            centred(EmptyState::new(IconName::Search, msg!("views-dependencies-noMatch")).into_any_element())
        } else {
            uniform_list(
                "dependencies-list",
                shown.len(),
                cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                    let theme = cx.global::<Theme>().clone();
                    range
                        .map(|i| Self::line(&shown[i], i, &theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .min_h_0()
            .scrollbar()
            .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(div().w(px(280.0)).child(self.search.clone()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(text_px(text::SM.size))
                            .text_color(p.text_muted)
                            .child(t(&msg!("views-dependencies-count", count = count), cx)),
                    )
                    .child(
                        IconButton::new(
                            "dependencies-refresh",
                            IconName::RefreshCw,
                            msg!("views-dependencies-refresh"),
                        )
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
            )
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_keeps_the_manifests_that_have_it() {
        let one = |file: &str, name: &str| Manifest {
            file: file.into(),
            dependencies: Some(vec![Dependency {
                name: name.into(),
                version: String::new(),
                scope: Scope::Runtime,
            }]),
        };
        let mut list = vec![one("a", "React"), one("b", "vue")];
        list.push(Manifest {
            file: "c".into(),
            dependencies: None,
        });
        assert_eq!(lines(&list, "").len(), 5);
        assert_eq!(lines(&list, "rea").len(), 2);
        assert!(lines(&list, "svelte").is_empty());
    }
}
