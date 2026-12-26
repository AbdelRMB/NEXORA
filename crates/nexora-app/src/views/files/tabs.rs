//! The files open beside the tree, one tab each. A file chosen opens in a
//! preview tab, in italics, that the next one replaces; it stays once it is
//! changed or double-clicked. A tab with changes not saved shows a dot and
//! asks before it closes; all of them are saved at once.

use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, SharedString,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_i18n::{Msg, Text, msg};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::navigation::{TabBar, TabBarItem, TabMark};
use nexora_widgets::{ButtonSize, IconButton, IconName};

use super::FilesView;
use super::preview::FilePreview;
use super::state::icon_of;
use crate::views::git::model::split_path;

/// A file open.
pub(super) struct Tab {
    pub(super) preview: Entity<FilePreview>,
    /// Kept when another file is chosen.
    pub(super) pinned: bool,
    /// In the second pane.
    pub(super) second: bool,
    _subscriptions: Vec<Subscription>,
}

impl Tab {
    fn id(&self) -> SharedString {
        self.preview.entity_id().to_string().into()
    }
}

impl FilesView {
    /// The preview of the tab on screen.
    pub(super) fn active_preview(&self) -> Option<&Entity<FilePreview>> {
        self.tabs.get(self.active).map(|t| &t.preview)
    }

    /// The tab of `path`.
    pub(super) fn tab_of(&self, path: &str, cx: &gpui::App) -> Option<usize> {
        self.tabs.iter().position(|t| t.preview.read(cx).path() == path)
    }

    /// Opens `path` in its tab, or in the preview tab, or in a new one;
    /// `pin` keeps it; `at`: the line and the column of the cursor.
    pub(super) fn open(
        &mut self,
        path: &str,
        pin: bool,
        at: Option<(usize, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = if let Some(index) = self.tab_of(path, cx) {
            index
        } else if let Some(index) = self
            .tabs
            .iter()
            .position(|t| !t.pinned && t.second == self.side() && !t.preview.read(cx).is_modified(cx))
        {
            index
        } else {
            self.new_tab(window, cx)
        };
        self.tabs[index].pinned |= pin;
        self.tabs[index]
            .preview
            .update(cx, |p, cx| p.show_at(path, at, cx));
        self.focus_tab(index);
        self.shown = true;
        self.sync_preview(cx);
        self.persist_later(cx);
        cx.notify();
    }

    /// A new tab after the one on screen; its place.
    fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let (files, project, settings) = (self.files.clone(), self.project.clone(), self.settings.clone());
        let help = self.code_help.clone();
        let preview = cx.new(|cx| FilePreview::new(files, help, project, settings, window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&preview, window, Self::on_preview),
            // Changed: kept when another file is chosen.
            cx.observe(&preview, |this: &mut Self, preview, cx| {
                if preview.read(cx).is_modified(cx)
                    && let Some(tab) = this.tabs.iter_mut().find(|t| t.preview == preview)
                {
                    tab.pinned = true;
                }
                this.persist_later(cx);
                cx.notify();
            }),
        ];
        let index = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        let second = self.side();
        self.tabs.insert(
            index,
            Tab {
                preview,
                pinned: false,
                second,
                _subscriptions: subscriptions,
            },
        );
        index
    }

    /// Puts a tab on screen, its file selected in the tree.
    pub(super) fn activate(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let path = SharedString::from(tab.preview.read(cx).path().to_string());
        self.focus_tab(index);
        self.shown = true;
        self.tree.update(cx, |t, cx| t.set_selected(Some(path), cx));
        self.sync_preview(cx);
        self.persist_later(cx);
        cx.notify();
    }

    pub(super) fn index_of(&self, id: &SharedString) -> Option<usize> {
        self.tabs.iter().position(|t| t.id() == *id)
    }

    /// Closes a tab, after a confirmation when its changes are not saved.
    pub(super) fn ask_close(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if !tab.preview.read(cx).is_modified(cx) {
            self.close(index, cx);
            return;
        }
        let preview = tab.preview.clone();
        let name = split_path(preview.read(cx).path()).1.to_string();
        let mut spec = Confirmation::new(msg!("files-discardTitle", name = name), msg!("files-discard"));
        spec.description = Some(msg!("files-discardDescription").into());
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed
                    && let Some(index) = this.tabs.iter().position(|t| t.preview == preview)
                {
                    this.close(index, cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// Closes a tab without asking.
    pub(super) fn close(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tabs.len() {
            return;
        }
        let gone = self.tabs.remove(index);
        self.persist_later(cx);
        if self.tabs.is_empty() {
            self.active = 0;
            self.split = None;
            self.shown = false;
            self.tree.update(cx, |t, cx| t.set_selected(None, cx));
            cx.notify();
            return;
        }
        if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            // The next tab of its pane takes its place, else the one before.
            let len = self.tabs.len();
            self.active = (index..len)
                .chain((0..index).rev())
                .find(|i| self.tabs[*i].second == gone.second)
                .unwrap_or_else(|| index.min(len - 1));
        }
        self.activate(self.active, cx);
    }

    /// How many files open have changes not saved.
    pub(crate) fn unsaved(&self, cx: &gpui::App) -> usize {
        self.tabs
            .iter()
            .filter(|t| t.preview.read(cx).is_modified(cx))
            .count()
    }

    /// Writes every file open that has changes.
    pub(super) fn save_all(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if tab.preview.read(cx).is_modified(cx) {
                tab.preview.update(cx, FilePreview::save);
            }
        }
    }

    /// Ctrl+W closes the tab, Ctrl+Tab and Ctrl+Shift+Tab go through them,
    /// Ctrl+Shift+S saves them all, Ctrl+Shift+M shows the problems, Ctrl+\ sends the file to the other pane.
    pub(super) fn on_tab_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        if !m.control || m.alt || self.tabs.is_empty() {
            return;
        }
        // Those of the active pane.
        let side = self.side();
        let pane: Vec<usize> = (0..self.tabs.len())
            .filter(|i| self.tabs[*i].second == side)
            .collect();
        let at = pane.iter().position(|i| *i == self.active).unwrap_or(0);
        match event.keystroke.key.as_str() {
            "\\" if self.split.is_none() => self.split_to(false, cx),
            "\\" => self.move_tab(self.active, !side, cx),
            "w" if !m.shift => self.ask_close(self.active, window, cx),
            "s" if m.shift => self.save_all(cx),
            "m" if m.shift => self.toggle_problems(cx),
            "f" if m.shift => self.toggle_content(true, window, cx),
            "h" if m.shift => self.toggle_replace(window, cx),
            "tab" => {
                let next = if m.shift { at + pane.len() - 1 } else { at + 1 };
                self.activate(pane[next % pane.len()], cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The strip of the tabs of a pane (`None`: of all of them), the one at
    /// `shown` on screen.
    pub(super) fn tab_bar(
        &self,
        shown: usize,
        second: Option<bool>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let items = self
            .tabs
            .iter()
            .filter(|t| second.is_none_or(|s| t.second == s))
            .map(|tab| {
                let preview = tab.preview.read(cx);
                let name = split_path(preview.path()).1.to_string();
                let mark = preview
                    .is_modified(cx)
                    .then(|| TabMark::Modified(msg!("files-unsaved").into()));
                TabBarItem::new(tab.id(), Text::data(name.clone()))
                    .icon(icon_of(&name))
                    .italic(!tab.pinned)
                    .mark(mark)
            })
            .collect();
        let this = cx.entity().downgrade();
        let (select, close, pin, reorder, receive) =
            (this.clone(), this.clone(), this.clone(), this.clone(), this);
        let mut bar = TabBar::new(
            if second == Some(true) {
                "files-tab-bar-second"
            } else {
                "files-tab-bar"
            },
            msg!("files-tabs"),
            items,
        );
        for button in self.tab_buttons(shown, second, cx) {
            bar = bar.end(button);
        }
        // The pane that has the keyboard stands out.
        let quiet = second.is_some_and(|s| s != self.side());
        div()
            .id("files-tabs")
            .flex_none()
            .when(quiet, |d| d.opacity(0.65))
            .child(
                bar.active(self.tabs.get(shown).map(Tab::id))
                    .on_receive(move |id, _, cx| {
                        let _ = receive.update(cx, |this, cx| this.receive(id, second == Some(true), cx));
                    })
                    .on_select(move |id, _, cx| {
                        let _ = select.update(cx, |this, cx| {
                            if let Some(index) = this.index_of(id) {
                                this.activate(index, cx);
                            }
                        });
                    })
                    .on_close(move |id, window, cx| {
                        let _ = close.update(cx, |this, cx| {
                            if let Some(index) = this.index_of(id) {
                                this.ask_close(index, window, cx);
                            }
                        });
                    })
                    // A double click keeps it.
                    .on_rename(move |id, _, cx| {
                        let _ = pin.update(cx, |this, cx| {
                            if let Some(index) = this.index_of(id) {
                                this.tabs[index].pinned = true;
                                this.activate(index, cx);
                            }
                        });
                    })
                    .on_reorder(move |order, _, cx| {
                        let _ = reorder.update(cx, |this, cx| {
                            let active = this.tabs.get(this.active).map(Tab::id);
                            let mut tabs = std::mem::take(&mut this.tabs);
                            for id in &order {
                                if let Some(at) = tabs.iter().position(|t| t.id() == *id) {
                                    this.tabs.push(tabs.remove(at));
                                }
                            }
                            this.tabs.append(&mut tabs);
                            this.active = active.and_then(|id| this.index_of(&id)).unwrap_or(0);
                            this.persist_later(cx);
                            cx.notify();
                        });
                    }),
            )
    }

    /// The buttons after the tabs: save all, split the view.
    fn tab_buttons(&self, shown: usize, second: Option<bool>, cx: &mut Context<Self>) -> Vec<IconButton> {
        let button = |id, icon, label: Msg| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        let split = |id, down: bool, label: Msg, cx: &mut Context<Self>| {
            let icon = if down { IconName::Rows2 } else { IconName::Columns2 };
            button(id, icon, label).on_click(cx.listener(move |this, _, _, cx| this.split_to(down, cx)))
        };
        let mut out = Vec::new();
        if second != Some(true) {
            let unsaved = self.unsaved(cx);
            out.push(
                button("files-save-all", IconName::SaveAll, msg!("files-saveAll"))
                    .disabled(unsaved == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.save_all(cx))),
            );
        }
        match (&self.split, second) {
            (Some(now), Some(second)) => {
                if !second {
                    out.push(if now.down {
                        split("files-split-turn", false, msg!("files-split-beside"), cx)
                    } else {
                        split("files-split-turn", true, msg!("files-split-below"), cx)
                    });
                }
                let icon = match (now.down, second) {
                    (false, false) => IconName::ArrowRight,
                    (false, true) => IconName::ArrowLeft,
                    (true, false) => IconName::ArrowDown,
                    (true, true) => IconName::ArrowUp,
                };
                out.push(
                    button("files-split-move", icon, msg!("files-split-move"))
                        .on_click(cx.listener(move |this, _, _, cx| this.move_tab(shown, !second, cx))),
                );
            }
            // A narrow window shows one file at a time.
            (Some(_), None) => {}
            (None, _) => {
                let alone = self.tabs.len() < 2;
                out.push(split("files-split-right", false, msg!("files-split-right"), cx).disabled(alone));
                out.push(split("files-split-down", true, msg!("files-split-down"), cx).disabled(alone));
            }
        }
        out
    }
}
