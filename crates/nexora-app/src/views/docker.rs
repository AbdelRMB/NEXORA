//! The Docker page: the containers by Compose project, their logs, and the
//! images. Read only while the page is shown.

use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window,
    div,
};
use nexora_core::{AppError, ErrorCode};
use nexora_docker::{Action, Container, Docker, Image, State};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code_view::CodeView;
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::feedback::{Badge, EmptyState, Spinner, Tone};
use nexora_widgets::navigation::{TabItem, Tabs, ViewHeader};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use crate::nav::{Page, ProjectTab, Route};
use crate::projects::Projects;
use crate::shell::Shell;
use crate::startup::Services;
use crate::views::instant;

/// Between two readings of the engine.
const EVERY: Duration = Duration::from_secs(4);

/// What the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Containers,
    Images,
}

/// What the engine answered.
#[derive(Clone)]
struct Found {
    version: String,
    containers: Vec<Container>,
    images: Vec<Image>,
    /// The projects of NEXORA, by folder: identifier and name.
    projects: Vec<(String, uuid::Uuid, String)>,
}

/// What waits for an answer of the user.
#[derive(Clone, Debug)]
enum Asked {
    Container(Container),
    Image(Image),
}

/// A folder, written the same way whoever writes it.
fn folder_key(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn read(docker: &Docker, projects: &Projects) -> Result<Found, AppError> {
    Ok(Found {
        version: docker.version()?,
        containers: docker.containers()?,
        images: docker.images()?,
        projects: projects
            .catalogue()?
            .into_iter()
            .filter_map(|p| {
                let name = if p.display_name.is_empty() {
                    p.name
                } else {
                    p.display_name
                };
                Some((folder_key(&p.path), uuid::Uuid::parse_str(&p.id).ok()?, name))
            })
            .collect(),
    })
}

/// The Docker page.
pub struct DockerView {
    docker: Docker,
    projects: Projects,
    shell: WeakEntity<Shell>,
    found: Option<Result<Found, AppError>>,
    part: Part,
    /// The containers and images something is being done to.
    busy: HashSet<String>,
    /// The container whose logs are shown: its id and its name.
    logs: Option<(String, String)>,
    logs_view: Entity<CodeView>,
    confirm: Option<(Entity<ConfirmDialog>, Subscription)>,
    _reading: Task<()>,
}

impl std::fmt::Debug for DockerView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DockerView")
            .field("part", &self.part)
            .finish_non_exhaustive()
    }
}

fn state(state: State) -> (Tone, Msg) {
    match state {
        State::Running => (Tone::Success, msg!("docker-state-running")),
        State::Paused => (Tone::Warning, msg!("docker-state-paused")),
        State::Restarting => (Tone::Warning, msg!("docker-state-restarting")),
        State::Stopped => (Tone::Neutral, msg!("docker-state-stopped")),
    }
}

fn tool(id: String, icon: IconName, label: Msg) -> IconButton {
    IconButton::new(SharedString::from(id), icon, label)
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
}

impl DockerView {
    /// The page, read again and again.
    pub fn new(services: &Arc<Services>, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        let (docker, projects) = (services.docker.clone(), services.projects.clone());
        let reading = cx.spawn(async move |this, cx| {
            loop {
                let (docker, projects) = (docker.clone(), projects.clone());
                let found = cx.background_spawn(async move { read(&docker, &projects) }).await;
                let shown = this.update(cx, |this, cx| {
                    if let Ok(found) = &found {
                        instant::remember("docker".into(), Rc::new(found.clone()), cx);
                    }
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
            docker: services.docker.clone(),
            projects: services.projects.clone(),
            shell,
            found: instant::recall::<Found>("docker", cx).map(|found| Ok((*found).clone())),
            part: Part::Containers,
            busy: HashSet::new(),
            logs: None,
            logs_view: cx.new(|cx| CodeView::new(msg!("docker-logs"), cx)),
            confirm: None,
            _reading: reading,
        }
    }

    /// Does `work` about `ids`, then reads everything again.
    fn run(
        &mut self,
        ids: Vec<String>,
        work: impl FnOnce(&Docker) -> Result<(), AppError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.busy.extend(ids.iter().cloned());
        let (docker, projects) = (self.docker.clone(), self.projects.clone());
        let task = cx.background_spawn(async move {
            let done = work(&docker);
            (done, read(&docker, &projects))
        });
        cx.spawn(async move |this, cx| {
            let (done, found) = task.await;
            let _ = this.update(cx, |this, cx| {
                for id in &ids {
                    this.busy.remove(id);
                }
                this.found = Some(found);
                // Gone by itself: the list says so.
                if let Err(e) = done
                    && e.code() != ErrorCode::NotFound
                {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Does the same to several containers; stops at the first refusal.
    fn act(&mut self, ids: Vec<String>, action: Action, cx: &mut Context<Self>) {
        let all = ids.clone();
        self.run(ids, move |d| all.iter().try_for_each(|id| d.act(id, action)), cx);
    }

    fn ask_remove(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        let spec = match &asked {
            Asked::Container(c) => {
                let mut spec = Confirmation::new(
                    msg!("docker-removeTitle", name = c.name.clone()),
                    msg!("docker-remove"),
                );
                spec.consequences = vec![msg!("docker-removeLost").into(), msg!("docker-removeKept").into()];
                spec
            }
            Asked::Image(i) => {
                let name = i.names.first().cloned().unwrap_or_else(|| short(&i.id));
                let mut spec = Confirmation::new(
                    msg!("docker-removeImageTitle", name = name),
                    msg!("docker-remove"),
                );
                spec.consequences = vec![msg!("docker-removeImageLost").into()];
                spec
            }
        };
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let answered = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.confirm = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    match asked.clone() {
                        Asked::Container(c) => {
                            if this.logs.as_ref().is_some_and(|(id, _)| *id == c.id) {
                                this.logs = None;
                            }
                            this.act(vec![c.id], Action::Remove, cx);
                        }
                        Asked::Image(i) => {
                            this.run(vec![i.id.clone()], move |d| d.remove_image(&i.id), cx);
                        }
                    }
                }
                cx.notify();
            },
        );
        self.confirm = Some((dialog, answered));
        cx.notify();
    }

    fn open_logs(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.logs = Some((id.clone(), name));
        self.logs_view
            .update(cx, |v, cx| v.set_text("", "text", true, cx));
        let docker = self.docker.clone();
        let asked = id.clone();
        let task = cx.background_spawn(async move { docker.logs(&asked) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                // Other logs were asked for meanwhile.
                if this.logs.as_ref().is_none_or(|(shown, _)| *shown != id) {
                    return;
                }
                match result {
                    Ok(logs) => {
                        let logs = if logs.trim().is_empty() {
                            t(&msg!("docker-logsEmpty"), cx).to_string()
                        } else {
                            logs
                        };
                        this.logs_view.update(cx, |v, cx| {
                            v.set_text(&logs, "text", true, cx);
                            v.show_end();
                        });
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
}

/// The start of an id, as Docker shows it.
fn short(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}

impl DockerView {
    /// What can be done to a container.
    fn container_tools(&self, c: &Container, cx: &Context<Self>) -> AnyElement {
        let busy = self.busy.contains(&c.id);
        let runs = c.state != State::Stopped;
        let address = c
            .ports
            .iter()
            .find(|port| port.kind == "tcp")
            .map(|port| format!("http://localhost:{}", port.public));
        let click = |action: Action| {
            let id = c.id.clone();
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx| {
                this.act(vec![id.clone()], action, cx);
            })
        };
        let (removed, id, name) = (c.clone(), c.id.clone(), c.name.clone());
        div()
            .flex()
            .flex_none()
            // The same width for every row: the columns stay in line.
            .w(px(150.0))
            .justify_end()
            .gap(px(2.0))
            .children(address.map(|url| {
                tool(
                    format!("open-{}", c.id),
                    IconName::ExternalLink,
                    msg!("docker-open"),
                )
                .disabled(!runs)
                .on_click(move |_, _, cx| cx.open_url(&url))
            }))
            .child(
                tool(format!("logs-{}", c.id), IconName::FileText, msg!("docker-logs")).on_click(
                    cx.listener(move |this, _, _, cx| this.open_logs(id.clone(), name.clone(), cx)),
                ),
            )
            .child(if runs {
                tool(format!("stop-{}", c.id), IconName::CircleX, msg!("docker-stop"))
                    .disabled(busy)
                    .on_click(click(Action::Stop))
            } else {
                tool(format!("start-{}", c.id), IconName::Play, msg!("docker-start"))
                    .disabled(busy)
                    .on_click(click(Action::Start))
            })
            .child(
                tool(
                    format!("restart-{}", c.id),
                    IconName::RotateCw,
                    msg!("docker-restart"),
                )
                .disabled(busy || !runs)
                .on_click(click(Action::Restart)),
            )
            .child(
                tool(
                    format!("remove-{}", c.id),
                    IconName::Trash2,
                    msg!("docker-remove"),
                )
                .disabled(busy || runs)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_remove(Asked::Container(removed.clone()), window, cx);
                })),
            )
            .into_any_element()
    }

    fn container(&self, c: &Container, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let (tone, label) = state(c.state);
        let ports: Vec<String> = c
            .ports
            .iter()
            .map(|port| format!("{} → {}", port.public, port.private))
            .collect();
        let said = t(&label, cx);
        self.row(format!("container-{}", c.id), format!("{} {said}", c.name), theme)
            .child(
                div()
                    .w(px(110.0))
                    .flex_none()
                    .flex()
                    .child(Badge::new(label).tone(tone)),
            )
            .child(div().flex_1().min_w(px(120.0)).truncate().child(c.name.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(p.text_muted)
                    .child(c.image.clone()),
            )
            .child(
                div()
                    .w(px(130.0))
                    .flex_none()
                    .truncate()
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(ports.join(", ")),
            )
            .child(
                div()
                    .w(px(190.0))
                    .flex_none()
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(c.status.clone()),
            )
            .child(self.container_tools(c, cx))
            .into_any_element()
    }

    #[allow(clippy::unused_self, reason = "a part of the page")]
    fn row(&self, id: String, name: String, theme: &Theme) -> gpui::Stateful<gpui::Div> {
        let p = theme.palette;
        div()
            .id(SharedString::from(id))
            .accessible(Role::ListItem, name)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(nexora_ui::scale::row(36.0)))
            .px(px(16.0))
            .hover(move |s| s.bg(p.surface_hover))
    }

    /// The name of a Compose project, its project in NEXORA, and what can be
    /// done to all its containers.
    fn group(&self, list: &[&Container], found: &Found, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let first = list[0];
        let name = first.group.clone();
        let all = |runs: bool| -> Vec<String> {
            list.iter()
                .filter(|c| (c.state != State::Stopped) == runs)
                .map(|c| c.id.clone())
                .collect()
        };
        let (to_start, to_stop) = (all(false), all(true));
        let busy = list.iter().any(|c| self.busy.contains(&c.id));
        let folder = folder_key(&first.folder);
        let project = found
            .projects
            .iter()
            .find(|(path, _, _)| !folder.is_empty() && *path == folder)
            .map(|(_, id, name)| (*id, name.clone()));
        let shell = self.shell.clone();
        div()
            .id(SharedString::from(format!("group-{name}")))
            .accessible(Role::Heading, name.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(nexora_ui::scale::row(36.0)))
            .px(px(16.0))
            .bg(p.bg_subtle)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .child(name.clone()),
            )
            .children(project.map(|(id, project)| {
                Button::new(
                    SharedString::from(format!("project-{name}")),
                    msg!("docker-project", name = project),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .icon(IconName::FolderGit2)
                .on_click(move |_, window, cx| {
                    if let Some(shell) = shell.upgrade() {
                        shell.update(cx, |s, cx| {
                            s.navigate(Route::Project(id, ProjectTab::Overview), window, cx);
                        });
                    }
                })
            }))
            .child(div().flex_1())
            .children((!to_start.is_empty()).then(|| {
                tool(
                    format!("start-all-{name}"),
                    IconName::Play,
                    msg!("docker-startAll"),
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.act(to_start.clone(), Action::Start, cx);
                }))
            }))
            .children((!to_stop.is_empty()).then(|| {
                tool(
                    format!("stop-all-{name}"),
                    IconName::CircleX,
                    msg!("docker-stopAll"),
                )
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.act(to_stop.clone(), Action::Stop, cx);
                }))
            }))
            .into_any_element()
    }

    fn containers(&self, found: &Found, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // Sorted by project: those of one follow each other.
        for group in found.containers.chunk_by(|a, b| a.group == b.group) {
            if !group[0].group.is_empty() {
                let list: Vec<&Container> = group.iter().collect();
                out.push(self.group(&list, found, theme, cx));
            }
            out.extend(group.iter().map(|c| self.container(c, theme, cx)));
        }
        out
    }

    fn image(&self, i: &Image, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let format = Format::of(cx);
        let name = if i.names.is_empty() {
            t(&msg!("docker-noName"), cx).to_string()
        } else {
            i.names.join(", ")
        };
        let removed = i.clone();
        self.row(format!("image-{}", i.id), name.clone(), theme)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(
                div()
                    .w(px(120.0))
                    .flex_none()
                    .font(nexora_ui::fonts::mono())
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_faint)
                    .child(short(&i.id)),
            )
            .child(
                div()
                    .w(px(120.0))
                    .flex_none()
                    .text_color(p.text_muted)
                    .child(format.date(i.created.saturating_mul(1000))),
            )
            .child(
                div()
                    .w(px(90.0))
                    .flex_none()
                    .text_color(p.text_muted)
                    .child(format.bytes(i.size)),
            )
            .child(
                tool(
                    format!("remove-{}", i.id),
                    IconName::Trash2,
                    msg!("docker-remove"),
                )
                .disabled(self.busy.contains(&i.id))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask_remove(Asked::Image(removed.clone()), window, cx);
                })),
            )
            .into_any_element()
    }

    fn list(&self, found: &Found, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let (rows, title, none) = match self.part {
            Part::Containers => (
                self.containers(found, theme, cx),
                msg!("docker-containers"),
                msg!("docker-noContainer"),
            ),
            Part::Images => (
                found.images.iter().map(|i| self.image(i, theme, cx)).collect(),
                msg!("docker-images"),
                msg!("docker-noImage"),
            ),
        };
        if rows.is_empty() {
            return div()
                .flex_1()
                .flex()
                .child(EmptyState::new(IconName::Box, none))
                .into_any_element();
        }
        div()
            .id("docker-list")
            .accessible(Role::List, t(&title, cx))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .text_size(text_px(text::SM.size))
            .children(rows)
            .scrollbar()
            .into_any_element()
    }

    fn logs_pane(&self, id: &str, name: &str, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let p = theme.palette;
        let again = (id.to_string(), name.to_string());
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
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::SM.size))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(&msg!("docker-logsOf", name = name.to_string()), cx)),
                    )
                    .child(
                        tool(
                            "docker-logs-again".into(),
                            IconName::RefreshCw,
                            msg!("docker-logsAgain"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_logs(again.0.clone(), again.1.clone(), cx);
                        })),
                    )
                    .child(
                        tool("docker-logs-close".into(), IconName::X, msg!("docker-logsClose")).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.logs = None;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.logs_view.clone()))
            .into_any_element()
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let found = match &self.found {
            None => return div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Some(Err(e)) => {
                return div()
                    .flex_1()
                    .flex()
                    .child(EmptyState::new(IconName::Box, Msg::error(e)).description(msg!("docker-retried")))
                    .into_any_element();
            }
            Some(Ok(found)) => found,
        };
        let this = cx.entity().downgrade();
        let tabs = Tabs::new(
            "docker-parts",
            msg!("docker-parts"),
            vec![
                TabItem::new("containers", msg!("docker-containers")),
                TabItem::new("images", msg!("docker-images")),
            ],
            if self.part == Part::Images {
                "images"
            } else {
                "containers"
            },
        )
        .on_select(move |value, _, cx| {
            let part = if value == "images" {
                Part::Images
            } else {
                Part::Containers
            };
            let _ = this.update(cx, |this, cx| {
                this.part = part;
                cx.notify();
            });
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(div().flex_none().child(tabs))
            .child(self.list(found, theme, cx))
            .children(
                self.logs
                    .as_ref()
                    .map(|(id, name)| self.logs_pane(id, name, theme, cx)),
            )
            .into_any_element()
    }
}

impl Render for DockerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let mut header = ViewHeader::new(Page::Docker.icon(), Page::Docker.label());
        if let Some(Ok(found)) = &self.found {
            header = header.description(Text::data(format!("Docker Engine {}", found.version)));
        }
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(header)
            .child(self.body(&theme, cx))
            .children(self.confirm.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_the_same_however_it_is_written() {
        assert_eq!(folder_key(r"C:\Shop\"), folder_key("c:/shop"));
        assert_eq!(short("sha256:0123456789abcdef"), "0123456789ab");
    }
}
