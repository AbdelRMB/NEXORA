//! The labels and milestones of a repository: a list of each, and the form
//! that creates, changes or deletes one.

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rgb,
};
use nexora_core::AppError;
use nexora_github::{Label, LabelDraft, MilestoneDraft, MilestoneInfo};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::date::{DateChanged, DatePicker};
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::feedback::{Badge, Spinner, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::conversation::{Loading, colour, faint_line, label_tag};
use crate::github::{GitHubService, Sorting, SortingChange};

/// Height of the body: the same for every page, so the dialog does not
/// jump.
const HEIGHT: f32 = 380.0;
/// The colours offered; any other can be typed.
const COLOURS: [&str; 8] = [
    "d73a4a", "e99695", "fbca04", "0e8a16", "0075ca", "5319e7", "bfdadc", "6e7781",
];

/// The dialog was closed; `true` when something was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortingClosed(pub bool);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Labels,
    Milestones,
}

/// What the dialog shows.
#[derive(Clone)]
enum Page {
    List,
    /// The form of a label: a new one, or the one of this name.
    Label(Option<String>),
    /// The form of a milestone: a new one, or the one of this number.
    Milestone(Option<u64>),
    /// Asks before this is deleted.
    Delete(SortingChange, String),
}

/// The labels and milestones of a repository.
pub struct SortingDialog {
    github: GitHubService,
    project: String,
    part: Part,
    page: Page,
    lists: Loading<Sorting>,
    name: Entity<TextField>,
    color: Entity<TextField>,
    about: Entity<TextField>,
    due: Entity<DatePicker>,
    busy: bool,
    changed: bool,
    error: Option<AppError>,
    close: gpui::FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SortingDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SortingDialog")
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<SortingClosed> for SortingDialog {}

impl SortingDialog {
    /// The labels and milestones of `project`, read in the background.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |label: Msg, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, Text::data(""), window, cx))
        };
        let name = field(msg!("github-sorting-name"), window, cx);
        let color = field(msg!("github-sorting-color"), window, cx);
        let about = field(msg!("github-sorting-description"), window, cx);
        let due = cx.new(|cx| DatePicker::new("github-sorting-due", msg!("github-sorting-due"), None, cx));
        let mut subscriptions: Vec<Subscription> = [&name, &color, &about]
            .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
            .into();
        subscriptions.push(cx.subscribe(&due, |_, _, _: &DateChanged, cx| cx.notify()));
        let close = cx.focus_handle();
        dialog::open(vec![close.clone()], window, cx);
        window.focus(&close, cx);
        let mut this = Self {
            github,
            project,
            part: Part::Labels,
            page: Page::List,
            lists: Loading::Busy,
            name,
            color,
            about,
            due,
            busy: false,
            changed: false,
            error: None,
            close,
            _subscriptions: subscriptions,
        };
        this.load(false, cx);
        this
    }

    fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.lists, Loading::Ready(_)),
            cx,
            move |github| github.sorting(&project, force),
            move |this, result, cx| {
                this.lists = match result {
                    Ok(lists) => Loading::Ready(lists),
                    Err(e) => Loading::Failed(e),
                };
                cx.notify();
            },
        );
    }

    /// Shows a page; the forms start from what they change.
    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let (mut name, mut color, mut about, mut due) =
            (String::new(), COLOURS[4].to_string(), String::new(), None);
        let mut focus = vec![];
        match (&page, &self.lists) {
            (Page::Label(Some(of)), Loading::Ready(lists)) => {
                if let Some(label) = lists.labels.iter().find(|l| l.name == *of) {
                    name.clone_from(&label.name);
                    color.clone_from(&label.color);
                    about = label.description.clone().unwrap_or_default();
                }
            }
            (Page::Milestone(Some(of)), Loading::Ready(lists)) => {
                if let Some(milestone) = lists.milestones.iter().find(|m| m.number == *of) {
                    name.clone_from(&milestone.title);
                    about = milestone.description.clone().unwrap_or_default();
                    due = milestone.due_day();
                }
            }
            _ => {}
        }
        for (field, text) in [(&self.name, &name), (&self.color, &color), (&self.about, &about)] {
            field.update(cx, |f, cx| f.load_text(text, window, cx));
        }
        self.due.update(cx, |d, cx| d.set_value(due, cx));
        if matches!(page, Page::Label(_) | Page::Milestone(_)) {
            focus.push(gpui::Focusable::focus_handle(self.name.read(cx), cx));
        }
        focus.push(self.close.clone());
        window.focus(&focus[0], cx);
        dialog::set_focus_order(focus, cx);
        self.page = page;
        cx.notify();
    }

    /// What the form would send, once valid.
    fn draft(&self, cx: &Context<Self>) -> Option<SortingChange> {
        let text = |f: &Entity<TextField>| f.read(cx).text(cx).trim().to_string();
        match &self.page {
            Page::Label(current) => {
                let label = LabelDraft {
                    name: text(&self.name),
                    color: text(&self.color).trim_start_matches('#').to_lowercase(),
                    description: text(&self.about),
                };
                label
                    .validate()
                    .is_ok()
                    .then(|| SortingChange::Label(current.clone(), label))
            }
            Page::Milestone(number) => {
                let milestone = MilestoneDraft {
                    title: text(&self.name),
                    description: text(&self.about),
                    due: self.due.read(cx).value(),
                };
                milestone
                    .validate()
                    .is_ok()
                    .then_some(SortingChange::Milestone(*number, milestone))
            }
            Page::Delete(change, _) => Some(change.clone()),
            Page::List => None,
        }
    }

    fn send(&mut self, change: SortingChange, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (github, project) = (self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { github.change_sorting(&project, &change) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        this.changed = true;
                        this.show(Page::List, window, cx);
                        this.load(true, cx);
                    }
                    Err(e) => this.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        dialog::close(window, cx);
        cx.emit(SortingClosed(self.changed));
    }

    /// The buttons at the end of a line.
    fn line_buttons(
        &self,
        i: usize,
        name: &str,
        edit: Page,
        delete: SortingChange,
        cx: &mut Context<Self>,
    ) -> [IconButton; 2] {
        let title = name.to_string();
        [
            IconButton::new(
                ("github-sorting-edit", i),
                IconName::Pencil,
                msg!("github-sorting-editOf", name = name.to_string()),
            )
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show(edit.clone(), window, cx);
            })),
            IconButton::new(
                ("github-sorting-delete", i),
                IconName::Trash2,
                msg!("github-sorting-deleteOf", name = name.to_string()),
            )
            .size(ButtonSize::Sm)
            .variant(ButtonVariant::Ghost)
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show(Page::Delete(delete.clone(), title.clone()), window, cx);
            })),
        ]
    }

    fn label_line(&self, i: usize, label: &Label, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let buttons = self.line_buttons(
            i,
            &label.name,
            Page::Label(Some(label.name.clone())),
            SortingChange::DeleteLabel(label.name.clone()),
            cx,
        );
        line(theme)
            .child(
                div()
                    .flex_none()
                    .max_w(px(200.0))
                    .child(label_tag(("github-sorting-label", i), label)),
            )
            .child(
                faint_line(label.description.clone().unwrap_or_default(), theme)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .children(buttons)
            .into_any_element()
    }

    fn milestone_line(
        &self,
        i: usize,
        milestone: &MilestoneInfo,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (number, open) = (milestone.number, milestone.state != "closed");
        let format = Format::of(cx);
        let late = open && milestone.due_day().is_some_and(|d| d < format.today());
        let progress = milestone.progress();
        let mut about = vec![t(
            &msg!(
                "github-sorting-progress",
                done = i64::from(milestone.closed_issues),
                total = i64::from(milestone.closed_issues) + i64::from(milestone.open_issues)
            ),
            cx,
        )];
        if let Some(day) = milestone.due_day() {
            about.push(t(&msg!("github-sorting-dueOn", day = format.day(day)), cx));
        }
        let buttons = self.line_buttons(
            i,
            &milestone.title,
            Page::Milestone(Some(number)),
            SortingChange::DeleteMilestone(number),
            cx,
        );
        line(theme)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().min_w_0().truncate().child(milestone.title.clone()))
                            .when(!open, |d| d.child(Badge::new(msg!("github-sorting-closed"))))
                            .when(late, |d| {
                                d.child(Badge::new(msg!("github-sorting-late")).tone(Tone::Warning))
                            }),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(theme.palette.surface_hover)
                            .child(
                                #[allow(clippy::cast_precision_loss, reason = "a percentage")]
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(theme.palette.success)
                                    .w(gpui::relative(progress.unwrap_or(0) as f32 / 100.0)),
                            ),
                    )
                    .child(faint_line(about.join(" · "), theme)),
            )
            .child(
                Button::new(
                    ("github-sorting-open", i),
                    if open {
                        msg!("github-pulls-closeConfirm")
                    } else {
                        msg!("github-pulls-reopen")
                    },
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.send(SortingChange::OpenMilestone(number, !open), window, cx);
                })),
            )
            .children(buttons)
            .into_any_element()
    }

    fn list(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let labels = self.part == Part::Labels;
        let this = cx.entity().downgrade();
        let parts = SegmentedControl::new(
            "github-sorting-part",
            msg!("github-sorting-title"),
            vec![
                Choice::new("labels", msg!("github-pulls-labels")),
                Choice::new("milestones", msg!("github-sorting-milestones")),
            ],
            if labels { "labels" } else { "milestones" },
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.part = if value.as_ref() == "labels" {
                    Part::Labels
                } else {
                    Part::Milestones
                };
                cx.notify();
            });
        });
        let note = |m: Msg, cx: &Context<Self>| div().p(px(16.0)).child(faint_line(t(&m, cx), theme));
        let lines: Vec<AnyElement> = match &self.lists {
            Loading::Idle | Loading::Busy => {
                vec![div().p(px(16.0)).child(Spinner::new()).into_any_element()]
            }
            Loading::Failed(e) => vec![note(Msg::error(e), cx).into_any_element()],
            Loading::Ready(lists) if labels => lists
                .labels
                .iter()
                .enumerate()
                .map(|(i, l)| self.label_line(i, l, theme, cx))
                .collect(),
            Loading::Ready(lists) => lists
                .milestones
                .iter()
                .enumerate()
                .map(|(i, m)| self.milestone_line(i, m, theme, cx))
                .collect(),
        };
        let empty = lines.is_empty().then(|| {
            note(
                if labels {
                    msg!("github-pulls-noLabels")
                } else {
                    msg!("github-sorting-noMilestones")
                },
                cx,
            )
        });
        let new = if labels {
            msg!("github-sorting-newLabel")
        } else {
            msg!("github-sorting-newMilestone")
        };
        div()
            .flex()
            .flex_col()
            .h(px(HEIGHT))
            .gap(px(12.0))
            .child(
                div().flex().items_center().justify_between().child(parts).child(
                    Button::new("github-sorting-new", new)
                        .icon(IconName::Plus)
                        .size(ButtonSize::Sm)
                        .disabled(!matches!(self.lists, Loading::Ready(_)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let page = if labels {
                                Page::Label(None)
                            } else {
                                Page::Milestone(None)
                            };
                            this.show(page, window, cx);
                        })),
                ),
            )
            .child(
                div()
                    .id("github-sorting-list")
                    .accessible(Role::List, t(&msg!("github-sorting-title"), cx))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(theme.palette.border)
                    .children(lines)
                    .children(empty)
                    .scrollbar(),
            )
            .into_any_element()
    }

    fn form(&self, label: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let typed = self
            .color
            .read(cx)
            .text(cx)
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        let preview = Label {
            name: self.name.read(cx).text(cx).trim().to_string(),
            color: typed.clone(),
            ..Label::default()
        };
        let swatches = COLOURS.iter().enumerate().map(|(i, c)| {
            div()
                .id(("github-sorting-colour", i))
                .accessible(Role::RadioButton, format!("#{c}"))
                .aria_selected(typed == *c)
                .tab_index(0)
                .size(px(22.0))
                .rounded(px(radius::SM))
                .border_2()
                .border_color(if typed == *c {
                    theme.palette.text
                } else {
                    theme.palette.border
                })
                .focus_visible(|s| s.border_color(theme.accent.color))
                .bg(rgb(colour(c).unwrap_or(0)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.color.update(cx, |f, cx| f.set_text(COLOURS[i], window, cx));
                    cx.notify();
                }))
        });
        let name = if label {
            msg!("github-sorting-name")
        } else {
            msg!("github-sorting-milestoneTitle")
        };
        div()
            .flex()
            .flex_col()
            .min_h(px(HEIGHT))
            .gap(px(16.0))
            .child(Field::new(name, self.name.clone()))
            .child(Field::new(msg!("github-sorting-description"), self.about.clone()))
            .when(!label, |d| {
                d.child(Field::new(msg!("github-sorting-due"), self.due.clone()))
            })
            .when(label, |d| {
                d.child(
                    Field::new(
                        msg!("github-sorting-color"),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().w(px(110.0)).child(self.color.clone()))
                            .children(swatches),
                    )
                    .error(
                        colour(&typed)
                            .is_none()
                            .then(|| msg!("github-sorting-badColor").into()),
                    ),
                )
                .when(!preview.name.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .child(label_tag(("github-sorting-preview", 0), &preview)),
                    )
                })
            })
            .into_any_element()
    }
}

/// A line of a list.
fn line(theme: &Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(6.0))
        .border_b_1()
        .border_color(theme.palette.border)
        .text_size(text_px(text::SM.size))
}

impl Render for SortingDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let (title, body) = match &self.page {
            Page::List => (msg!("github-sorting-title"), self.list(&theme, cx)),
            Page::Label(None) => (msg!("github-sorting-newLabel"), self.form(true, &theme, cx)),
            Page::Label(Some(_)) => (msg!("github-sorting-editLabel"), self.form(true, &theme, cx)),
            Page::Milestone(None) => (msg!("github-sorting-newMilestone"), self.form(false, &theme, cx)),
            Page::Milestone(Some(_)) => (msg!("github-sorting-editMilestone"), self.form(false, &theme, cx)),
            Page::Delete(change, name) => {
                let what = if matches!(change, SortingChange::DeleteLabel(_)) {
                    msg!("github-sorting-deleteLabelWhat")
                } else {
                    msg!("github-sorting-deleteMilestoneWhat")
                };
                (
                    msg!("github-sorting-deleteTitle", name = name.clone()),
                    div()
                        .min_h(px(HEIGHT))
                        .text_color(theme.palette.text_muted)
                        .child(t(&what, cx))
                        .into_any_element(),
                )
            }
        };
        let error = self.error.as_ref().map(|e| {
            div()
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.palette.danger)
                .child(t(&Msg::error(e), cx))
        });
        let draft = self.draft(cx);
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(if matches!(self.page, Page::List) {
                Button::new("github-sorting-close", msg!("ui-dialog-close"))
                    .track_focus(&self.close)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            } else {
                Button::new("github-sorting-back", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.busy)
                    .track_focus(&self.close)
                    .on_click(cx.listener(|this, _, window, cx| this.show(Page::List, window, cx)))
            })
            .when(!matches!(self.page, Page::List), |d| {
                let delete = matches!(self.page, Page::Delete(..));
                let (label, variant) = if delete {
                    (msg!("github-sorting-delete"), ButtonVariant::Danger)
                } else {
                    (msg!("github-pulls-editSave"), ButtonVariant::Primary)
                };
                d.child(
                    Button::new("github-sorting-save", label)
                        .variant(variant)
                        .loading(self.busy)
                        .disabled(draft.is_none() || self.busy)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(change) = this.draft(cx) {
                                this.send(change, window, cx);
                            }
                        })),
                )
            });
        let this = cx.entity().downgrade();
        Dialog::new(title)
            .size(DialogSize::Lg)
            .body(div().flex().flex_col().gap(px(12.0)).child(body).children(error))
            .footer(footer)
            .on_close(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.close(window, cx));
            })
    }
}
