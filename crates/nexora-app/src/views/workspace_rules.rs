//! The dialog that sets the rules of a workspace: tags, languages, GitHub
//! owners and folders, comma separated. A project that meets one of them
//! belongs to the workspace while it does.

use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled, Window,
    div,
};
use nexora_i18n::{Text, msg};
use nexora_projects::TagInfo;
use nexora_ui::scale::px;
use nexora_widgets::dialog::{self, Dialog, DialogSize};
use nexora_widgets::field::Field;
use nexora_widgets::input::TextField;
use nexora_widgets::{Button, ButtonVariant};
use nexora_workspaces::Rules;

/// The rules typed; `None` when cancelled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RulesChosen(pub Option<Rules>);

/// Asks for the rules of a workspace.
pub struct RulesDialog {
    tags: Vec<TagInfo>,
    fields: [Entity<TextField>; 4],
    answered: bool,
}

impl std::fmt::Debug for RulesDialog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RulesDialog").finish_non_exhaustive()
    }
}

impl EventEmitter<RulesChosen> for RulesDialog {}

/// The words of a comma separated list, trimmed, empty ones dropped.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

impl RulesDialog {
    /// Opens the dialog on `rules`; tags are typed by name.
    pub fn new(rules: &Rules, tags: Vec<TagInfo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tag_names: Vec<String> = rules
            .tags
            .iter()
            .filter_map(|id| tags.iter().find(|t| &t.tag.id == id).map(|t| t.tag.name.clone()))
            .collect();
        let values = [
            tag_names.join(", "),
            rules.languages.join(", "),
            rules.owners.join(", "),
            rules.folders.join(", "),
        ];
        let labels = [
            (
                msg!("shell-workspace-rulesTags"),
                msg!("shell-workspace-rulesTagsHint"),
            ),
            (
                msg!("shell-workspace-rulesLanguages"),
                msg!("shell-workspace-rulesLanguagesHint"),
            ),
            (
                msg!("shell-workspace-rulesOwners"),
                msg!("shell-workspace-rulesOwnersHint"),
            ),
            (
                msg!("shell-workspace-rulesFolders"),
                msg!("shell-workspace-rulesFoldersHint"),
            ),
        ];
        let fields = std::array::from_fn(|i| {
            let (label, hint) = labels[i].clone();
            let value = values[i].clone();
            cx.new(|cx| {
                let mut f = TextField::new(label, hint, window, cx);
                f.set_text(&value, window, cx);
                f
            })
        });
        let mut handles: Vec<_> = fields
            .iter()
            .map(|f: &Entity<TextField>| f.focus_handle(cx))
            .collect();
        handles.push(cx.focus_handle());
        let first = handles[0].clone();
        dialog::open(handles, window, cx);
        window.focus(&first, cx);
        Self {
            tags,
            fields,
            answered: false,
        }
    }

    fn answer(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        dialog::close(window, cx);
        let rules = save.then(|| {
            let text = |i: usize| self.fields[i].read(cx).text(cx).to_string();
            let tags = words(&text(0))
                .iter()
                .filter_map(|name| {
                    self.tags
                        .iter()
                        .find(|t| t.tag.name.eq_ignore_ascii_case(name))
                        .map(|t| t.tag.id.clone())
                })
                .collect();
            Rules {
                tags,
                languages: words(&text(1)).into_iter().map(|l| l.to_lowercase()).collect(),
                owners: words(&text(2)),
                folders: words(&text(3)),
            }
        });
        cx.emit(RulesChosen(rules));
    }
}

impl Render for RulesDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels = [
            msg!("shell-workspace-rulesTags"),
            msg!("shell-workspace-rulesLanguages"),
            msg!("shell-workspace-rulesOwners"),
            msg!("shell-workspace-rulesFolders"),
        ];
        let footer = div()
            .flex()
            .gap(px(8.0))
            .child(
                Button::new("rules-cancel", msg!("ui-confirm-cancel"))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(false, window, cx))),
            )
            .child(
                Button::new("rules-save", msg!("shell-workspace-save"))
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.answer(true, window, cx))),
            );
        let known: Vec<String> = self.tags.iter().map(|t| t.tag.name.clone()).collect();
        let tags_help: Text = if known.is_empty() {
            msg!("shell-workspace-rulesNoTags").into()
        } else {
            msg!("shell-workspace-rulesKnownTags", tags = known.join(", ")).into()
        };
        Dialog::new(msg!("shell-workspace-rulesTitle"))
            .size(DialogSize::Md)
            .description(msg!("shell-workspace-rulesDescription"))
            .body(
                div().flex().flex_col().gap(px(12.0)).children(
                    self.fields
                        .iter()
                        .zip(labels)
                        .enumerate()
                        .map(|(i, (field, label))| {
                            let f = Field::new(label, field.clone());
                            if i == 0 {
                                f.description(tags_help.clone())
                            } else {
                                f
                            }
                        }),
                ),
            )
            .footer(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn lists_are_split_on_commas() {
        assert_eq!(words(" rust, Go ,, "), ["rust", "Go"]);
        assert_eq!(words("  "), Vec::<String>::new());
    }
}
