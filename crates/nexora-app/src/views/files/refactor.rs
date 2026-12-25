//! What a language server changes or finds in several files: names defined,
//! used and renamed, fixes.

use gpui::{AppContext, Context, Window};
use nexora_i18n::{Msg, Text, msg};
use nexora_lsp::{Changes, Location, Place};
use nexora_widgets::dialog::{ConfirmDialog, ConfirmOutcome, Confirmation};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::FilesView;
use super::coding::{for_editor, refused};
use super::places::Spot;
use crate::files::FileEdits;
use crate::views::projects::name_dialog::{NameDialog, NameSpec, Named};
use crate::views::tasks::detail::failed;

/// Longest name, in characters.
const MAX_NAME: usize = 200;
/// Files named in the preview of a change.
const MAX_LISTED: usize = 12;
/// Most files read to show the places of a name.
const MAX_READ: usize = 300;

fn valid(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(char::is_whitespace)
}

impl FilesView {
    /// The places found by a server: opened when there is only one, listed
    /// otherwise.
    pub(super) fn found(
        &mut self,
        name: String,
        uses: bool,
        found: &[Location],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut inside: Vec<(String, Place)> = Vec::new();
        for l in found {
            if let Some(path) = self.code_help.inside(&self.project, &l.path) {
                inside.push((path, l.range.start));
            }
        }
        if inside.is_empty() {
            // In a library: not a file of the project.
            if let Some(l) = found.first() {
                let place = format!("{}:{}", l.path.display(), l.range.start.line + 1);
                Toasts::info(
                    msg!("files-code-outside", name = name, place = place),
                    ToastOptions::default(),
                    cx,
                );
            }
            return;
        }
        let (files, project) = (self.files.clone(), self.project.clone());
        // What is typed and not saved is what the server read.
        let mut texts: std::collections::HashMap<String, Vec<String>> = self
            .tabs
            .iter()
            .filter_map(|t| {
                let preview = t.preview.read(cx);
                let (text, _) = preview.readable(cx)?;
                Some((
                    preview.path().to_string(),
                    text.lines().map(ToString::to_string).collect(),
                ))
            })
            .collect();
        let task = cx.background_spawn(async move {
            let mut read = 0;
            let mut rows = Vec::new();
            for (path, at) in inside {
                if !texts.contains_key(&path) && read < MAX_READ {
                    read += 1;
                    let text = files.open(&project, &path).map_or_default(|o| o.text);
                    texts.insert(path.clone(), text.lines().map(ToString::to_string).collect());
                }
                let line = texts
                    .get(&path)
                    .and_then(|t| t.get(at.line))
                    .map_or("", String::as_str);
                rows.push(Spot {
                    at: (at.line + 1, line[..at.byte(line)].chars().count() + 1),
                    severity: None,
                    text: line.trim().to_string(),
                    source: String::new(),
                    path,
                });
            }
            rows
        });
        cx.spawn_in(window, async move |this, cx| {
            let rows = task.await;
            let _ = this.update_in(cx, |this, window, cx| match rows.as_slice() {
                [one] if !uses => this.open_spot(one, window, cx),
                _ => {
                    let count = rows.len();
                    let title = if uses {
                        msg!("files-code-usesOf", name = name, count = count)
                    } else {
                        msg!("files-code-definitionsOf", name = name, count = count)
                    };
                    this.show_places(title, rows, cx);
                }
            });
        })
        .detach();
    }

    /// Asks another name, then shows what changes before doing it.
    pub(super) fn ask_name_of(
        &mut self,
        old: String,
        at: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spec = NameSpec {
            title: msg!("files-code-renameTitle", name = old.clone()),
            description: None,
            label: msg!("files-name"),
            confirm: msg!("files-code-renamePreview"),
            max: MAX_NAME,
            note: None,
            option: None,
            check: Some((valid, msg!("files-code-nameInvalid"))),
        };
        let Some(path) = self.active_preview().map(|p| p.read(cx).path().to_string()) else {
            return;
        };
        let dialog = cx.new(|cx| NameDialog::new(spec, window, cx));
        dialog.update(cx, |d, cx| d.set_value(&old, window, cx));
        let done = cx.subscribe_in(
            &dialog,
            window,
            move |this: &mut Self, _, named: &Named, window, cx| {
                this.naming = None;
                cx.notify();
                let Some(name) = named.0.clone().filter(|n| *n != old) else {
                    return;
                };
                let answer = this.code_help.rename(&this.project, &path, at, &name);
                let old = old.clone();
                cx.spawn_in(window, async move |this, cx| {
                    let answer = answer.await;
                    let _ = this.update_in(cx, |this, window, cx| match answer {
                        Ok(changes) => this.preview_changes(&old, &name, changes, window, cx),
                        Err(e) => refused(&e, cx),
                    });
                })
                .detach();
            },
        );
        self.naming = Some((dialog, done));
        cx.notify();
    }

    fn preview_changes(
        &mut self,
        old: &str,
        name: &str,
        changes: Changes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(edits) = self.inside_edits(changes, cx) else {
            return;
        };
        let places: usize = edits.iter().map(|(_, e)| e.len()).sum();
        let mut spec = Confirmation::new(
            msg!("files-code-renameAsk", old = old, name = name),
            msg!("files-renameConfirm"),
        );
        spec.danger = false;
        spec.description = Some(msg!("files-code-renameWhat", places = places, files = edits.len()).into());
        spec.consequences = edits
            .iter()
            .take(MAX_LISTED)
            .map(|(path, e)| msg!("files-code-renameFile", path = path.clone(), count = e.len()).into())
            .collect();
        if edits.len() > MAX_LISTED {
            let more: Text = msg!("files-code-renameMore", count = edits.len() - MAX_LISTED).into();
            spec.consequences.push(more);
        }
        let dialog = cx.new(|cx| ConfirmDialog::new(spec, window, cx));
        let done = cx.subscribe(
            &dialog,
            move |this: &mut Self, _, outcome: &ConfirmOutcome, cx| {
                this.dialog = None;
                if *outcome == ConfirmOutcome::Confirmed {
                    this.apply_edits(edits.clone(), cx);
                }
                cx.notify();
            },
        );
        self.dialog = Some((dialog, done));
        cx.notify();
    }

    /// The changes by path of the project; told and refused when some are
    /// elsewhere, or are not of the text of files.
    fn inside_edits(&self, changes: Changes, cx: &mut Context<Self>) -> Option<Vec<FileEdits>> {
        let refuse = |why: Msg, cx: &mut Context<Self>| {
            Toasts::error(why, ToastOptions::default(), cx);
            None
        };
        if changes.incomplete {
            return refuse(msg!("files-code-incomplete"), cx);
        }
        if changes.files.is_empty() {
            return refuse(msg!("files-code-noChange"), cx);
        }
        let mut out: Vec<FileEdits> = Vec::new();
        for (path, edits) in changes.files {
            let Some(path) = self.code_help.inside(&self.project, &path) else {
                return refuse(msg!("files-code-elsewhere"), cx);
            };
            let edits = for_editor(edits);
            match out.iter_mut().find(|(p, _)| *p == path) {
                Some((_, known)) => known.extend(edits),
                None => out.push((path, edits)),
            }
        }
        Some(out)
    }

    /// The changes of a fix.
    pub(super) fn apply_changes(&mut self, changes: Changes, cx: &mut Context<Self>) {
        if let Some(edits) = self.inside_edits(changes, cx) {
            self.apply_edits(edits, cx);
        }
    }

    /// Changes the files open in their tab, not saved, and writes the others.
    fn apply_edits(&mut self, edits: Vec<FileEdits>, cx: &mut Context<Self>) {
        let mut others = Vec::new();
        for (path, edits) in edits {
            let tab = self.tab_of(&path, cx).map(|i| self.tabs[i].preview.clone());
            match tab.filter(|p| p.read(cx).writes(cx)) {
                Some(preview) => preview.update(cx, |p, cx| p.change(&edits, cx)),
                None => others.push((path, edits)),
            }
        }
        if others.is_empty() {
            return;
        }
        let (files, project) = (self.files.clone(), self.project.clone());
        let task = cx.background_spawn(async move { files.apply(&project, &others) });
        cx.spawn(async move |_, cx| {
            let result = task.await;
            cx.update(|cx| match result {
                Ok(done) => {
                    if done.files > 0 {
                        Toasts::success(
                            msg!("files-code-written", count = done.files),
                            ToastOptions::default(),
                            cx,
                        );
                    }
                    for (_, e) in done.failed.iter().take(3) {
                        failed(e, cx);
                    }
                }
                Err(e) => failed(&e, cx),
            });
        })
        .detach();
    }
}
