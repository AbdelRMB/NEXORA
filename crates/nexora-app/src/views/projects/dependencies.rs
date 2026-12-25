//! The *Dependencies* tab of a project: what its manifests declare, as
//! written; and, when the user asks, their newer versions and their known
//! vulnerabilities. Nothing is installed.

use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div, uniform_list,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, msg};
use nexora_projects::dependencies::{Dependency, Manifest, Scope, manifests};
use nexora_projects::packages::{Package, packages};
use nexora_registry::Advisory;
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::Checkbox;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use crate::dependency_check::{DependencyCheck, Finding, Findings};

/// A line of the list.
#[derive(Clone, Debug)]
enum Line {
    /// A manifest, and how many of its dependencies are shown; `None` when
    /// it is not valid.
    File(String, Option<usize>),
    /// A dependency, and the public package it is.
    Dependency(Dependency, Option<Package>),
    /// A vulnerability of the dependency above.
    Advisory(Advisory),
}

/// What the manifests declare, with the public package of each dependency.
struct Read {
    manifests: Vec<Manifest>,
    packages: Vec<Vec<Option<Package>>>,
}

/// The state of the search for newer versions.
#[derive(Debug)]
enum Check {
    Never,
    Running,
    Done(Rc<Findings>),
    Failed(AppError),
}

impl Check {
    fn finding(&self, package: Option<&Package>) -> Option<&Finding> {
        match self {
            Check::Done(found) => found.get(package?),
            _ => None,
        }
    }
}

/// Whether something is to be done about a dependency.
fn is_late(finding: Option<&Finding>) -> bool {
    finding.is_some_and(|f| f.outdated || !f.advisories.is_empty())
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
/// `search`, and only those to update with `late`; a manifest without any
/// is left out.
fn lines(read: &Read, search: &str, late: bool, check: &Check) -> Vec<Line> {
    let search = search.to_lowercase();
    let mut out = Vec::new();
    for (manifest, packages) in read.manifests.iter().zip(&read.packages) {
        let Some(list) = &manifest.dependencies else {
            if search.is_empty() && !late {
                out.push(Line::File(manifest.file.clone(), None));
            }
            continue;
        };
        let kept: Vec<(&Dependency, Option<&Package>)> = list
            .iter()
            .zip(packages.iter().map(Option::as_ref))
            .filter(|(d, p)| d.name.to_lowercase().contains(&search) && (!late || is_late(check.finding(*p))))
            .collect();
        if kept.is_empty() {
            continue;
        }
        out.push(Line::File(manifest.file.clone(), Some(kept.len())));
        for (dependency, package) in kept {
            out.push(Line::Dependency(dependency.clone(), package.cloned()));
            let found = check.finding(package).into_iter();
            out.extend(
                found
                    .flat_map(|f| f.advisories.iter().cloned())
                    .map(Line::Advisory),
            );
        }
    }
    out
}

/// The dependencies of a project.
pub struct DependenciesView {
    root: PathBuf,
    service: DependencyCheck,
    read: Option<Read>,
    check: Check,
    only_late: bool,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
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
    pub fn new(root: PathBuf, service: DependencyCheck, window: &mut Window, cx: &mut Context<Self>) -> Self {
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
            service,
            read: None,
            check: Check::Never,
            only_late: false,
            confirm: None,
            search,
            text: String::new(),
            _subscription: subscription,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let task = cx.background_spawn(async move {
            let manifests = manifests(&root);
            let packages = packages(&root, &manifests);
            Read { manifests, packages }
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.read = Some(found);
                // What was found is about the previous versions.
                this.check = Check::Never;
                this.only_late = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for the newer versions; the first time, only once the user
    /// knows what is sent, and to whom.
    fn ask_check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.service.allowed() {
            self.run_check(cx);
            return;
        }
        let mut spec = Confirmation::new(
            msg!("views-dependencies-consentTitle"),
            msg!("views-dependencies-consentConfirm"),
        );
        spec.danger = false;
        spec.consequences = vec![
            msg!("views-dependencies-consentSent").into(),
            msg!("views-dependencies-consentKept").into(),
            msg!("views-dependencies-consentBack").into(),
        ];
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let subscription = cx.subscribe(&dialog, |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
            this.confirm = None;
            if *outcome == ConfirmOutcome::Confirmed {
                match this.service.allow() {
                    Ok(()) => this.run_check(cx),
                    Err(e) => this.check = Check::Failed(e),
                }
            }
            cx.notify();
        });
        self.confirm = Some((dialog, subscription));
        cx.notify();
    }

    fn run_check(&mut self, cx: &mut Context<Self>) {
        let Some(read) = &self.read else { return };
        let asked: HashSet<Package> = read.packages.iter().flatten().flatten().cloned().collect();
        let asked: Vec<Package> = asked.into_iter().collect();
        self.check = Check::Running;
        let service = self.service.clone();
        let task = cx.background_spawn(async move { service.check(&asked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Read again meanwhile: these answers are about before.
                if matches!(this.check, Check::Running) {
                    this.check = match result {
                        Ok(found) => Check::Done(Rc::new(found)),
                        Err(e) => Check::Failed(e),
                    };
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// What the check says of a dependency: badges, or a quiet word.
    fn status(&self, package: Option<&Package>, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let quiet = |m: Msg| {
            div()
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(theme.palette.text_faint)
                .child(t(&m, cx))
                .into_any_element()
        };
        let Some(finding) = self.check.finding(package) else {
            return quiet(msg!("views-dependencies-notChecked"));
        };
        let Some(latest) = finding.latest.clone() else {
            return quiet(msg!("views-dependencies-unknown"));
        };
        let version = package.map_or_else(String::new, |p| p.version.clone());
        if !is_late(Some(finding)) {
            return quiet(if version.is_empty() {
                msg!("views-dependencies-latest", version = latest)
            } else {
                msg!("views-dependencies-upToDate")
            });
        }
        let mut badges = Vec::new();
        if !finding.advisories.is_empty() {
            let count = finding.advisories.len();
            badges.push(
                Badge::new(msg!(
                    "views-dependencies-vulnerable",
                    count = count,
                    version = version
                ))
                .tone(Tone::Danger),
            );
        }
        if finding.outdated {
            badges.push(Badge::new(msg!("views-dependencies-newer", version = latest)).tone(Tone::Warning));
        }
        div()
            .flex()
            .gap(px(6.0))
            .overflow_hidden()
            .children(badges)
            .into_any_element()
    }

    /// A vulnerability; a click opens its page in the browser.
    fn advisory(row: gpui::Stateful<gpui::Div>, advisory: &Advisory, theme: &Theme) -> AnyElement {
        let p = theme.palette;
        let title = if advisory.title.is_empty() {
            advisory.id.clone()
        } else {
            advisory.title.clone()
        };
        let url = advisory.url();
        row.accessible(Role::Link, format!("{} {title}", advisory.id))
            .pl(px(56.0))
            .cursor_pointer()
            .hover(move |s| s.bg(p.surface_hover))
            .on_click(move |_, _, cx| cx.open_url(&url))
            .child(
                Icon::new(IconName::AlertTriangle)
                    .size(IconSize::Sm)
                    .color(p.danger),
            )
            .child(div().min_w_0().truncate().child(title))
            .child(
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(advisory.id.clone()),
            )
            .children((advisory.score > 0.0).then(|| {
                let tone = if advisory.score >= 7.0 {
                    Tone::Danger
                } else {
                    Tone::Warning
                };
                Badge::new(msg!(
                    "views-dependencies-score",
                    score = format!("{:.1}", advisory.score)
                ))
                .tone(tone)
            }))
            .into_any_element()
    }

    fn line(&self, line: &Line, i: usize, theme: &Theme, cx: &Context<Self>) -> AnyElement {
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
            Line::Advisory(advisory) => Self::advisory(row, advisory, theme),
            Line::Dependency(d, package) => {
                let version = if d.version.is_empty() {
                    t(&msg!("views-dependencies-anyVersion"), cx).to_string()
                } else {
                    d.version.clone()
                };
                row.accessible(Role::ListItem, format!("{} {version}", d.name))
                    .pl(px(40.0))
                    .child(div().flex_1().min_w(px(120.0)).truncate().child(d.name.clone()))
                    .children(matches!(self.check, Check::Done(_)).then(|| {
                        div()
                            .w(px(280.0))
                            .min_w_0()
                            .flex_shrink_1()
                            .overflow_hidden()
                            .child(self.status(package.as_ref(), theme, cx))
                    }))
                    .child(
                        div()
                            .w(px(200.0))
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

impl DependenciesView {
    /// The line that sums the check up, with its filter.
    fn summary(&self, read: &Read, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = theme.palette;
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .text_size(text_px(text::SM.size));
        match &self.check {
            Check::Never | Check::Running => None,
            Check::Failed(e) => {
                let message = t(&Msg::error(e), cx);
                Some(
                    bar.id("dependencies-check-error")
                        .accessible(Role::Alert, message.clone())
                        .text_color(p.danger)
                        .child(message)
                        .into_any_element(),
                )
            }
            Check::Done(found) => {
                let findings: Vec<&Finding> = read
                    .packages
                    .iter()
                    .flatten()
                    .flatten()
                    .filter_map(|p| found.get(p))
                    .collect();
                let outdated = findings.iter().filter(|f| f.outdated).count();
                let vulnerable = findings.iter().filter(|f| !f.advisories.is_empty()).count();
                let late = findings.iter().any(|f| is_late(Some(f)));
                let text = if late {
                    t(
                        &msg!(
                            "views-dependencies-summary",
                            outdated = outdated,
                            vulnerable = vulnerable
                        ),
                        cx,
                    )
                } else {
                    t(&msg!("views-dependencies-allGood"), cx)
                };
                let this = cx.entity().downgrade();
                Some(
                    bar.id("dependencies-check-summary")
                        .accessible(Role::Status, text.clone())
                        .child(text)
                        .children(late.then(|| {
                            Checkbox::new(
                                "dependencies-only-late",
                                msg!("views-dependencies-onlyLate"),
                                self.only_late,
                            )
                            .on_change(move |on, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.only_late = on;
                                    cx.notify();
                                });
                            })
                        }))
                        .into_any_element(),
                )
            }
        }
    }

    fn header(&self, count: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let checkable = self
            .read
            .as_ref()
            .is_some_and(|r| r.packages.iter().flatten().any(Option::is_some));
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
                Button::new("dependencies-check", msg!("views-dependencies-check"))
                    .icon(IconName::ShieldCheck)
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .disabled(!checkable)
                    .loading(matches!(self.check, Check::Running))
                    .on_click(cx.listener(|this, _, window, cx| this.ask_check(window, cx))),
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
            )
            .into_any_element()
    }
}

fn centred(child: impl IntoElement) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .child(child)
        .into_any_element()
}

impl Render for DependenciesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let Some(read) = &self.read else {
            return div().p(px(16.0)).child(Spinner::new()).into_any_element();
        };
        if read.manifests.is_empty() {
            return div()
                .flex()
                .size_full()
                .child(centred(
                    EmptyState::new(IconName::FileCode2, msg!("views-dependencies-none"))
                        .description(msg!("views-dependencies-noneHint")),
                ))
                .into_any_element();
        }
        let shown = lines(read, &self.text, self.only_late, &self.check);
        let count = shown.iter().filter(|l| matches!(l, Line::Dependency(..))).count();
        let summary = self.summary(read, &theme, cx);
        let body = if shown.is_empty() {
            centred(EmptyState::new(
                IconName::Search,
                msg!("views-dependencies-noMatch"),
            ))
        } else {
            uniform_list(
                "dependencies-list",
                shown.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    let theme = cx.global::<Theme>().clone();
                    range
                        .map(|i| this.line(&shown[i], i, &theme, cx))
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
            .child(self.header(count, &theme, cx))
            .children(summary)
            .child(body)
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_projects::packages::Ecosystem;

    fn package(name: &str) -> Package {
        Package {
            ecosystem: Ecosystem::Npm,
            name: name.into(),
            version: "1.0.0".into(),
            exact: true,
        }
    }

    fn read() -> Read {
        let one = |file: &str, name: &str| Manifest {
            file: file.into(),
            dependencies: Some(vec![Dependency {
                name: name.into(),
                version: String::new(),
                scope: Scope::Runtime,
                package: None,
                elsewhere: false,
            }]),
        };
        let broken = Manifest {
            file: "c".into(),
            dependencies: None,
        };
        Read {
            manifests: vec![one("a", "React"), one("b", "vue"), broken],
            packages: vec![vec![Some(package("React"))], vec![None], vec![]],
        }
    }

    #[test]
    fn a_search_keeps_the_manifests_that_have_it() {
        let count = |search| lines(&read(), search, false, &Check::Never).len();
        assert_eq!(count(""), 5);
        assert_eq!(count("rea"), 2);
        assert_eq!(count("svelte"), 0);
    }

    #[test]
    fn a_vulnerability_follows_its_dependency() {
        let finding = Finding {
            latest: Some("1.0.0".into()),
            outdated: false,
            advisories: vec![Advisory::default()],
        };
        let check = Check::Done(Rc::new(Findings::from([(package("React"), finding)])));
        let all = lines(&read(), "", false, &check);
        assert_eq!(all.len(), 6);
        assert!(matches!(all[2], Line::Advisory(_)));
        assert_eq!(lines(&read(), "", true, &check).len(), 3);
    }
}
