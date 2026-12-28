//! The Kubernetes page: the pods of a context and their logs. Nothing is
//! asked of a cluster before the user chose it, nor again by itself: a
//! helper of `kubectl` may open a sign-in page each time.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use nexora_core::AppError;
use nexora_i18n::{Msg, Text, msg};
use nexora_kubernetes::{Contexts, Health, Kubectl, Pod, Pods};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code_view::CodeView;
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::input::SearchInput;
use nexora_widgets::navigation::ViewHeader;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::nav::Page;
use crate::startup::Services;
use crate::views::instant;

/// Most pods drawn: the search finds the others.
const MAX_SHOWN: usize = 300;

/// The pod whose logs are shown.
#[derive(Clone)]
struct Logs {
    pod: Pod,
    /// Those of its run before the last restart.
    previous: bool,
    reading: bool,
}

/// The Kubernetes page.
pub struct KubernetesView {
    kubectl: Kubectl,
    contexts: Option<Result<Contexts, AppError>>,
    chooser: Entity<Select>,
    chosen: Option<String>,
    pods: Option<Result<Pods, AppError>>,
    reading: bool,
    /// The last question asked: the answer of an older one is dropped.
    asked: u64,
    search: Entity<SearchInput>,
    logs: Option<Logs>,
    logs_view: Entity<CodeView>,
    _subscriptions: [Subscription; 2],
}

impl std::fmt::Debug for KubernetesView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KubernetesView").finish_non_exhaustive()
    }
}

fn health(health: Health) -> (Tone, Msg) {
    match health {
        Health::Failing => (Tone::Danger, msg!("kubernetes-health-failing")),
        Health::Starting => (Tone::Warning, msg!("kubernetes-health-starting")),
        Health::Stopping => (Tone::Warning, msg!("kubernetes-health-stopping")),
        Health::Running => (Tone::Success, msg!("kubernetes-health-running")),
        Health::Done => (Tone::Neutral, msg!("kubernetes-health-done")),
    }
}

/// Whether a pod is one of those searched: every word is in its names or
/// its state.
fn matches(pod: &Pod, query: &str) -> bool {
    let all = format!("{} {} {} {}", pod.namespace, pod.name, pod.status, pod.node).to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| all.contains(word))
}

fn tool(id: String, icon: IconName, label: Msg) -> IconButton {
    IconButton::new(SharedString::from(id), icon, label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
}

impl KubernetesView {
    /// The page, with the contexts of the user.
    pub fn new(services: &Arc<Services>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chooser = cx.new(|cx| {
            Select::new("context", msg!("kubernetes-context"), Vec::new(), None, cx)
                .searchable()
                .placeholder(msg!("kubernetes-choose"))
        });
        let search =
            cx.new(|cx| SearchInput::new(msg!("kubernetes-search"), msg!("kubernetes-search"), window, cx));
        let subscriptions = [
            cx.subscribe(&chooser, |this: &mut Self, _, chosen: &SelectChanged, cx| {
                this.chosen = Some(chosen.0.to_string());
                this.pods = instant::recall::<Pods>(&format!("pods/{}", chosen.0), cx)
                    .map(|pods| Ok((*pods).clone()));
                this.logs = None;
                this.read_pods(cx);
            }),
            cx.subscribe(&search, |_: &mut Self, _, _: &Changed, cx| cx.notify()),
        ];
        let mut this = Self {
            kubectl: services.kubectl.clone(),
            contexts: None,
            chooser,
            chosen: None,
            pods: None,
            reading: false,
            asked: 0,
            search,
            logs: None,
            logs_view: cx.new(|cx| CodeView::new(msg!("kubernetes-logs"), cx)),
            _subscriptions: subscriptions,
        };
        this.read_contexts(cx);
        this
    }

    fn read_contexts(&mut self, cx: &mut Context<Self>) {
        let kubectl = self.kubectl.clone();
        let task = cx.background_spawn(async move { kubectl.contexts() });
        self.contexts = None;
        let first = true;
        instant::settle(self, task, first, cx, move |this, result, cx| {
            if let Ok(found) = &result {
                let options = found.names.iter().map(|name| {
                    let label = if found.current.as_ref() == Some(name) {
                        msg!("kubernetes-current", name = name.clone()).into()
                    } else {
                        Text::data(name.clone())
                    };
                    SelectOption::new(name.clone(), label)
                });
                let options = options.collect();
                this.chooser.update(cx, |s, cx| s.set_options(options, cx));
            }
            this.contexts = Some(result);
            cx.notify();
        });
        cx.notify();
    }

    fn read_pods(&mut self, cx: &mut Context<Self>) {
        let Some(context) = self.chosen.clone() else {
            return;
        };
        self.asked += 1;
        self.reading = true;
        let (asked, kubectl) = (self.asked, self.kubectl.clone());
        let remembered = format!("pods/{context}");
        let task = cx.background_spawn(async move { kubectl.pods(&context) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.asked != asked {
                    return;
                }
                this.reading = false;
                if let Ok(pods) = &result {
                    instant::remember(remembered, Rc::new(pods.clone()), cx);
                }
                this.pods = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_logs(&mut self, pod: Pod, previous: bool, cx: &mut Context<Self>) {
        let Some(context) = self.chosen.clone() else {
            return;
        };
        self.logs = Some(Logs {
            pod: pod.clone(),
            previous,
            reading: true,
        });
        self.logs_view
            .update(cx, |v, cx| v.set_text("", "text", true, cx));
        let (kubectl, wanted) = (self.kubectl.clone(), context.clone());
        let task = {
            let pod = pod.clone();
            cx.background_spawn(async move { kubectl.logs(&wanted, &pod, previous) })
        };
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Other logs, or another context, were asked for meanwhile.
                let same = this.chosen.as_ref() == Some(&context)
                    && this
                        .logs
                        .as_ref()
                        .is_some_and(|l| l.pod == pod && l.previous == previous);
                if !same {
                    return;
                }
                match result {
                    Ok(logs) => {
                        let logs = if logs.trim().is_empty() {
                            t(&msg!("kubernetes-logsEmpty"), cx).to_string()
                        } else {
                            logs
                        };
                        this.logs_view.update(cx, |v, cx| {
                            v.set_text(&logs, "text", true, cx);
                            v.show_end();
                        });
                        if let Some(l) = &mut this.logs {
                            l.reading = false;
                        }
                    }
                    Err(e) => {
                        this.logs = None;
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn pod(pod: &Pod, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let (tone, label) = health(pod.health);
        let said = t(&label, cx);
        let faint = |width: f32, text: String| {
            div()
                .w(px(width))
                .flex_none()
                .truncate()
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(text)
        };
        let age = nexora_core::clock::rfc3339_millis(&pod.created).map_or_else(String::new, |at| {
            let now = nexora_widgets::data::now_millis();
            nexora_i18n::format::relative(at, now, nexora_ui::i18n::language(cx))
        });
        let restarts = t(&msg!("kubernetes-restarts", count = pod.restarts), cx).to_string();
        let ready = format!("{}/{}", pod.ready, pod.containers.len());
        let (shown, before) = (pod.clone(), pod.clone());
        let key = format!("{}-{}", pod.namespace, pod.name);
        div()
            .id(SharedString::from(format!("pod-{key}")))
            .accessible(Role::ListItem, format!("{} {} {said}", pod.namespace, pod.name))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(nexora_ui::scale::row(36.0)))
            .px(px(16.0))
            .hover(move |s| s.bg(p.surface_hover))
            .child(
                div()
                    .w(px(100.0))
                    .flex_none()
                    .flex()
                    .child(Badge::new(label).tone(tone)),
            )
            .child(
                div()
                    .w(px(140.0))
                    .flex_none()
                    .truncate()
                    .text_color(p.text_muted)
                    .child(pod.namespace.clone()),
            )
            .child(div().flex_1().min_w(px(160.0)).truncate().child(pod.name.clone()))
            .child(faint(150.0, pod.status.clone()))
            .child(faint(40.0, ready))
            .child(faint(
                120.0,
                if pod.restarts > 0 { restarts } else { String::new() },
            ))
            .child(faint(130.0, pod.node.clone()))
            .child(faint(110.0, age))
            .child(
                div()
                    .flex()
                    .flex_none()
                    // The same width for every row: the columns stay in line.
                    .w(px(62.0))
                    .justify_end()
                    .gap(px(2.0))
                    .children((pod.restarts > 0).then(|| {
                        tool(
                            format!("before-{key}"),
                            IconName::History,
                            msg!("kubernetes-logsBefore"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.open_logs(before.clone(), true, cx)))
                    }))
                    .child(
                        tool(format!("logs-{key}"), IconName::FileText, msg!("kubernetes-logs")).on_click(
                            cx.listener(move |this, _, _, cx| this.open_logs(shown.clone(), false, cx)),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn list(&self, pods: &Pods, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let query = self.search.read(cx).input().read(cx).text();
        let found: Vec<&Pod> = pods.list.iter().filter(|p| matches(p, query)).collect();
        if found.is_empty() {
            let none = if pods.list.is_empty() {
                msg!("kubernetes-noPod")
            } else {
                msg!("kubernetes-noMatch")
            };
            return div()
                .flex_1()
                .flex()
                .child(EmptyState::new(IconName::ShipWheel, none))
                .into_any_element();
        }
        let p = theme.palette;
        let line = |message: &Msg| {
            div()
                .flex_none()
                .px(px(16.0))
                .py(px(8.0))
                .text_size(text_px(text::XS.size))
                .text_color(p.text_faint)
                .child(t(message, cx))
        };
        let left = found.len().saturating_sub(MAX_SHOWN);
        div()
            .id("kubernetes-list")
            .accessible(Role::List, t(&msg!("kubernetes-pods"), cx))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_size(text_px(text::SM.size))
            .children(pods.one_namespace.then(|| line(&msg!("kubernetes-oneNamespace"))))
            .children(found.iter().take(MAX_SHOWN).map(|pod| Self::pod(pod, theme, cx)))
            .children((left > 0).then(|| line(&msg!("kubernetes-more", count = left))))
            .scrollbar()
            .into_any_element()
    }

    fn logs_pane(&self, logs: &Logs, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let again = logs.clone();
        let title = if logs.previous {
            msg!("kubernetes-logsBeforeOf", name = logs.pod.name.clone())
        } else {
            msg!("kubernetes-logsOf", name = logs.pod.name.clone())
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(16.0))
                    .py(px(6.0))
                    .child(
                        div()
                            .id("kubernetes-logs-title")
                            .accessible(Role::Heading, t(&title, cx))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(&title, cx)),
                    )
                    .child(
                        tool(
                            "kubernetes-logs-again".into(),
                            IconName::RefreshCw,
                            msg!("kubernetes-logsAgain"),
                        )
                        .disabled(logs.reading)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_logs(again.pod.clone(), again.previous, cx);
                        })),
                    )
                    .child(
                        tool(
                            "kubernetes-logs-close".into(),
                            IconName::X,
                            msg!("kubernetes-logsClose"),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.logs = None;
                            cx.notify();
                        })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(if logs.reading {
                div().p(px(16.0)).child(Spinner::new()).into_any_element()
            } else {
                self.logs_view.clone().into_any_element()
            }))
            .into_any_element()
    }

    /// Something went wrong: what, and a button that tries again.
    fn failure(e: &AppError, contexts: bool, cx: &Context<Self>) -> AnyElement {
        let again = Button::new("kubernetes-again", msg!("kubernetes-again"))
            .icon(IconName::RefreshCw)
            .on_click(cx.listener(move |this, _, _, cx| {
                if contexts {
                    this.read_contexts(cx);
                } else {
                    this.read_pods(cx);
                }
            }));
        div()
            .flex_1()
            .flex()
            .child(EmptyState::new(IconName::ShipWheel, Msg::error(e)).action(again))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let spinner = || div().p(px(16.0)).child(Spinner::new()).into_any_element();
        let empty = |title: Msg, description: Msg| {
            div()
                .flex_1()
                .flex()
                .child(EmptyState::new(IconName::ShipWheel, title).description(description))
                .into_any_element()
        };
        match &self.contexts {
            None => return spinner(),
            Some(Err(e)) => return Self::failure(e, true, cx),
            Some(Ok(c)) if c.names.is_empty() => {
                return empty(msg!("kubernetes-noContext"), msg!("kubernetes-noContextHint"));
            }
            Some(Ok(_)) => {}
        }
        let content = match &self.pods {
            _ if self.chosen.is_none() => empty(msg!("kubernetes-choose"), msg!("kubernetes-chooseHint")),
            Some(Ok(pods)) => self.list(pods, theme, cx),
            Some(Err(e)) if !self.reading => Self::failure(e, false, cx),
            _ => spinner(),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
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
                    .border_color(theme.palette.border)
                    .child(div().w(px(320.0)).child(self.chooser.clone()))
                    .child(div().w(px(260.0)).child(self.search.clone()))
                    .child(div().flex_1())
                    .child(
                        Button::new("kubernetes-refresh", msg!("kubernetes-refresh"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::RefreshCw)
                            .loading(self.reading)
                            .disabled(self.chosen.is_none())
                            .on_click(cx.listener(|this, _, _, cx| this.read_pods(cx))),
                    ),
            )
            .child(content)
            .children(self.logs.as_ref().map(|l| self.logs_pane(l, theme, cx)))
            .into_any_element()
    }
}

impl Render for KubernetesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                ViewHeader::new(Page::Kubernetes.icon(), Page::Kubernetes.label())
                    .description(msg!("kubernetes-readOnly")),
            )
            .child(self.body(&theme, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pod_is_found_by_any_of_its_names() {
        let pod = Pod {
            namespace: "shop".into(),
            name: "web-1".into(),
            health: Health::Failing,
            status: "CrashLoopBackOff".into(),
            containers: vec!["web".into()],
            ready: 0,
            restarts: 3,
            node: "node-a".into(),
            created: String::new(),
        };
        for query in ["", "web", "SHOP web", "crash", "node-a"] {
            assert!(matches(&pod, query), "{query}");
        }
        assert!(!matches(&pod, "web jobs"));
    }
}
