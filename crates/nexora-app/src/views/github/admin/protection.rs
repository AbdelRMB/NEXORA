//! How the branches of a repository are protected: its rulesets, created
//! and changed in a form, and the older protection of a branch.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_core::AppError;
use nexora_github::{Branches, MAX_APPROVALS, ProtectedBranch, Rule, Ruleset, RulesetDraft};
use nexora_i18n::{Msg, Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl, Switch};
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{Badge, Tone};
use nexora_widgets::field::Field;
use nexora_widgets::input::{NumberChanged, NumberInput, TextField};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::super::section::{Section, State, group, line, notice, read_only};
use crate::github::{GitHubService, ProtectionChange, RepoProtection};

/// The protections of a branch itself, then those of its pull requests.
const PLAIN: [Rule; 4] = [Rule::Deletion, Rule::ForcePush, Rule::Linear, Rule::Signatures];
const REVIEWS: [Rule; 3] = [Rule::StaleReviews, Rule::CodeOwners, Rule::Threads];

const fn rule_label(rule: Rule) -> Msg {
    match rule {
        Rule::Deletion => msg!("github-rule-deletion"),
        Rule::ForcePush => msg!("github-rule-forcePush"),
        Rule::Linear => msg!("github-rule-linear"),
        Rule::Signatures => msg!("github-rule-signatures"),
        Rule::PullRequest => msg!("github-rule-pullRequest"),
        Rule::StaleReviews => msg!("github-rule-staleReviews"),
        Rule::CodeOwners => msg!("github-rule-codeOwners"),
        Rule::Threads => msg!("github-rule-threads"),
        Rule::Checks => msg!("github-rule-checks"),
        Rule::UpToDate => msg!("github-rule-upToDate"),
    }
}

/// The ruleset being written.
struct Form {
    /// The one changed; none for a new one.
    ruleset: Option<Ruleset>,
    draft: RulesetDraft,
}

/// The protection of the branches.
pub(super) struct Protection {
    state: State<RepoProtection>,
    form: Option<Form>,
    name: Entity<TextField>,
    branches: Entity<TextField>,
    checks: Entity<TextField>,
    approvals: Entity<NumberInput>,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for Protection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Protection").finish_non_exhaustive()
    }
}

impl Section for Protection {
    type Data = RepoProtection;
    type Change = ProtectionChange;
    type Query = ();

    fn state(&self) -> &State<RepoProtection> {
        &self.state
    }

    fn state_mut(&mut self) -> &mut State<RepoProtection> {
        &mut self.state
    }

    fn read(github: &GitHubService, project: &str, (): &()) -> Result<RepoProtection, AppError> {
        github.repo_protection(project)
    }

    fn apply(github: &GitHubService, project: &str, change: ProtectionChange) -> Result<(), AppError> {
        github.change_protection(project, &change)
    }

    fn done(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.form = None;
    }
}

/// The names written, separated by commas or spaces.
fn names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in text.split([',', ' ']).map(str::trim).filter(|n| !n.is_empty()) {
        if !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// The checks written, separated by commas: their names have spaces.
fn check_names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in text.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

impl Protection {
    pub(super) fn new(
        github: GitHubService,
        project: String,
        home: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |label: Msg, hint: Text, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextField::new(label, hint, window, cx))
        };
        let name = field(msg!("github-protection-name"), Text::data(""), window, cx);
        let branches = field(
            msg!("github-protection-names"),
            Text::data("main, release/*"),
            window,
            cx,
        );
        let checks = field(
            msg!("github-protection-checks"),
            Text::data("build, test (windows)"),
            window,
            cx,
        );
        let approvals = cx.new(|cx| {
            NumberInput::new(msg!("github-protection-approvals"), Some(1.0), window, cx)
                .range(0.0, f64::from(MAX_APPROVALS))
        });
        let mut subscriptions: Vec<Subscription> = [&name, &branches, &checks]
            .map(|f| cx.subscribe(f, |_: &mut Self, _, _: &Changed, cx| cx.notify()))
            .into();
        subscriptions.push(cx.subscribe(&approvals, |_: &mut Self, _, _: &NumberChanged, cx| cx.notify()));
        let mut this = Self {
            state: State::new(github, project, home),
            form: None,
            name,
            branches,
            checks,
            approvals,
            _subscriptions: subscriptions,
        };
        this.load(window, cx);
        this
    }

    /// Opens the form, on a ruleset or for a new one.
    fn open(&mut self, ruleset: Option<Ruleset>, window: &mut Window, cx: &mut Context<Self>) {
        let draft = ruleset.as_ref().map_or_else(
            || RulesetDraft {
                active: true,
                rules: vec![Rule::Deletion, Rule::ForcePush],
                approvals: 1,
                ..RulesetDraft::default()
            },
            |r| r.draft.clone(),
        );
        let branches = match &draft.branches {
            Branches::Named(names) => names.join(", "),
            _ => String::new(),
        };
        for (field, text) in [
            (&self.name, draft.name.clone()),
            (&self.branches, branches),
            (&self.checks, draft.checks.join(", ")),
        ] {
            field.update(cx, |f, cx| f.load_text(&text, window, cx));
        }
        self.approvals.update(cx, |n, cx| {
            n.set_value(Some(f64::from(draft.approvals)), window, cx);
        });
        self.form = Some(Form { ruleset, draft });
        self.state.error = None;
        window.focus(&self.name.focus_handle(cx), cx);
        cx.notify();
    }

    /// The ruleset as it is in the form.
    fn typed(&self, form: &Form, cx: &Context<Self>) -> RulesetDraft {
        let mut draft = form.draft.clone();
        draft.name = self.name.read(cx).text(cx).trim().to_string();
        if matches!(draft.branches, Branches::Named(_)) {
            draft.branches = Branches::Named(names(self.branches.read(cx).text(cx)));
        }
        draft.checks = check_names(self.checks.read(cx).text(cx));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "kept between 0 and 10"
        )]
        if let Some(n) = self.approvals.read(cx).value() {
            draft.approvals = n.clamp(0.0, f64::from(MAX_APPROVALS)) as u8;
        }
        draft
    }

    fn rule(&self, form: &Form, rule: Rule, cx: &mut Context<Self>) -> Switch {
        let this = cx.entity().downgrade();
        Switch::new(
            ("github-protection-rule", rule as usize),
            rule_label(rule),
            form.draft.has(rule),
        )
        .disabled(self.state.busy)
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.form {
                    form.draft.set(rule, on);
                    cx.notify();
                }
            });
        })
    }

    fn which(form: &Form, cx: &mut Context<Self>) -> SegmentedControl {
        let now = match form.draft.branches {
            Branches::Default => "default",
            Branches::All => "all",
            Branches::Named(_) => "named",
        };
        let this = cx.entity().downgrade();
        SegmentedControl::new(
            "github-protection-which",
            msg!("github-protection-branches"),
            vec![
                Choice::new("default", msg!("github-protection-default")),
                Choice::new("all", msg!("github-protection-all")),
                Choice::new("named", msg!("github-protection-named")),
            ],
            now,
        )
        .on_change(move |value, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.form {
                    form.draft.branches = match value.as_ref() {
                        "all" => Branches::All,
                        "named" => Branches::Named(Vec::new()),
                        _ => Branches::Default,
                    };
                    cx.notify();
                }
            });
        })
    }

    fn active(form: &Form, cx: &mut Context<Self>) -> Switch {
        let this = cx.entity().downgrade();
        Switch::new(
            "github-protection-active",
            msg!("github-protection-active"),
            form.draft.active,
        )
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(form) = &mut this.form {
                    form.draft.active = on;
                    cx.notify();
                }
            });
        })
    }

    /// Leaves the form, or sends it.
    fn buttons(
        &self,
        ruleset: Option<Ruleset>,
        typed: RulesetDraft,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .justify_end()
            .gap(px(8.0))
            .child(
                Button::new("github-protection-back", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.state.home, cx);
                        this.form = None;
                        this.state.error = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("github-protection-save", msg!("github-protection-save"))
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Sm)
                    .loading(self.state.busy)
                    .disabled(self.state.busy || !ready)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let done = msg!("github-protection-saved", name = typed.name.clone());
                        let change = ProtectionChange::Save(ruleset.clone().map(Box::new), typed.clone());
                        this.send(change, done, window, cx);
                    })),
            )
    }

    fn form(&self, form: &Form, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let typed = self.typed(form, cx);
        let refused = typed
            .validate()
            .err()
            .and_then(|e| e.params().get("field").cloned());
        let wrong = |field: &str, m: Msg| -> Option<Text> {
            // What is still empty is not wrong yet.
            let empty = match field {
                "name" => typed.name.is_empty(),
                "checks" => typed.checks.is_empty(),
                _ => typed.branches == Branches::Named(Vec::new()),
            };
            (refused.as_deref() == Some(field) && !empty).then(|| m.into())
        };
        let (named, others) = (
            matches!(form.draft.branches, Branches::Named(_)),
            form.ruleset.as_ref().map_or(0, |r| r.others),
        );
        let column = || div().flex().flex_col().gap(px(10.0));
        let below = || {
            column()
                .pl(px(16.0))
                .border_l_2()
                .border_color(theme.palette.border)
        };
        let ready = refused.is_none();
        let buttons = self.buttons(form.ruleset.clone(), typed.clone(), ready, cx);
        column()
            .gap(px(14.0))
            .child(
                Field::new(msg!("github-protection-name"), self.name.clone())
                    .error(wrong("name", msg!("github-protection-badName"))),
            )
            .child(Self::active(form, cx))
            .child(Field::new(
                msg!("github-protection-branches"),
                Self::which(form, cx),
            ))
            .when(named, |d| {
                d.child(
                    Field::new(msg!("github-protection-names"), self.branches.clone())
                        .description(msg!("github-protection-namedHint"))
                        .error(wrong("branches", msg!("github-protection-badBranches"))),
                )
            })
            .child(column().children(PLAIN.map(|r| self.rule(form, r, cx))))
            .child(self.rule(form, Rule::PullRequest, cx))
            .when(form.draft.has(Rule::PullRequest), |d| {
                d.child(
                    below()
                        .child(Field::new(
                            msg!("github-protection-approvals"),
                            div().w(px(120.0)).child(self.approvals.clone()),
                        ))
                        .children(REVIEWS.map(|r| self.rule(form, r, cx))),
                )
            })
            .child(self.rule(form, Rule::Checks, cx))
            .when(form.draft.has(Rule::Checks), |d| {
                d.child(
                    below()
                        .child(
                            Field::new(msg!("github-protection-checks"), self.checks.clone())
                                .description(msg!("github-protection-checksHint"))
                                .error(wrong("checks", msg!("github-protection-badChecks"))),
                        )
                        .child(self.rule(form, Rule::UpToDate, cx)),
                )
            })
            .when(others > 0, |d| {
                d.child(notice(
                    &msg!("github-protection-others", count = others),
                    theme,
                    cx,
                ))
            })
            .child(buttons)
            .into_any_element()
    }

    fn ruleset(
        &self,
        i: usize,
        r: &Ruleset,
        admin: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let about = describe(&r.draft.rules, r.draft.approvals, r.others, cx);
        let editable = admin && !r.inherited;
        let (id, name) = (r.id, r.draft.name.clone());
        let opened = r.clone();
        line(r.draft.name.clone(), Some(about.into_any_element()), theme)
            .when(r.inherited, |d| {
                d.child(Badge::new(msg!("github-protection-inherited")))
            })
            .when(!r.of_branches, |d| {
                d.child(Badge::new(msg!("github-protection-notBranches")))
            })
            .child(if r.draft.active {
                Badge::new(msg!("github-protection-on")).tone(Tone::Success)
            } else {
                Badge::new(msg!("github-protection-off"))
            })
            .when(editable && r.of_branches, |d| {
                d.child(
                    IconButton::new(
                        ("github-protection-edit", i),
                        IconName::Pencil,
                        msg!("github-protection-edit", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(Some(opened.clone()), window, cx);
                    })),
                )
            })
            .when(editable, |d| {
                d.child(
                    IconButton::new(
                        ("github-protection-delete", i),
                        IconName::Trash2,
                        msg!("github-protection-delete", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut spec = Confirmation::new(
                            msg!("github-protection-deleteTitle", name = name.clone()),
                            msg!("github-protection-deleteAction"),
                        );
                        spec.consequences = vec![msg!("github-protection-deleteWhat").into()];
                        let done = msg!("github-protection-deleted", name = name.clone());
                        this.ask(spec, ProtectionChange::Delete(id), done, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn branch(
        &self,
        i: usize,
        b: &ProtectedBranch,
        admin: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let about = describe(&b.rules, b.approvals, 0, cx);
        let name = b.name.clone();
        line(b.name.clone(), Some(about.into_any_element()), theme)
            .when(admin, |d| {
                d.child(
                    IconButton::new(
                        ("github-protection-unprotect", i),
                        IconName::Trash2,
                        msg!("github-protection-unprotect", name = name.clone()),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .disabled(self.state.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let mut spec = Confirmation::new(
                            msg!("github-protection-unprotectTitle", name = name.clone()),
                            msg!("github-protection-deleteAction"),
                        );
                        spec.consequences = vec![msg!("github-protection-deleteWhat").into()];
                        let done = msg!("github-protection-unprotected", name = name.clone());
                        this.ask(spec, ProtectionChange::Unprotect(name.clone()), done, window, cx);
                    })),
                )
            })
            .into_any_element()
    }

    fn list(&self, data: &RepoProtection, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let rulesets: Vec<AnyElement> = data
            .rulesets
            .iter()
            .enumerate()
            .map(|(i, r)| self.ruleset(i, r, data.admin, theme, cx))
            .collect();
        let branches: Vec<AnyElement> = data
            .branches
            .iter()
            .enumerate()
            .map(|(i, b)| self.branch(i, b, data.admin, theme, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .children((!data.admin).then(|| read_only(theme, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(text_px(text::SM.size))
                            .text_color(theme.palette.text_muted)
                            .child(t(&msg!("github-protection-hint"), cx)),
                    )
                    .when(data.admin, |d| {
                        d.child(
                            Button::new("github-protection-new", msg!("github-protection-new"))
                                .icon(IconName::Plus)
                                .size(ButtonSize::Sm)
                                .on_click(cx.listener(|this, _, window, cx| this.open(None, window, cx))),
                        )
                    }),
            )
            .child(group(
                &msg!("github-protection-rulesets"),
                &msg!("github-protection-noRuleset"),
                rulesets,
                theme,
                cx,
            ))
            .when(!branches.is_empty(), |d| {
                d.child(group(
                    &msg!("github-protection-older"),
                    &msg!("github-protection-noRuleset"),
                    branches,
                    theme,
                    cx,
                ))
            })
            .into_any_element()
    }
}

/// What a ruleset or a protected branch asks, in a few words.
fn describe(rules: &[Rule], approvals: u8, others: usize, cx: &gpui::App) -> String {
    let mut out: Vec<String> = Vec::new();
    for rule in rules.iter().filter(|r| r.parent().is_none()) {
        out.push(if *rule == Rule::PullRequest && approvals > 0 {
            t(&msg!("github-rule-approvals", count = approvals), cx).to_string()
        } else {
            t(&rule_label(*rule), cx).to_string()
        });
    }
    if others > 0 {
        out.push(t(&msg!("github-protection-more", count = others), cx).to_string());
    }
    if out.is_empty() {
        out.push(t(&msg!("github-protection-nothing"), cx).to_string());
    }
    out.join(" · ")
}

impl Render for Protection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let content = match (&self.form, self.state.ready()) {
            (Some(form), _) => Some(self.form(form, &theme, cx)),
            (None, Some(data)) => Some(self.list(&data.clone(), &theme, cx)),
            _ => None,
        };
        // Each starts at its top.
        let id = if self.form.is_some() {
            "github-admin-ruleset"
        } else {
            "github-admin-protection"
        };
        self.frame(id, content, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_split() {
        assert_eq!(names("main, release/*  main"), ["main", "release/*"]);
        assert_eq!(
            check_names("build, test (windows), "),
            ["build", "test (windows)"]
        );
    }
}
