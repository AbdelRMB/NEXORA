//! The form of a snippet, new or not. What is typed is kept when the page
//! is left, until it is saved or given up.

use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, Global, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div,
};
use nexora_core::{AppError, ErrorCode};
use nexora_i18n::{Msg, Text, msg};
use nexora_snippets::{Draft, LANGUAGES, Tag as SnippetTag, detect};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Rgb, Theme, radius, text};
use nexora_widgets::code_editor::CodeEditor;
use nexora_widgets::feedback::Tag;
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconName};

use super::{failed, language_name};
use crate::snippets::{Catalogue, Snippets};
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};

/// Longest name of a tag, in characters.
const MAX_TAG_NAME: usize = 40;

/// What the form tells the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FormEvent {
    /// Saved, with this identifier.
    Saved(String),
    /// Given up.
    Cancelled,
}

/// A form left before it was saved: the snippet and what was typed.
#[derive(Default)]
pub(super) struct Unsaved(Option<(Option<String>, Draft)>);

impl Global for Unsaved {}

impl Unsaved {
    pub(super) fn take(cx: &mut App) -> Option<(Option<String>, Draft)> {
        cx.default_global::<Self>().0.take()
    }
}

/// The form.
pub(super) struct SnippetForm {
    snippets: Snippets,
    /// The snippet changed; `None`: a new one.
    id: Option<String>,
    /// What the form showed first.
    first: Draft,
    title: Entity<TextField>,
    description: Entity<TextField>,
    code: Entity<CodeEditor>,
    language: Entity<Select>,
    category: Entity<Select>,
    project: Entity<Select>,
    tags: Vec<SnippetTag>,
    catalogue: Rc<Catalogue>,
    tag_menu: Entity<Menu>,
    naming: Option<(Entity<NameDialog>, Subscription)>,
    /// The field that is wrong, and why.
    wrong: Option<(&'static str, Msg)>,
    detected: &'static str,
    busy: bool,
    done: bool,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for SnippetForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SnippetForm")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<FormEvent> for SnippetForm {}

fn language_options(detected: &str) -> Vec<SelectOption> {
    let auto = if detected == nexora_snippets::TEXT {
        Text::from(msg!("snippets-automatic"))
    } else {
        msg!(
            "snippets-automaticFound",
            language = nexora_snippets::language::name(detected).to_string()
        )
        .into()
    };
    std::iter::once(SelectOption::new("", auto))
        .chain(
            LANGUAGES
                .iter()
                .map(|(code, _)| SelectOption::new(*code, language_name(code))),
        )
        .collect()
}

fn category_options(catalogue: &Catalogue) -> Vec<SelectOption> {
    std::iter::once(SelectOption::new("", msg!("snippets-noCategory")))
        .chain(
            catalogue
                .categories
                .iter()
                .map(|c| SelectOption::new(c.id.clone(), Text::data(c.name.clone()))),
        )
        .collect()
}

fn project_options(catalogue: &Catalogue) -> Vec<SelectOption> {
    std::iter::once(SelectOption::new("", msg!("snippets-noProject")))
        .chain(
            catalogue
                .projects
                .iter()
                .map(|(id, title)| SelectOption::new(id.clone(), Text::data(title.clone()))),
        )
        .collect()
}

fn chosen(select: &Entity<Select>, cx: &App) -> Option<String> {
    let value = select.read(cx).value()?;
    (!value.is_empty()).then(|| value.to_string())
}

fn tags_of(ids: &[String], catalogue: &Catalogue) -> Vec<SnippetTag> {
    ids.iter()
        .filter_map(|id| {
            let found = catalogue.tags.iter().find(|t| t.tag.id == *id)?;
            Some(SnippetTag {
                id: id.clone(),
                name: found.tag.name.clone(),
                color: found.tag.color.clone(),
            })
        })
        .collect()
}

impl SnippetForm {
    /// The form of `draft`; `typed`: what was typed in it before, if it was
    /// left.
    #[allow(clippy::too_many_lines, reason = "one field after the other")]
    pub(super) fn new(
        snippets: Snippets,
        id: Option<String>,
        first: Draft,
        typed: Option<Draft>,
        catalogue: Rc<Catalogue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let draft = typed.unwrap_or_else(|| first.clone());
        let detected = detect(&draft.code);
        let title = cx.new(|cx| {
            TextField::new(
                msg!("snippets-title"),
                msg!("snippets-titlePlaceholder"),
                window,
                cx,
            )
        });
        let description = cx.new(|cx| {
            TextField::growing(
                msg!("snippets-description"),
                msg!("snippets-descriptionPlaceholder"),
                4,
                window,
                cx,
            )
        });
        let shown = if draft.language.is_empty() {
            detected
        } else {
            &draft.language
        };
        let code = cx.new(|cx| {
            CodeEditor::new(
                msg!("snippets-code"),
                msg!("snippets-codePlaceholder"),
                shown,
                window,
                cx,
            )
        });
        title.update(cx, |f, cx| f.set_text(&draft.title, window, cx));
        description.update(cx, |f, cx| f.set_text(&draft.description, window, cx));
        code.update(cx, |f, cx| f.load_text(&draft.code, cx));
        let mut select = |id: &'static str, name: Msg, options, value: String| {
            cx.new(|cx| Select::new(id, name, options, Some(value.into()), cx).searchable())
        };
        let language = select(
            "snippet-language",
            msg!("snippets-language"),
            language_options(detected),
            draft.language.clone(),
        );
        let category = select(
            "snippet-category",
            msg!("snippets-category"),
            category_options(&catalogue),
            draft.category_id.clone().unwrap_or_default(),
        );
        let project = select(
            "snippet-project",
            msg!("snippets-project"),
            project_options(&catalogue),
            draft.project_id.clone().unwrap_or_default(),
        );
        let tag_menu = cx.new(|cx| Menu::new(msg!("snippets-addTag"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&code, |this: &mut Self, _, _: &Changed, cx| this.code_changed(cx)),
            cx.subscribe(&title, |this: &mut Self, _, _: &Changed, cx| {
                this.set_wrong(None, cx);
            }),
            cx.subscribe(&title, |this: &mut Self, _, _: &Submitted, cx| this.save(cx)),
            cx.subscribe(&code, |this: &mut Self, _, _: &Submitted, cx| this.save(cx)),
            cx.subscribe(&language, |this: &mut Self, _, _: &SelectChanged, cx| {
                this.colour(cx);
            }),
            cx.subscribe_in(&tag_menu, window, Self::on_tag_menu),
            cx.on_release(|this, cx| {
                if this.dirty(cx) {
                    let left = (this.id.clone(), this.draft(cx));
                    cx.default_global::<Unsaved>().0 = Some(left);
                }
            }),
        ];
        let first_field = if id.is_none() && draft.title.is_empty() {
            title.focus_handle(cx)
        } else {
            code.focus_handle(cx)
        };
        window.focus(&first_field, cx);
        Self {
            snippets,
            id,
            first,
            title,
            description,
            code,
            language,
            category,
            project,
            tags: tags_of(&draft.tags, &catalogue),
            catalogue,
            tag_menu,
            naming: None,
            wrong: None,
            detected,
            busy: false,
            done: false,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn id(&self) -> Option<&String> {
        self.id.as_ref()
    }

    /// What is typed.
    fn draft(&self, cx: &App) -> Draft {
        Draft {
            title: self.title.read(cx).text(cx).to_string(),
            language: chosen(&self.language, cx).unwrap_or_default(),
            description: self.description.read(cx).text(cx).to_string(),
            code: self.code.read(cx).text(cx),
            project_id: chosen(&self.project, cx),
            category_id: chosen(&self.category, cx),
            tags: self.tags.iter().map(|t| t.id.clone()).collect(),
        }
    }

    /// Something typed is not saved.
    pub(super) fn dirty(&self, cx: &App) -> bool {
        !self.done && self.draft(cx) != self.first
    }

    /// What is typed is given up.
    pub(super) fn give_up(&mut self) {
        self.done = true;
    }

    /// The categories, the projects or the tags changed.
    pub(super) fn sync(&mut self, catalogue: &Rc<Catalogue>, cx: &mut Context<Self>) {
        self.catalogue = catalogue.clone();
        let ids: Vec<String> = self.tags.iter().map(|t| t.id.clone()).collect();
        self.tags = tags_of(&ids, catalogue);
        let (categories, projects) = (category_options(catalogue), project_options(catalogue));
        let known = |options: &[SelectOption], select: &Entity<Select>, cx: &App| {
            chosen(select, cx).is_none_or(|v| options.iter().any(|o| o.value == v))
        };
        for (select, options) in [(&self.category, categories), (&self.project, projects)] {
            let known = known(&options, select, cx);
            select.update(cx, |s, cx| {
                s.set_options(options, cx);
                if !known {
                    s.set_value(Some("".into()), cx);
                }
            });
        }
        cx.notify();
    }

    fn set_wrong(&mut self, wrong: Option<(&'static str, Msg)>, cx: &mut Context<Self>) {
        let title = wrong.as_ref().is_some_and(|(f, _)| *f == "title");
        self.title.update(cx, |f, cx| f.set_invalid(title, cx));
        self.wrong = wrong;
        cx.notify();
    }

    fn code_changed(&mut self, cx: &mut Context<Self>) {
        let detected = detect(&self.code.read(cx).text(cx));
        if detected != self.detected {
            self.detected = detected;
            self.language
                .update(cx, |s, cx| s.set_options(language_options(detected), cx));
            self.colour(cx);
        }
        if self.wrong.is_some() {
            self.set_wrong(None, cx);
        }
    }

    fn colour(&mut self, cx: &mut Context<Self>) {
        let language = chosen(&self.language, cx).unwrap_or_else(|| self.detected.to_string());
        self.code.update(cx, |c, cx| c.set_language(&language, cx));
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let draft = self.draft(cx);
        if draft.title.trim().is_empty() {
            self.set_wrong(Some(("title", msg!("snippets-titleNeeded"))), cx);
            return;
        }
        if draft.code.trim().is_empty() {
            self.set_wrong(Some(("code", msg!("snippets-codeNeeded"))), cx);
            return;
        }
        self.busy = true;
        cx.notify();
        let (snippets, id) = (self.snippets.clone(), self.id.clone());
        let task = cx.background_spawn(async move { snippets.put(id.as_deref(), &draft) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(id) => {
                        this.done = true;
                        Toasts::success(msg!("snippets-saved"), ToastOptions::default(), cx);
                        cx.emit(FormEvent::Saved(id));
                    }
                    Err(e) => this.refused(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A field that is too long is told beside it.
    fn refused(&mut self, error: &AppError, cx: &mut Context<Self>) {
        let field = error.params().get("field").map(String::as_str);
        let wrong = match (error.code(), field) {
            (ErrorCode::InvalidArgument, Some("title")) => ("title", msg!("snippets-titleLong")),
            (ErrorCode::InvalidArgument, Some("description")) => {
                ("description", msg!("snippets-descriptionLong"))
            }
            (ErrorCode::InvalidArgument, Some("code")) => ("code", msg!("snippets-codeLong")),
            _ => {
                failed(error, cx);
                return;
            }
        };
        self.set_wrong(Some(wrong), cx);
    }

    fn open_tag_menu(&mut self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries: Vec<MenuEntry> = self
            .catalogue
            .tags
            .iter()
            .filter(|t| !self.tags.iter().any(|given| given.id == t.tag.id))
            .map(|t| {
                MenuItem::new(t.tag.id.clone(), Text::data(t.tag.name.clone()))
                    .icon(IconName::Tag)
                    .into()
            })
            .collect();
        if !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        entries.push(
            MenuItem::new("new", msg!("snippets-newTag"))
                .icon(IconName::Plus)
                .into(),
        );
        self.tag_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_below(keyboard, window, cx);
        });
    }

    fn on_tag_menu(
        &mut self,
        _: &Entity<Menu>,
        chosen: &MenuChosen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if chosen.0 != "new" {
            self.tags
                .extend(tags_of(&[chosen.0.to_string()], &self.catalogue));
            cx.notify();
            return;
        }
        let spec = NameSpec {
            title: msg!("snippets-newTag"),
            description: None,
            label: msg!("snippets-tagName"),
            confirm: msg!("snippets-add"),
            max: MAX_TAG_NAME,
            note: None,
            option: None,
            check: None,
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, named: &Named, cx| {
            this.naming = None;
            if let Some(name) = named.0.clone() {
                this.create_tag(name, cx);
            }
            cx.notify();
        });
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn create_tag(&mut self, name: String, cx: &mut Context<Self>) {
        let (snippets, wanted) = (self.snippets.clone(), name.clone());
        let task = cx.background_spawn(async move { snippets.create_tag(&wanted) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(id) if this.tags.iter().any(|t| t.id == id) => {}
                Ok(id) => {
                    let known = this.catalogue.tags.iter().find(|t| t.tag.id == id);
                    let tag = SnippetTag {
                        name: known.map_or(name, |t| t.tag.name.clone()),
                        color: known.map_or_default(|t| t.tag.color.clone()),
                        id,
                    };
                    this.tags.push(tag);
                    cx.notify();
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }

    fn tag_line(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips: Vec<_> = self
            .tags
            .iter()
            .map(|tag| {
                let id = tag.id.clone();
                Tag::new(
                    SharedString::from(format!("snippet-tag-{id}")),
                    Text::data(tag.name.clone()),
                )
                .color(Rgb::parse(&tag.color))
                .on_remove(cx.listener(move |this, _, _, cx| {
                    this.tags.retain(|t| t.id != id);
                    cx.notify();
                }))
            })
            .collect();
        div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .children(chips)
            .child(
                div()
                    .child(
                        Button::new("snippet-add-tag", msg!("snippets-addTag"))
                            .size(ButtonSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::Plus)
                            .on_click(cx.listener(|this, e: &gpui::ClickEvent, window, cx| {
                                this.open_tag_menu(e.is_keyboard(), window, cx);
                            })),
                    )
                    .child(self.tag_menu.clone()),
            )
    }
}

impl Render for SnippetForm {
    #[allow(clippy::too_many_lines, reason = "one form, from top to bottom")]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let p = theme.palette;
        let wrong = |field: &str| -> Option<Text> {
            let (at, why) = self.wrong.as_ref()?;
            (*at == field).then(|| why.clone().into())
        };
        let heading = if self.id.is_some() {
            msg!("snippets-edit")
        } else {
            msg!("snippets-new")
        };
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(44.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(t(&heading, cx)),
            )
            .child(
                Button::new("snippet-cancel", msg!("ui-confirm-cancel"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(FormEvent::Cancelled))),
            )
            .child(
                Button::new("snippet-save", msg!("snippets-save"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Primary)
                    .loading(self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            );
        let selects = div().flex().flex_none().flex_wrap().gap(px(12.0)).children(
            [
                (msg!("snippets-language"), self.language.clone()),
                (msg!("snippets-category"), self.category.clone()),
                (msg!("snippets-project"), self.project.clone()),
            ]
            .map(|(label, select)| div().flex_1().min_w(px(150.0)).child(Field::new(label, select))),
        );
        let bad_code = wrong("code");
        let editor = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(200.0))
            .gap(px(4.0))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(if bad_code.is_some() { p.danger } else { p.border })
                    .bg(p.bg_subtle)
                    .child(self.code.clone()),
            )
            .children(bad_code.map(|why| {
                div()
                    .flex_none()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.danger)
                    .child(nexora_ui::i18n::text(&why, cx))
            }));
        let fields = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(12.0))
            .p(px(16.0))
            .child(
                div()
                    .flex_none()
                    .child(Field::new(msg!("snippets-title"), self.title.clone()).error(wrong("title"))),
            )
            .child(selects)
            .child(self.tag_line(cx))
            .child(
                div().flex_none().child(
                    Field::new(msg!("snippets-description"), self.description.clone())
                        .error(wrong("description")),
                ),
            )
            .child(editor);
        div()
            .id("snippet-form")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(head)
            .child(fields)
            .children(self.naming.as_ref().map(|(d, _)| d.clone()))
    }
}
