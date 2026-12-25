//! The account connected: its profile and status, its email addresses,
//! its keys, and the links to what only the site can change.

use gpui::{
    AnyElement, AppContext, Context, Div, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::{AppError, ErrorCode};
use nexora_github::{
    ACCOUNT_CHANGED, DeployKey, Email, GpgKey, KeyUse, ProfileDraft, Status, valid_email, valid_gpg_key,
    valid_public_key,
};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, radius, text};
use nexora_widgets::choice::Switch;
use nexora_widgets::code_editor::CodeEditor;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, EmptyState, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::conversation::Loading;
use super::section::{Section, State, error_line, group, line, notice};
use crate::github::{AccountChange, AccountPage, GitHubService};

/// Widest the page gets: its lines stay readable.
const WIDTH: f32 = 820.0;

/// What is being written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Profile,
    /// The status, and whether the account is busy.
    Status(bool),
    Email,
    Key(KeyUse),
    Gpg,
}

/// The fields of the profile, in the order shown.
struct Fields {
    name: Entity<TextField>,
    bio: Entity<TextField>,
    company: Entity<TextField>,
    location: Entity<TextField>,
    site: Entity<TextField>,
}

/// The account page.
pub struct AccountView {
    /// The query counts the accounts connected: what was read for the one
    /// before is dropped.
    state: State<AccountPage, u64>,
    form: Option<Form>,
    profile: Fields,
    status: Entity<TextField>,
    email: Entity<TextField>,
    /// The name of a key, and its text.
    title: Entity<TextField>,
    key: Entity<TextField>,
    gpg: Entity<CodeEditor>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for AccountView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountView").finish_non_exhaustive()
    }
}

impl Section for AccountView {
    type Data = AccountPage;
    type Change = AccountChange;
    type Query = u64;

    fn state(&self) -> &State<AccountPage, u64> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<AccountPage, u64> {
        &mut self.state
    }

    fn read(github: &GitHubService, _: &str, _: &u64) -> Result<AccountPage, AppError> {
        github.account_page()
    }

    fn apply(github: &GitHubService, _: &str, change: AccountChange) -> Result<(), AppError> {
        github.change_account(&change)
    }

    fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
    }
}

impl AccountView {
    /// The page, read when first shown.
    pub fn new(github: GitHubService, window: &mut Window, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.state.query += 1;
            this.state.data = Loading::Idle;
            this.state.confirm = None;
            this.state.error = None;
            this.form = None;
            cx.notify();
        });
        let field = |label: Msg, hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, Text::data(hint), window, cx))
        };
        let profile = Fields {
            name: field(msg!("github-account-name"), "", window, cx),
            bio: field(msg!("github-account-bio"), "", window, cx),
            company: field(msg!("github-account-company"), "", window, cx),
            location: field(msg!("github-account-location"), "", window, cx),
            site: field(msg!("github-account-site"), "https://", window, cx),
        };
        let status = field(msg!("github-account-status"), "", window, cx);
        let email = field(msg!("github-account-email"), "", window, cx);
        let title = field(msg!("github-key-title"), "", window, cx);
        let key = field(msg!("github-key-key"), "ssh-ed25519 AAAA…", window, cx);
        let gpg = cx.new(|cx| {
            CodeEditor::new(
                msg!("github-account-gpgKey"),
                msg!("github-account-gpgHint"),
                "",
                window,
                cx,
            )
        });
        let mut subscriptions: Vec<Subscription> = [
            &profile.name,
            &profile.bio,
            &profile.company,
            &profile.location,
            &profile.site,
            &status,
            &email,
            &title,
            &key,
        ]
        .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
        .into();
        subscriptions.push(cx.subscribe(&gpg, |_: &mut Self, _, _: &Changed, cx| cx.notify()));
        let home: FocusHandle = cx.focus_handle();
        Self {
            state: State::new(github, String::new(), home),
            form: None,
            profile,
            status,
            email,
            title,
            key,
            gpg,
            _subscriptions: subscriptions,
        }
    }

    /// Closes the form.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form = None;
        self.state.error = None;
        for field in [&self.status, &self.email, &self.title, &self.key] {
            field.update(cx, |f, cx| f.load_text("", window, cx));
        }
        self.gpg.update(cx, |c, cx| c.load_text("", cx));
        window.focus(&self.state.home, cx);
        cx.notify();
    }

    fn open(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let Some(page) = self.state.ready() else { return };
        let first = self.typed(form).clone();
        if form == Form::Profile {
            let about = page.profile.about.clone();
            let f = &self.profile;
            for (field, text) in [
                (&f.name, about.name),
                (&f.bio, about.bio),
                (&f.company, about.company),
                (&f.location, about.location),
                (&f.site, about.site),
            ] {
                field.update(cx, |f, cx| f.load_text(&text, window, cx));
            }
        } else if matches!(form, Form::Status(_)) {
            let message = page.status.as_ref().map_or_default(|s| s.message.clone());
            self.status.update(cx, |f, cx| f.load_text(&message, window, cx));
        }
        self.form = Some(form);
        window.focus(&first.focus_handle(cx), cx);
    }

    /// The first field of a form.
    const fn typed(&self, form: Form) -> &Entity<TextField> {
        match form {
            Form::Profile => &self.profile.name,
            Form::Status(_) => &self.status,
            Form::Email => &self.email,
            Form::Key(_) | Form::Gpg => &self.title,
        }
    }

    /// What the form sends, once it is complete, and what is then said.
    fn change(&self, form: Form, cx: &gpui::App) -> Option<(AccountChange, Msg)> {
        let read = |f: &Entity<TextField>| f.read(cx).text(cx).trim().to_string();
        let text = read(self.typed(form));
        match form {
            Form::Profile => {
                let f = &self.profile;
                let draft = ProfileDraft {
                    name: read(&f.name),
                    bio: read(&f.bio),
                    company: read(&f.company),
                    location: read(&f.location),
                    site: read(&f.site),
                };
                draft
                    .validate()
                    .is_ok()
                    .then(|| (AccountChange::Profile(draft), msg!("github-account-profileSaved")))
            }
            Form::Status(busy) => {
                let was = self.state.ready().and_then(|p| p.status.clone());
                // The picture goes away with the words it illustrates.
                let emoji = if text.is_empty() {
                    String::new()
                } else {
                    was.map_or_default(|s| s.emoji)
                };
                let status = Status {
                    message: text,
                    emoji,
                    busy,
                };
                Some((AccountChange::Status(status), msg!("github-account-statusSaved")))
            }
            Form::Email => valid_email(&text).then(|| {
                let done = msg!("github-account-emailAdded", email = text.clone());
                (AccountChange::AddEmail(text), done)
            }),
            Form::Key(of) => {
                let key = read(&self.key);
                (valid_public_key(&key) && !text.is_empty()).then(|| {
                    let done = msg!("github-key-added", name = text.clone());
                    (AccountChange::AddKey(of, text, key), done)
                })
            }
            Form::Gpg => {
                let key = self.gpg.read(cx).text(cx).trim().to_string();
                (valid_gpg_key(&key) && !text.is_empty()).then(|| {
                    let done = msg!("github-key-added", name = text.clone());
                    (AccountChange::AddGpg(text, key), done)
                })
            }
        }
    }

    fn fields(&self, form: Form, theme: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let text = |label: Msg| Field::new(label, self.typed(form).clone());
        match form {
            Form::Profile => {
                let f = &self.profile;
                let long = f.bio.read(cx).text(cx).trim().chars().count() > 160;
                vec![
                    Field::new(msg!("github-account-name"), f.name.clone()).into_any_element(),
                    Field::new(msg!("github-account-bio"), f.bio.clone())
                        .description(msg!("github-account-bioHint"))
                        .error(long.then(|| msg!("github-account-bioLong").into()))
                        .into_any_element(),
                    Field::new(msg!("github-account-company"), f.company.clone()).into_any_element(),
                    Field::new(msg!("github-account-location"), f.location.clone()).into_any_element(),
                    Field::new(msg!("github-account-site"), f.site.clone()).into_any_element(),
                ]
            }
            Form::Status(busy) => {
                let this = cx.entity().downgrade();
                vec![
                    text(msg!("github-account-status"))
                        .description(msg!("github-account-statusHint"))
                        .into_any_element(),
                    Switch::new("github-account-busy", msg!("github-account-busy"), busy)
                        .description(msg!("github-account-busyHint"))
                        .on_change(move |on, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.form = Some(Form::Status(on));
                                cx.notify();
                            });
                        })
                        .into_any_element(),
                ]
            }
            Form::Email => vec![
                text(msg!("github-account-email"))
                    .description(msg!("github-account-emailHint"))
                    .into_any_element(),
            ],
            Form::Key(_) => {
                let key = self.key.read(cx).text(cx).trim().to_string();
                let wrong = !key.is_empty() && !valid_public_key(&key);
                vec![
                    text(msg!("github-key-title")).into_any_element(),
                    Field::new(msg!("github-key-key"), self.key.clone())
                        .description(msg!("github-key-hint"))
                        .error(wrong.then(|| msg!("github-key-bad").into()))
                        .into_any_element(),
                ]
            }
            Form::Gpg => {
                let key = self.gpg.read(cx).text(cx).trim().to_string();
                let wrong = !key.is_empty() && !valid_gpg_key(&key);
                let area = div()
                    .h(px(240.0))
                    .p(px(8.0))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(if wrong {
                        theme.palette.danger
                    } else {
                        theme.palette.border
                    })
                    .bg(theme.palette.bg_subtle)
                    .child(self.gpg.clone());
                vec![
                    text(msg!("github-key-title")).into_any_element(),
                    Field::new(msg!("github-account-gpgKey"), area)
                        .description(msg!("github-account-gpgHint"))
                        .error(wrong.then(|| msg!("github-account-gpgBad").into()))
                        .into_any_element(),
                ]
            }
        }
    }

    fn form(&self, form: Form, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (title, label) = match form {
            Form::Profile => (msg!("github-account-editProfile"), msg!("github-pulls-editSave")),
            Form::Status(_) => (msg!("github-account-editStatus"), msg!("github-pulls-editSave")),
            Form::Email => (msg!("github-account-addEmail"), msg!("github-account-add")),
            Form::Key(KeyUse::SignIn) => (msg!("github-account-addSsh"), msg!("github-account-add")),
            Form::Key(KeyUse::Signing) => (msg!("github-account-addSigning"), msg!("github-account-add")),
            Form::Gpg => (msg!("github-account-addGpg"), msg!("github-account-add")),
        };
        let change = self.change(form, cx);
        let busy = self.state.busy;
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(t(&title, cx)))
            .children(self.fields(form, theme, cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        Button::new("github-account-back", msg!("ui-confirm-cancel"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, window, cx| this.leave(window, cx))),
                    )
                    .child(
                        Button::new("github-account-save", label)
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Sm)
                            .loading(busy)
                            .disabled(busy || change.is_none())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some((change, done)) = change.clone() {
                                    this.send(change, done, window, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The button that deletes a line, once confirmed.
    fn remove(
        &self,
        id: (&'static str, usize),
        name: &str,
        what: Msg,
        change: AccountChange,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let name = name.to_string();
        IconButton::new(
            id,
            IconName::Trash2,
            msg!("github-key-delete", name = name.clone()),
        )
        .size(ButtonSize::Sm)
        .variant(ButtonVariant::Ghost)
        .disabled(self.state.busy)
        .on_click(cx.listener(move |this, _, window, cx| {
            let mut spec = Confirmation::new(
                msg!("github-key-deleteTitle", name = name.clone()),
                msg!("github-integration-deleteAction"),
            );
            spec.consequences = vec![what.clone().into()];
            let done = msg!("github-key-deleted", name = name.clone());
            this.ask(spec, change.clone(), done, window, cx);
        }))
    }

    fn email(&self, i: usize, e: &Email, can: bool, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        line(e.email.clone(), None, theme)
            .when(e.primary, |d| {
                d.child(Badge::new(msg!("github-account-primary")).tone(Tone::Accent))
            })
            .child(if e.verified {
                Badge::new(msg!("github-account-verified")).tone(Tone::Success)
            } else {
                Badge::new(msg!("github-account-unverified")).tone(Tone::Warning)
            })
            // GitHub keeps the main address.
            .when(can && !e.primary, |d| {
                let change = AccountChange::DeleteEmail(e.email.clone());
                let what = msg!("github-account-emailWhat");
                d.child(self.remove(("github-account-email", i), &e.email, what, change, cx))
            })
            .into_any_element()
    }

    fn ssh(&self, of: KeyUse, i: usize, k: &DeployKey, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (at, id, what) = match of {
            KeyUse::SignIn => (
                "github-account-ssh-at",
                "github-account-ssh",
                msg!("github-account-sshWhat"),
            ),
            KeyUse::Signing => (
                "github-account-signing-at",
                "github-account-signing",
                msg!("github-account-signingWhat"),
            ),
        };
        let about = RelativeTime::new((at, i), k.at).into_any_element();
        line(k.title.clone(), Some(about), theme)
            .child(self.remove((id, i), &k.title, what, AccountChange::DeleteKey(of, k.id), cx))
            .into_any_element()
    }

    fn gpg_line(&self, i: usize, k: &GpgKey, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let name = if k.name.is_empty() { &k.key_id } else { &k.name };
        let mut about = vec![k.key_id.clone()];
        about.extend(k.emails.iter().cloned());
        let about = div().truncate().child(about.join(" · ")).into_any_element();
        let expired = k
            .expires
            .is_some_and(|at| at < nexora_core::clock::unix_millis(std::time::SystemTime::now()));
        let what = msg!("github-account-signingWhat");
        line(name.clone(), Some(about), theme)
            .when(expired, |d| {
                d.child(Badge::new(msg!("github-account-expired")).tone(Tone::Danger))
            })
            .child(self.remove(
                ("github-account-gpg", i),
                name,
                what,
                AccountChange::DeleteGpg(k.id),
                cx,
            ))
            .into_any_element()
    }

    /// A list and the button that adds to it, or the permission missing.
    fn part(
        &self,
        titles: (Msg, Msg),
        lines: Option<Vec<AnyElement>>,
        scope: &'static str,
        add: Option<(&'static str, Msg, Form)>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (title, empty) = titles;
        let Some(lines) = lines else {
            return div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .text_color(theme.palette.text_muted)
                        .child(t(&title, cx)),
                )
                .child(notice(&msg!("github-account-scope", scope = scope), theme, cx));
        };
        group(&title, &empty, lines, theme, cx).children(add.map(|(id, label, form)| {
            div().flex().child(
                Button::new(id, label)
                    .icon(IconName::Plus)
                    .size(ButtonSize::Sm)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(move |this, _, window, cx| this.open(form, window, cx))),
            )
        }))
    }

    fn head(&self, page: &AccountPage, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let p = theme.palette;
        let profile = &page.profile;
        let about = &profile.about;
        let name = if about.name.is_empty() {
            &profile.login
        } else {
            &about.name
        };
        let small = |text: gpui::SharedString| {
            div()
                .text_size(text_px(text::SM.size))
                .text_color(p.text_muted)
                .child(text)
        };
        let facts: Vec<String> = [&about.company, &about.location, &about.site]
            .into_iter()
            .filter(|f| !f.is_empty())
            .cloned()
            .collect();
        let status = page.status.clone().unwrap_or_default();
        div()
            .flex()
            .items_start()
            .gap(px(12.0))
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
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(text_px(text::LG.size))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name.clone()),
                            )
                            .child(small(format!("@{}", profile.login).into()))
                            .when(status.busy, |d| {
                                d.child(Badge::new(msg!("github-account-busyNow")).tone(Tone::Warning))
                            }),
                    )
                    .when(!status.message.is_empty(), |d| {
                        d.child(small(status.message.clone().into()))
                    })
                    .when(!about.bio.is_empty(), |d| d.child(about.bio.clone()))
                    .when(!facts.is_empty(), |d| d.child(small(facts.join(" · ").into())))
                    .child(small(t(
                        &msg!(
                            "github-account-counts",
                            followers = profile.followers,
                            following = profile.following,
                            repos = profile.repos
                        ),
                        cx,
                    )))
                    .when(profile.since > 0, |d| {
                        d.child(small(t(
                            &msg!(
                                "github-account-since",
                                date = format::date(
                                    profile.since,
                                    nexora_platform::locale::utc_offset_minutes(),
                                    language(cx)
                                )
                            ),
                            cx,
                        )))
                    }),
            )
            .child(self.buttons(page, cx))
    }

    fn buttons(&self, page: &AccountPage, cx: &mut Context<Self>) -> Div {
        let url = page.profile.url.clone();
        let busy = page.status.as_ref().is_some_and(|s| s.busy);
        let edit = |id: &'static str, label: Msg, form: Form| {
            Button::new(id, label)
                .size(ButtonSize::Sm)
                .disabled(self.state.busy)
                .on_click(cx.listener(move |this, _, window, cx| this.open(form, window, cx)))
        };
        let small = |id: &'static str, icon: IconName, label: Msg| {
            IconButton::new(id, icon, label)
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
        };
        div()
            .flex()
            .flex_none()
            .gap(px(6.0))
            .when(page.can_edit, |d| {
                d.child(edit(
                    "github-account-status",
                    msg!("github-account-status"),
                    Form::Status(busy),
                ))
                .child(edit(
                    "github-account-edit",
                    msg!("github-account-editProfile"),
                    Form::Profile,
                ))
            })
            .child(
                small(
                    "github-account-open",
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .on_click(move |_, _, cx| super::external::open(&url, cx)),
            )
            .child(
                small(
                    "github-account-refresh",
                    IconName::RefreshCw,
                    msg!("github-pulls-refresh"),
                )
                .on_click(cx.listener(|this, _, window, cx| this.load(window, cx))),
            )
    }

    /// What the API does not give: each line opens the right page.
    fn elsewhere(theme: &Theme, cx: &gpui::App) -> Div {
        let lines = [
            (msg!("github-account-password"), "security"),
            (msg!("github-account-sessions"), "sessions"),
            (msg!("github-account-tokens"), "tokens"),
            (msg!("github-account-apps"), "applications"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (label, page))| {
            line(t(&label, cx), None, theme)
                .child(
                    IconButton::new(("github-account-site", i), IconName::ExternalLink, label)
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| {
                            super::external::open(
                                &nexora_core::github_host::current().page(&format!("settings/{page}")),
                                cx,
                            );
                        }),
                )
                .into_any_element()
        })
        .collect();
        group(
            &msg!("github-account-elsewhere"),
            &msg!("github-account-elsewhere"),
            lines,
            theme,
            cx,
        )
    }

    fn page(&self, page: &AccountPage, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let can = page.can_edit;
        let emails = page.emails.as_ref().map(|list| {
            let list = list.iter().enumerate();
            list.map(|(i, e)| self.email(i, e, can, theme, cx)).collect()
        });
        let mut keys = |of: KeyUse, list: Option<&Vec<DeployKey>>| {
            list.map(|list| {
                let list = list.iter().enumerate();
                list.map(|(i, k)| self.ssh(of, i, k, theme, cx)).collect()
            })
        };
        let sign_in = keys(KeyUse::SignIn, page.sign_in.as_ref());
        let signing = keys(KeyUse::Signing, page.signing.as_ref());
        let gpg = page.gpg.as_ref().map(|list| {
            let list = list.iter().enumerate();
            list.map(|(i, k)| self.gpg_line(i, k, theme, cx)).collect()
        });
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(self.head(page, theme, cx))
            .when(!can, |d| {
                d.child(notice(
                    &msg!("github-account-readOnly", scope = "user"),
                    theme,
                    cx,
                ))
            })
            .child(self.part(
                (msg!("github-account-emails"), msg!("github-account-noEmail")),
                emails,
                "user",
                can.then(|| {
                    (
                        "github-account-email-new",
                        msg!("github-account-addEmail"),
                        Form::Email,
                    )
                }),
                theme,
                cx,
            ))
            .child(self.part(
                (msg!("github-account-sshKeys"), msg!("github-account-noSsh")),
                sign_in,
                "admin:public_key",
                Some((
                    "github-account-ssh-new",
                    msg!("github-account-addSsh"),
                    Form::Key(KeyUse::SignIn),
                )),
                theme,
                cx,
            ))
            .child(self.part(
                (
                    msg!("github-account-signingKeys"),
                    msg!("github-account-noSigning"),
                ),
                signing,
                "admin:ssh_signing_key",
                Some((
                    "github-account-signing-new",
                    msg!("github-account-addSigning"),
                    Form::Key(KeyUse::Signing),
                )),
                theme,
                cx,
            ))
            .child(self.part(
                (msg!("github-account-gpgKeys"), msg!("github-account-noGpg")),
                gpg,
                "admin:gpg_key",
                Some(("github-account-gpg-new", msg!("github-account-addGpg"), Form::Gpg)),
                theme,
                cx,
            ))
            .child(Self::elsewhere(theme, cx))
            .into_any_element()
    }
}

impl Render for AccountView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.state.data, Loading::Idle) {
            self.load(window, cx);
        }
        let theme = cx.global::<Theme>().clone();
        let root = div().size_full().min_h_0().track_focus(&self.state.home);
        if let Loading::Failed(e) = &self.state.data
            && e.code() == ErrorCode::GitHubNotConnected
        {
            return root.flex().items_center().justify_center().child(
                EmptyState::new(IconName::KeyRound, msg!("github-inbox-connect"))
                    .description(msg!("github-account-connectHint")),
            );
        }
        let content = match (self.form, self.state.ready()) {
            (Some(form), Some(_)) => Some(self.form(form, &theme, cx)),
            (None, Some(page)) => Some(self.page(page, &theme, cx)),
            _ => None,
        };
        let content = content.map(|c| {
            div()
                .w_full()
                .max_w(px(WIDTH))
                .mx_auto()
                .p(px(20.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(c)
                .children(self.state.error.as_ref().map(|e| error_line(e, &theme, cx)))
                .into_any_element()
        });
        root.child(self.whole("github-account", content, cx))
    }
}
