//! The component gallery: every component of `nexora-widgets`, in both
//! themes and in every language, to check them by eye and with the
//! keyboard. Run with `cargo xtask gallery` (development only).

#![allow(
    clippy::too_many_lines,
    clippy::struct_excessive_bools,
    reason = "a showcase: one long view with independent toggles"
)]

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Axis, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, WindowOptions, div,
    prelude::FluentBuilder, px,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::Lang;
use nexora_ui::theme::{Accent, Mode, Theme, text};
use nexora_widgets::choice::{Checkbox, Choice, RadioGroup, SegmentedControl, Switch};
use nexora_widgets::code::CodeBlock;
use nexora_widgets::data::{Column, DataList, RelativeTime, SortKey, now_millis};
use nexora_widgets::dialog::{self, ConfirmDialog, ConfirmOutcome, Confirmation, Dialog, DialogSize};
use nexora_widgets::disclosure::{Accordion, Collapsible};
use nexora_widgets::feedback::{
    Badge, EmptyState, ErrorState, OfflineBanner, ProgressBar, Skeleton, Spinner, StatusDot, Tag, Tone,
};
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberInput, SearchInput, TextField};
use nexora_widgets::kbd::KbdSequence;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::menu::{Menu, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabBar, TabBarItem, TabItem, Tabs, ViewHeader};
use nexora_widgets::popover::{Popover, hover_card};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::select::{Select, SelectOption};
use nexora_widgets::splitter::{PanelSide, PanelState, Splitter};
use nexora_widgets::tech_icon::TechIcon;
use nexora_widgets::toast::{ToastOptions, Toaster, Toasts};
use nexora_widgets::tree::{TreeItem, TreeView};
use nexora_widgets::{Assets, Button, ButtonSize, ButtonVariant, IconButton, IconName, Text, msg};

const README: &str = "## NEXORA\n\nA **native** workspace for developers: projects, Git, terminals.\n\n- Fast\n- Local, *no cloud*\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n[Website](https://example.com)\n";

const CODE: &str = "package main\n\nimport \"fmt\"\n\n// main prints a greeting.\nfunc main() {\n\tfmt.Println(\"hello\", 42)\n}\n";

/// A file of the sample list.
#[derive(Clone, Debug)]
struct File {
    name: &'static str,
    language: &'static str,
    size: i64,
}

struct Gallery {
    dark: bool,
    lang: Lang,
    checked: bool,
    switch_on: bool,
    radio: SharedString,
    segment: SharedString,
    tab: SharedString,
    tabs: Vec<&'static str>,
    active_tab: SharedString,
    dialog_open: bool,
    dialog_close: gpui::FocusHandle,
    confirm: Option<Entity<ConfirmDialog>>,
    field: Entity<TextField>,
    area: Entity<TextField>,
    search: Entity<SearchInput>,
    number: Entity<NumberInput>,
    select: Entity<Select>,
    menu: Entity<Menu>,
    popover: Entity<Popover>,
    details: bool,
    question: Option<SharedString>,
    tree: Entity<TreeView>,
    list: Entity<DataList<File>>,
    code: Entity<CodeBlock>,
    markdown: Entity<Markdown>,
    panel: Entity<PanelState>,
    toaster: Entity<Toaster>,
    scroll: gpui::ScrollHandle,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextField::new(
                msg!("dev-gallery-field"),
                msg!("dev-gallery-placeholder"),
                window,
                cx,
            )
        });
        let area = cx.new(|cx| {
            TextField::multiline(
                msg!("dev-gallery-field"),
                msg!("dev-gallery-placeholder"),
                3,
                window,
                cx,
            )
        });
        let search =
            cx.new(|cx| SearchInput::new(msg!("dev-gallery-search"), msg!("dev-gallery-search"), window, cx));
        let number = cx.new(|cx| NumberInput::new(msg!("dev-gallery-number"), Some(42.0), window, cx));
        let select = cx.new(|cx| {
            let options = vec![
                SelectOption::new("a", msg!("dev-gallery-optionA")),
                SelectOption::new("b", msg!("dev-gallery-optionB")),
            ];
            Select::new(
                "select",
                msg!("dev-gallery-language"),
                options,
                Some("a".into()),
                cx,
            )
        });
        let menu = cx.new(|cx| {
            let entries = vec![
                MenuItem::new("rename", msg!("dev-gallery-rename"))
                    .icon(IconName::Pencil)
                    .shortcut("F2")
                    .into(),
                MenuItem::new("copy", msg!("dev-gallery-copy"))
                    .icon(IconName::Copy)
                    .shortcut("Mod+C")
                    .into(),
                MenuEntry::Separator,
                MenuItem::new("delete", msg!("dev-gallery-delete"))
                    .icon(IconName::Trash2)
                    .danger()
                    .into(),
            ];
            Menu::new(msg!("dev-gallery-menu"), entries, cx)
        });
        let popover = cx.new(|cx| {
            Popover::new(
                msg!("dev-gallery-popover"),
                |_, cx| {
                    div()
                        .child(nexora_ui::i18n::t(&msg!("dev-gallery-popoverText"), cx))
                        .into_any_element()
                },
                cx,
            )
        });
        let tree = cx.new(|cx| {
            let roots = vec![
                TreeItem::branch(
                    "src",
                    Text::data("src"),
                    vec![
                        TreeItem::leaf("src/main.rs", Text::data("main.rs")).icon(IconName::File),
                        TreeItem::lazy("src/ui", Text::data("ui")).icon(IconName::Folder),
                    ],
                )
                .icon(IconName::Folder),
                TreeItem::leaf("Cargo.toml", Text::data("Cargo.toml")).icon(IconName::File),
            ];
            TreeView::new(msg!("dev-gallery-tree"), roots, cx).with_loader(|item| {
                let id = item.id.to_string();
                Box::new(move || {
                    std::thread::sleep(Duration::from_millis(600));
                    Ok(vec![
                        TreeItem::leaf(format!("{id}/view.rs"), Text::data("view.rs")).icon(IconName::File),
                    ])
                })
            })
        });
        let list = cx.new(|cx| {
            let columns = vec![
                Column::new("name", msg!("dev-gallery-columnName"), 200.0, |f: &File, _, _| {
                    div().child(f.name).into_any_element()
                })
                .sort_by(|f| SortKey::from(f.name)),
                Column::new(
                    "language",
                    msg!("dev-gallery-columnLanguage"),
                    140.0,
                    |f: &File, _, _| {
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(TechIcon::new(f.language).size(nexora_widgets::IconSize::Sm))
                            .child(nexora_widgets::tech_icon::tech_name(f.language))
                            .into_any_element()
                    },
                )
                .sort_by(|f| SortKey::from(f.language)),
                Column::new(
                    "size",
                    msg!("dev-gallery-columnSize"),
                    100.0,
                    |f: &File, _, cx| {
                        #[allow(clippy::cast_sign_loss, reason = "sample sizes are positive")]
                        let size = nexora_ui::i18n::Format::of(cx).bytes(f.size as u64);
                        div().child(size).into_any_element()
                    },
                )
                .sort_by(|f| SortKey::from(f.size))
                .align_end(),
            ];
            let mut list = DataList::new(msg!("dev-gallery-list"), columns, |f: &File| f.name.into(), cx)
                .sorted_by("name", true);
            let files = (0..200)
                .map(|i| {
                    let (name, language) = match i % 4 {
                        0 => ("main.go", "go"),
                        1 => ("index.ts", "typescript"),
                        2 => ("lib.rs", "rust"),
                        _ => ("app.py", "python"),
                    };
                    File {
                        name: Box::leak(format!("{i:03}-{name}").into_boxed_str()),
                        language,
                        size: (i * 1_337) % 90_000 + 120,
                    }
                })
                .collect();
            list.set_rows(files, cx);
            list
        });
        let code = cx.new(|cx| CodeBlock::new(CODE, "go", cx).line_numbers(1));
        let markdown = cx.new(|cx| Markdown::new(README, cx));
        let panel = cx.new(|_| PanelState::new(180.0, 120.0, 320.0).collapsible(0.0, false));
        Self {
            dark: true,
            lang: Lang::En,
            checked: true,
            switch_on: false,
            radio: "a".into(),
            segment: "list".into(),
            tab: "one".into(),
            tabs: vec!["main.rs", "lib.rs", "README.md"],
            active_tab: "main.rs".into(),
            dialog_open: false,
            dialog_close: cx.focus_handle(),
            confirm: None,
            field,
            area,
            search,
            number,
            select,
            menu,
            popover,
            details: true,
            question: Some("first".into()),
            tree,
            list,
            code,
            markdown,
            panel,
            toaster: cx.new(|_| Toaster),
            scroll: gpui::ScrollHandle::new(),
        }
    }

    fn set_theme(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.dark = dark;
        let mode = if dark { Mode::Dark } else { Mode::Light };
        cx.set_global(Theme::new(mode, Accent::default(), false));
        cx.refresh_windows();
    }

    fn open_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spec = Confirmation::new(msg!("dev-gallery-confirmTitle"), msg!("dev-gallery-delete"));
        spec.consequences = vec![
            msg!("dev-gallery-consequence1").into(),
            msg!("dev-gallery-consequence2").into(),
        ];
        spec.confirmation_text = Some("feature/login".into());
        let confirm = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        cx.subscribe(&confirm, |this, _, outcome: &ConfirmOutcome, cx| {
            this.confirm = None;
            if *outcome == ConfirmOutcome::Confirmed {
                Toasts::success(msg!("dev-gallery-deleted"), ToastOptions::default(), cx);
            }
            cx.notify();
        })
        .detach();
        self.confirm = Some(confirm);
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog_open = true;
        dialog::open(vec![self.dialog_close.clone()], window, cx);
        cx.notify();
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_open {
            self.dialog_open = false;
            dialog::close(window, cx);
            cx.notify();
        }
    }
}

fn section(title: impl Into<Text>, content: impl IntoElement, cx: &App) -> impl IntoElement {
    let theme = cx.global::<Theme>();
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .p(px(16.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(theme.palette.border)
        .child(
            div()
                .text_size(px(text::SM.size))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(nexora_ui::i18n::text(&title.into(), cx)),
        )
        .child(content)
}

fn row() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(px(8.0))
}

impl Gallery {
    fn buttons(cx: &mut Context<Self>) -> AnyElement {
        row()
            .child(Button::new("primary", msg!("dev-gallery-primary")).variant(ButtonVariant::Primary))
            .child(Button::new("secondary", msg!("dev-gallery-secondary")))
            .child(Button::new("ghost", msg!("dev-gallery-ghost")).variant(ButtonVariant::Ghost))
            .child(
                Button::new("danger", msg!("dev-gallery-danger"))
                    .variant(ButtonVariant::Danger)
                    .icon(IconName::Trash2),
            )
            .child(Button::new("small", msg!("dev-gallery-small")).size(ButtonSize::Xs))
            .child(Button::new("loading", msg!("dev-gallery-loading")).loading(true))
            .child(Button::new("disabled", msg!("dev-gallery-secondary")).disabled(true))
            .child(
                IconButton::new("refresh", IconName::RefreshCw, msg!("dev-gallery-tooltip"))
                    .shortcut("Mod+R"),
            )
            .child(KbdSequence::new("Mod+Shift+P"))
            .child(
                Button::new("success-toast", msg!("dev-gallery-toastSuccess")).on_click(|_, _, cx| {
                    Toasts::success(msg!("dev-gallery-toastSuccess"), ToastOptions::default(), cx);
                }),
            )
            .child(
                Button::new("error-toast", msg!("dev-gallery-toastError")).on_click(|_, _, cx| {
                    let options = ToastOptions {
                        description: Some(msg!("dev-gallery-toastErrorDescription").into()),
                        ..ToastOptions::default()
                    };
                    Toasts::error(msg!("dev-gallery-toastError"), options, cx);
                }),
            )
            .child(
                Button::new("progress-toast", msg!("dev-gallery-toastProgress")).on_click(cx.listener(
                    |_, _, _, cx| {
                        let id =
                            Toasts::progress(msg!("dev-gallery-toastProgress"), ToastOptions::default(), cx);
                        cx.spawn(async move |_, cx| {
                            for step in 1..=10 {
                                cx.background_executor().timer(Duration::from_millis(250)).await;
                                cx.update(|cx| {
                                    Toasts::progress_update(id, Some(f64::from(step) / 10.0), None, cx);
                                });
                            }
                            cx.update(|cx| {
                                Toasts::progress_done(id, Some(msg!("dev-gallery-toastDone").into()), cx);
                            });
                        })
                        .detach();
                    },
                )),
            )
            .into_any_element()
    }

    fn sections(&self, cx: &mut Context<Self>) -> AnyElement {
        let text = || nexora_ui::i18n::t(&msg!("dev-gallery-popoverText"), cx);
        let (first, second, alone) = (text(), text(), text());
        let (one, many) = (cx.entity().downgrade(), cx.entity().downgrade());
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .max_w(px(480.0))
            .child(
                Collapsible::new("details", msg!("dev-gallery-collapsible"), self.details)
                    .content(alone)
                    .on_toggle(move |open, _, cx| {
                        let _ = one.update(cx, |g, cx| {
                            g.details = open;
                            cx.notify();
                        });
                    }),
            )
            .child(
                Accordion::new("questions", msg!("dev-gallery-accordion"), self.question.clone())
                    .section("first", msg!("dev-gallery-tabOne"), first)
                    .section("second", msg!("dev-gallery-tabTwo"), second)
                    .on_change(move |open, _, cx| {
                        let _ = many.update(cx, |g, cx| {
                            g.question = open;
                            cx.notify();
                        });
                    }),
            )
            .into_any_element()
    }

    fn choices(&self, cx: &mut Context<Self>) -> AnyElement {
        let options = vec![
            Choice::new("a", msg!("dev-gallery-optionA")),
            Choice::new("b", msg!("dev-gallery-optionB")),
        ];
        let views = vec![
            Choice::new("list", msg!("dev-gallery-list")),
            Choice::new("grid", msg!("dev-gallery-grid")),
        ];
        let this = cx.entity().downgrade();
        let (a, b, c, d) = (this.clone(), this.clone(), this.clone(), this);
        row()
            .child(
                Checkbox::new("checkbox", msg!("dev-gallery-checkbox"), self.checked).on_change(
                    move |v, _, cx| {
                        let _ = a.update(cx, |g, cx| {
                            g.checked = v;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                Switch::new("switch", msg!("dev-gallery-switch"), self.switch_on).on_change(
                    move |v, _, cx| {
                        let _ = b.update(cx, |g, cx| {
                            g.switch_on = v;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                RadioGroup::new("radio", msg!("dev-gallery-radio"), options, self.radio.clone()).on_change(
                    move |v, _, cx| {
                        let _ = c.update(cx, |g, cx| {
                            g.radio = v;
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                SegmentedControl::new(
                    "segment",
                    msg!("dev-gallery-segmented"),
                    views,
                    self.segment.clone(),
                )
                .on_change(move |v, _, cx| {
                    let _ = d.update(cx, |g, cx| {
                        g.segment = v;
                        cx.notify();
                    });
                }),
            )
            .into_any_element()
    }

    fn display() -> AnyElement {
        let error = AppError::new(ErrorCode::Internal);
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                row()
                    .child(Spinner::new())
                    .child(Badge::new(msg!("dev-gallery-online")).tone(Tone::Success))
                    .child(Badge::new(msg!("dev-gallery-modified")).tone(Tone::Warning))
                    .child(Badge::new(msg!("dev-gallery-failed")).tone(Tone::Danger))
                    .child(Tag::new("tag", msg!("dev-gallery-tag")).on_remove(|_, _, _| {}))
                    .child(StatusDot::new(Tone::Success).label(msg!("dev-gallery-online")))
                    .child(TechIcon::new("go").labelled())
                    .child(TechIcon::new("docker").labelled())
                    .child(TechIcon::new("rust").labelled())
                    .child(RelativeTime::new("time", now_millis() - 3 * 60_000)),
            )
            .child(ProgressBar::new(
                "progress",
                Some(0.6),
                1.0,
                msg!("dev-gallery-progress"),
            ))
            .child(ProgressBar::new(
                "progress-unknown",
                None,
                1.0,
                msg!("dev-gallery-progress"),
            ))
            .child(Skeleton::new("skeleton", 16.0))
            .child(OfflineBanner)
            .child(
                row()
                    .items_start()
                    .child(
                        div().w(px(320.0)).child(
                            EmptyState::new(IconName::GitPullRequest, msg!("dev-gallery-emptyTitle"))
                                .description(msg!("dev-gallery-emptyDescription")),
                        ),
                    )
                    .child(
                        div()
                            .w(px(320.0))
                            .child(ErrorState::new("error", &error).on_retry(|_, _, _| {})),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let this = cx.entity().downgrade();
        let langs = vec![
            Choice::new("en", Text::data("English")),
            Choice::new("fr", Text::data("Français")),
            Choice::new("pseudo", Text::data("Pseudo")),
        ];
        let lang_value = match self.lang {
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::Pseudo => "pseudo",
        };
        let (theme_this, lang_this, tab_this, bar_this, close_this, order_this) = (
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this.clone(),
            this,
        );
        let header = ViewHeader::new(IconName::Palette, msg!("dev-gallery-title"))
            .description(msg!("dev-gallery-description"))
            .action(
                SegmentedControl::new("lang", msg!("dev-gallery-language"), langs, lang_value).on_change(
                    move |v, _, cx| {
                        let lang = match v.as_ref() {
                            "fr" => Lang::Fr,
                            "pseudo" => Lang::Pseudo,
                            _ => Lang::En,
                        };
                        nexora_ui::i18n::set_language(lang, cx);
                        let _ = lang_this.update(cx, |g, cx| {
                            g.lang = lang;
                            cx.notify();
                        });
                    },
                ),
            )
            .action(
                Switch::new("dark", msg!("dev-gallery-dark"), self.dark).on_change(move |v, _, cx| {
                    let _ = theme_this.update(cx, |g, cx| g.set_theme(v, cx));
                }),
            );

        let inputs = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .max_w(px(480.0))
            .child(
                Field::new(msg!("dev-gallery-field"), self.field.clone())
                    .description(msg!("dev-gallery-fieldDescription")),
            )
            .child(Field::new(msg!("dev-gallery-field"), self.area.clone()))
            .child(self.search.clone())
            .child(Field::new(msg!("dev-gallery-number"), self.number.clone()))
            .child(Field::new(msg!("dev-gallery-language"), self.select.clone()));

        let overlays =
            row()
                .child(
                    Button::new("open-dialog", msg!("dev-gallery-openDialog"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx))),
                )
                .child(
                    Button::new("open-confirm", msg!("dev-gallery-openConfirm"))
                        .variant(ButtonVariant::Danger)
                        .on_click(cx.listener(|this, _, window, cx| this.open_confirm(window, cx))),
                )
                .child(
                    div()
                        .child(
                            IconButton::new("more", IconName::MoreHorizontal, msg!("dev-gallery-more"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.menu.update(cx, |m, cx| m.toggle(window, cx));
                                })),
                        )
                        .child(self.menu.clone()),
                )
                .child(
                    div()
                        .child(Button::new("open-popover", msg!("dev-gallery-popover")).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.popover.update(cx, |p, cx| p.toggle(window, cx));
                            }),
                        ))
                        .child(self.popover.clone()),
                )
                .child(
                    div()
                        .id("hover-card")
                        .child(nexora_ui::i18n::t(&msg!("dev-gallery-hoverCard"), cx))
                        .hoverable_tooltip(hover_card(|_, cx| {
                            div()
                                .child(nexora_ui::i18n::t(&msg!("dev-gallery-popoverText"), cx))
                                .into_any_element()
                        })),
                )
                .child(
                    div()
                        .id("right-click")
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(theme.palette.border_strong)
                        .child(nexora_ui::i18n::t(&msg!("dev-gallery-rightClick"), cx))
                        .on_mouse_down(
                            gpui::MouseButton::Right,
                            cx.listener(|this, e: &gpui::MouseDownEvent, window, cx| {
                                this.menu.update(cx, |m, cx| m.open_at(e.position, window, cx));
                            }),
                        ),
                );

        let tab_items = vec![
            TabItem::new("one", msg!("dev-gallery-tabOne")).icon(IconName::FileDiff),
            TabItem::new("two", msg!("dev-gallery-tabTwo")).icon(IconName::GitCommitHorizontal),
        ];
        let bar_items: Vec<TabBarItem> = self
            .tabs
            .iter()
            .map(|t| TabBarItem::new(*t, Text::data(*t)).icon(IconName::File))
            .collect();
        let tabs = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                Tabs::new("tabs", msg!("dev-gallery-tabs"), tab_items, self.tab.clone()).on_select(
                    move |v, _, cx| {
                        let _ = tab_this.update(cx, |g, cx| {
                            g.tab = v.clone();
                            cx.notify();
                        });
                    },
                ),
            )
            .child(
                TabBar::new("bar", msg!("dev-gallery-openFiles"), bar_items)
                    .active(Some(self.active_tab.clone()))
                    .on_select(move |id, _, cx| {
                        let _ = bar_this.update(cx, |g, cx| {
                            g.active_tab = id.clone();
                            cx.notify();
                        });
                    })
                    .on_close(move |id, _, cx| {
                        let _ = close_this.update(cx, |g, cx| {
                            g.tabs.retain(|t| *t != id.as_ref());
                            cx.notify();
                        });
                    })
                    .on_reorder(move |order, _, cx| {
                        let _ = order_this.update(cx, |g, cx| {
                            let mut next = Vec::new();
                            for id in order {
                                if let Some(t) = g.tabs.iter().find(|t| **t == id.as_ref()) {
                                    next.push(*t);
                                }
                            }
                            g.tabs = next;
                            cx.notify();
                        });
                    }),
            );

        let lists = div()
            .h(px(320.0))
            .border_1()
            .border_color(theme.palette.border)
            .child(Splitter::new(
                "split",
                Axis::Horizontal,
                PanelSide::Start,
                &self.panel,
                msg!("dev-gallery-tree"),
                self.tree.clone(),
                self.list.clone(),
            ));

        let code = div()
            .flex()
            .gap(px(16.0))
            .items_start()
            .child(div().flex_1().child(self.code.clone()))
            .child(div().flex_1().child(self.markdown.clone()));

        let body = div()
            .id("gallery-body")
            .overflow_y_scroll()
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(section(msg!("dev-gallery-buttons"), Self::buttons(cx), cx))
            .child(section(msg!("dev-gallery-inputs"), inputs, cx))
            .child(section(msg!("dev-gallery-choices"), self.choices(cx), cx))
            .child(section(msg!("dev-gallery-overlays"), overlays, cx))
            .child(section(msg!("dev-gallery-sections"), self.sections(cx), cx))
            .child(section(msg!("dev-gallery-display"), Self::display(), cx))
            .child(section(msg!("dev-gallery-tabs"), tabs, cx))
            .child(section(msg!("dev-gallery-lists"), lists, cx))
            .child(section(msg!("dev-gallery-code"), code, cx))
            .scrollbar_for(&self.scroll);

        let dialog_close = self.dialog_close.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.palette.bg)
            .text_color(theme.palette.text)
            .font(nexora_ui::fonts::sans())
            .text_size(px(text::SM.size))
            .capture_key_down(|event: &gpui::KeyDownEvent, window, cx| {
                let m = event.keystroke.modifiers;
                if event.keystroke.key == "tab" && !m.control && !m.alt {
                    nexora_ui::layers::move_focus(!m.shift, window, cx);
                    cx.stop_propagation();
                }
            })
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .when(self.dialog_open, |d| {
                d.child(
                    Dialog::new(msg!("dev-gallery-dialogTitle"))
                        .description(msg!("dev-gallery-dialogDescription"))
                        .size(DialogSize::Sm)
                        .close_button(&dialog_close)
                        .on_close({
                            let this = cx.entity().downgrade();
                            move |window, cx| {
                                let _ = this.update(cx, |g, cx| g.close_dialog(window, cx));
                            }
                        })
                        .footer(
                            Button::new("ok", msg!("dev-gallery-ok"))
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                        ),
                )
            })
            .when_some(self.confirm.clone(), ParentElement::child)
            .child(self.toaster.clone())
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            nexora_ui::fonts::load(cx);
            cx.set_global(Theme::default());
            nexora_ui::i18n::set_language(Lang::En, cx);
            let options = WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(
                    None,
                    gpui::size(px(1200.0), px(860.0)),
                    cx,
                ))),
                ..WindowOptions::default()
            };
            let opening = cx.open_window(options, |window, cx| cx.new(|cx| Gallery::new(window, cx)));
            cx.spawn(async move |cx| {
                if let Err(e) = opening.await {
                    tracing::error!(error = %e, "gallery window not opened");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}
