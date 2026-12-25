//! What the language server gives while writing: words offered, what a name
//! is, what a call expects, fixes, layout.

use std::ops::Range;
use std::time::Duration;

use gpui::{Context, Pixels, Point, SharedString, Task, Window};
use nexora_editor::Pos;
use nexora_i18n::{Msg, Text, msg};
use nexora_lsp::{Action, Completion, Phase, Place, Refusal, Sort, TextEdit};
use nexora_settings::definitions as keys;
use nexora_widgets::IconName;
use nexora_widgets::editor::Choice;
use nexora_widgets::menu::{MenuEntry, MenuItem};
use nexora_widgets::toast::{ToastOptions, Toasts};

use super::preview::{FilePreview, PreviewEvent};

/// Most words offered.
const MAX_OFFERED: usize = 200;
/// Saving waits this long for the server to lay the file out.
const LAYOUT: Duration = Duration::from_secs(3);
/// The pause in typing before the hints are read again.
const HINTS: Duration = Duration::from_millis(600);
/// Most lines of a file with hints.
const MAX_HINTED: usize = 5000;

/// What is asked to the server, and what it offered.
#[derive(Default)]
pub(super) struct Coding {
    offer: Option<Offer>,
    completing: Option<Task<()>>,
    calling: Option<Task<()>>,
    telling: Option<Task<()>>,
    asking: Option<Task<()>>,
    hinting: Option<Task<()>>,
    /// The version of the text whose hints are shown, and that of the text.
    hinted: Option<u64>,
    version: u64,
    /// The fixes of the menu.
    actions: Vec<Action>,
}

/// The words offered for the one being written.
struct Offer {
    start: Pos,
    all: Vec<Completion>,
    /// Those that match what is written, the best first.
    shown: Vec<usize>,
    /// The server gave only some of them.
    partial: bool,
}

pub(super) const fn icon_of_sort(sort: Sort) -> IconName {
    match sort {
        Sort::Function => IconName::Braces,
        Sort::Type => IconName::Box,
        Sort::Value => IconName::Tag,
        Sort::Keyword => IconName::KeyRound,
        Sort::Snippet => IconName::TextQuote,
        Sort::File => IconName::File,
        Sort::Other => IconName::Circle,
    }
}

const fn of_word(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric() || !c.is_ascii()
}

/// How well `name` matches what is written, 0 the best.
fn rank(name: &str, typed: &str) -> Option<u8> {
    if typed.is_empty() || name.starts_with(typed) {
        return Some(0);
    }
    let (name, typed) = (name.to_lowercase(), typed.to_lowercase());
    if name.starts_with(&typed) {
        return Some(1);
    }
    if name.contains(&typed) {
        return Some(2);
    }
    let mut left = name.chars();
    let begins = name.chars().next() == typed.chars().next();
    (begins && typed.chars().all(|c| left.any(|n| n == c))).then_some(3)
}

/// The rows of `all` that match, `typed` telling what is written for each.
fn matching<'a>(all: &[Completion], typed: impl Fn(&Completion) -> &'a str) -> Vec<usize> {
    let mut ranked: Vec<(u8, usize)> = all
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((rank(&c.filter, typed(c))?, i)))
        .collect();
    ranked.sort_unstable();
    ranked.into_iter().take(MAX_OFFERED).map(|(_, i)| i).collect()
}

/// `text` written on a line indented by `indent`, its tabs as `unit`; the
/// bytes `stop` follow.
fn indented(text: &str, stop: Option<Range<usize>>, indent: &str, unit: &str) -> (String, Range<usize>) {
    let mut out = String::with_capacity(text.len());
    let stop = stop.unwrap_or(text.len()..text.len());
    let mut at = 0..0;
    for (i, c) in text.char_indices() {
        if i == stop.start {
            at.start = out.len();
        }
        if i == stop.end {
            at.end = out.len();
        }
        match c {
            '\r' => {}
            '\n' => {
                out.push('\n');
                out.push_str(indent);
            }
            '\t' => out.push_str(unit),
            c => out.push(c),
        }
    }
    if stop.start >= text.len() {
        at.start = out.len();
    }
    if stop.end >= text.len() {
        at.end = out.len();
    }
    (out, at)
}

/// A message as Markdown that shows it as it is, code between backquotes.
fn plain(message: &str) -> String {
    let paired = message.matches('`').count().is_multiple_of(2);
    let mut code = false;
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        match c {
            '`' if paired => {
                code = !code;
                out.push(c);
            }
            '\n' => out.push_str(if code { " " } else { "\\\n" }),
            c if c.is_ascii_punctuation() && !code => out.extend(['\\', c]),
            c => out.push(c),
        }
    }
    out
}

pub(super) fn refused(refusal: &Refusal, cx: &mut gpui::App) {
    let text = if refusal.0.is_empty() {
        msg!("files-code-noAnswer")
    } else {
        msg!("files-code-refused", reason = refusal.0.clone())
    };
    Toasts::error(text, ToastOptions::default(), cx);
}

/// Edits of a server for the editor.
pub(super) fn for_editor(edits: Vec<TextEdit>) -> Vec<(Range<(usize, usize)>, String)> {
    let at = |p: Place| (p.line, p.unit);
    edits
        .into_iter()
        .map(|e| (at(e.range.start)..at(e.range.end), e.text))
        .collect()
}

impl FilePreview {
    /// Whether the server can be asked about the text.
    pub(super) fn is_helped(&self) -> bool {
        self.helped.is_some()
    }

    fn place(&self, pos: Pos, cx: &gpui::App) -> Place {
        let editor = self.editor.read(cx);
        let line = editor.lines().get(pos.line).map_or("", String::as_str);
        Place::of(pos.line, line, pos.col)
    }

    fn here(&self, cx: &gpui::App) -> Place {
        self.place(self.editor.read(cx).cursor(), cx)
    }

    /// A character was typed.
    pub(super) fn typed(&mut self, c: char, cx: &mut Context<Self>) {
        if !self.is_helped() || !self.settings.bool(keys::EDITOR_SUGGEST) {
            return;
        }
        let (completes, calls) = self.code_help.triggers(&self.project, &self.path);
        if calls.contains(&c) {
            self.ask_call(cx);
        }
        if completes.contains(&c) {
            self.ask_words(Some(c), cx);
        } else if of_word(c) && self.coding.offer.is_none() {
            let editor = self.editor.read(cx);
            let word = editor.word_at(editor.cursor());
            let number = word.is_some_and(|w| {
                editor.lines()[w.start.line][w.start.col..].starts_with(|c: char| c.is_ascii_digit())
            });
            if !number {
                self.ask_words(None, cx);
            }
        }
    }

    /// The cursor moved, or the text changed.
    pub(super) fn follow_words(&mut self, cx: &mut Context<Self>) {
        self.narrow(cx);
        if self.editor.read(cx).is_telling_call() {
            self.ask_call(cx);
        }
    }

    /// Asks the words that may follow.
    pub(super) fn ask_words(&mut self, trigger: Option<char>, cx: &mut Context<Self>) {
        if !self.is_helped() {
            return;
        }
        self.send_text(cx);
        let start = self.word_start(cx);
        let answer = self
            .code_help
            .complete(&self.project, &self.path, self.here(cx), trigger);
        self.coding.completing = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |this, cx| {
                let Ok((all, partial)) = answer else { return };
                if this.word_start(cx) != start {
                    return;
                }
                this.coding.offer = Some(Offer {
                    start,
                    all,
                    shown: Vec::new(),
                    partial,
                });
                this.narrow_to(cx);
            });
        }));
    }

    /// Where the word being written starts.
    fn word_start(&self, cx: &gpui::App) -> Pos {
        let editor = self.editor.read(cx);
        let at = editor.cursor();
        let before = editor.lines().get(at.line).map_or("", |l| &l[..at.col]);
        let start = before
            .rfind(|c| !of_word(c))
            .map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
        Pos::new(at.line, start)
    }

    /// Follows what is written; asks again when only some words were given.
    fn narrow(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = &self.coding.offer else { return };
        let (start, partial) = (offer.start, offer.partial);
        if !self.editor.read(cx).is_offering() || self.word_start(cx) != start {
            self.close_offer(cx);
        } else if partial {
            self.ask_words(None, cx);
        } else {
            self.narrow_to(cx);
        }
    }

    fn close_offer(&mut self, cx: &mut Context<Self>) {
        self.coding.completing = None;
        if self.coding.offer.take().is_some() {
            self.editor
                .update(cx, |e, cx| e.offer(Vec::new(), Pos::default(), cx));
        }
    }

    fn narrow_to(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let at = editor.cursor();
        let line = editor.lines().get(at.line).cloned().unwrap_or_default();
        let Some(offer) = &mut self.coding.offer else {
            return;
        };
        let start = offer.start;
        let shown = matching(&offer.all, |c| {
            let from = c.range.as_ref().filter(|r| r.start.line == at.line);
            let from = from.map_or(start.col, |r| r.start.byte(&line));
            line.get(from..at.col).unwrap_or_default()
        });
        if shown == offer.shown {
            return;
        }
        let rows: Vec<Choice> = shown
            .iter()
            .map(|i| {
                let c = &offer.all[*i];
                Choice {
                    label: c.label.clone().into(),
                    detail: c.detail.replace('\n', " ").into(),
                    icon: icon_of_sort(c.sort),
                }
            })
            .collect();
        offer.shown = shown;
        if rows.is_empty() {
            self.close_offer(cx);
        } else {
            self.editor.update(cx, |e, cx| e.offer(rows, start, cx));
        }
    }

    /// Reads what the row `index` of the list is.
    pub(super) fn describe_choice(&mut self, index: usize, cx: &mut Context<Self>) {
        let offer = self.coding.offer.as_ref();
        let Some(known) = offer.and_then(|o| o.all.get(*o.shown.get(index)?)).cloned() else {
            return;
        };
        let answer = self.code_help.resolve(&self.project, &self.path, &known);
        self.coding.telling = Some(cx.spawn(async move |this, cx| {
            let known = answer.await;
            let _ = this.update(cx, |this, cx| {
                let detail = known.detail.trim();
                let code = if detail.is_empty() {
                    String::new()
                } else {
                    format!(
                        "```{}\n{detail}\n```\n\n",
                        super::preview::language_of(&this.path)
                    )
                };
                let about = format!("{code}{}", known.documentation);
                this.editor.update(cx, |e, cx| e.tell_choice(index, &about, cx));
            });
        }));
    }

    /// Writes the word chosen, then what it needs, such as an import.
    pub(super) fn take_choice(&mut self, index: usize, cx: &mut Context<Self>) {
        self.coding.completing = None;
        let Some(offer) = self.coding.offer.take() else {
            return;
        };
        let Some(chosen) = offer.shown.get(index).map(|i| offer.all[*i].clone()) else {
            return;
        };
        let editor = self.editor.read(cx);
        let at = editor.cursor();
        let line = editor.lines().get(at.line).cloned().unwrap_or_default();
        let from = chosen.range.as_ref().filter(|r| r.start.line == at.line);
        let from = from.map_or(offer.start.col, |r| r.start.byte(&line)).min(at.col);
        let (text, stop) = if chosen.snippet {
            nexora_lsp::expand(&chosen.insert)
        } else {
            (chosen.insert.clone(), None)
        };
        let indent = &line[..line.len() - line.trim_start().len()];
        let unit = editor.indent();
        let unit = if unit.tabs {
            "\t".to_string()
        } else {
            " ".repeat(unit.size)
        };
        let (text, select) = indented(&text, stop, indent, &unit);
        let start = Pos::new(at.line, from);
        self.editor
            .update(cx, |e, cx| e.write(start..at, &text, select, cx));
        if text.contains('(') {
            self.ask_call(cx);
        }
        let first = Place::of(at.line, &line, from);
        // Only what is above: what was just written moved the rest.
        let above = move |edits: Vec<TextEdit>| {
            for_editor(edits.into_iter().filter(|e| e.range.end <= first).collect())
        };
        if !chosen.more.is_empty() {
            let more = above(chosen.more);
            self.editor.update(cx, |e, cx| e.apply_edits(&more, cx));
            return;
        }
        let answer = self.code_help.resolve(&self.project, &self.path, &chosen);
        let before = self.editor.read(cx).text();
        self.coding.telling = Some(cx.spawn(async move |this, cx| {
            let more = above(answer.await.more);
            let _ = this.update(cx, |this, cx| {
                // Typed meanwhile below: what is above did not move.
                let same = this
                    .editor
                    .read(cx)
                    .lines()
                    .iter()
                    .zip(before.lines())
                    .take(first.line);
                if !more.is_empty() && same.into_iter().all(|(a, b)| a.trim_end() == b.trim_end()) {
                    this.editor.update(cx, |e, cx| e.apply_edits(&more, cx));
                }
            });
        }));
    }

    /// The text changed: its hints are read again once typing pauses.
    pub(super) fn hints_later(&mut self, cx: &mut Context<Self>) {
        self.coding.version += 1;
        self.ask_hints(cx);
    }

    /// Reads the types and the names told in the text, when asked for and
    /// not known yet.
    pub(super) fn ask_hints(&mut self, cx: &mut Context<Self>) {
        let on = self.settings.bool(keys::EDITOR_INLAY_HINTS);
        let count = self.editor.read(cx).lines().len();
        let status = self
            .helped
            .as_ref()
            .and_then(|p| self.code_help.status(&self.project, p));
        let Some(status) = status.filter(|_| on && count <= MAX_HINTED) else {
            self.coding.hinting = None;
            self.coding.hinted = None;
            self.editor.update(cx, |e, cx| e.set_hints(Vec::new(), cx));
            return;
        };
        let version = self.coding.version;
        // Asked again when the server is done reading the project.
        if status.phase != Phase::Ready || status.busy.is_some() || self.coding.hinted == Some(version) {
            return;
        }
        self.coding.hinted = Some(version);
        self.coding.hinting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HINTS).await;
            let answer = this.update(cx, |this, cx| {
                this.send_text(cx);
                // Servers refuse a place after the end.
                let last = count.saturating_sub(1);
                let end = this.place(Pos::new(last, usize::MAX), cx);
                this.code_help
                    .hints(&this.project, &this.path, &(Place::default()..end))
            });
            let Ok(answer) = answer else { return };
            let Ok(hints) = answer.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.coding.version == version {
                    let hints = hints
                        .into_iter()
                        .map(|h| ((h.at.line, h.at.unit), h.label))
                        .collect();
                    this.editor.update(cx, |e, cx| e.set_hints(hints, cx));
                }
            });
        }));
    }

    /// Asks what the call around the cursor expects.
    pub(super) fn ask_call(&mut self, cx: &mut Context<Self>) {
        if !self.is_helped() {
            return;
        }
        self.send_text(cx);
        let answer = self.code_help.signature(&self.project, &self.path, self.here(cx));
        self.coding.calling = Some(cx.spawn(async move |this, cx| {
            let call = answer.await.ok().flatten();
            let call = call.map(|c| (SharedString::from(c.label), c.parameter));
            let _ = this.update(cx, |this, cx| {
                this.editor.update(cx, |e, cx| e.tell_call(call, cx));
            });
        }));
    }

    /// Tells the problems of `pos` and what the name there is.
    pub(super) fn tell_name(&mut self, pos: Pos, cx: &mut Context<Self>) {
        let at = self.place(pos, cx);
        let mut parts: Vec<String> = self
            .found
            .iter()
            .filter(|p| p.range.start <= at && at <= p.range.end)
            .map(|p| {
                let source = if p.source.is_empty() {
                    String::new()
                } else {
                    format!(" *{}*", plain(&p.source))
                };
                format!("{}{source}", plain(p.message.trim()))
            })
            .collect();
        parts.dedup();
        let Some(range) = self.editor.read(cx).word_at(pos) else {
            return;
        };
        if !self.is_helped() {
            return;
        }
        self.send_text(cx);
        let answer = self.code_help.hover(&self.project, &self.path, at);
        self.coding.telling = Some(cx.spawn(async move |this, cx| {
            if let Ok(about) = answer.await
                && !about.trim().is_empty()
            {
                parts.push(about);
            }
            let _ = this.update(cx, |this, cx| {
                this.editor
                    .update(cx, |e, cx| e.tell(range, &parts.join("\n\n---\n\n"), cx));
            });
        }));
    }

    /// Looks for where the name under the cursor is defined, or used.
    pub(super) fn find_name(&mut self, uses: bool, cx: &mut Context<Self>) {
        if !self.is_helped() {
            return;
        }
        let editor = self.editor.read(cx);
        let Some(word) = editor.word_at(editor.cursor()) else {
            return;
        };
        let name = editor.lines()[word.start.line][word.start.col..word.end.col].to_string();
        self.send_text(cx);
        let at = self.here(cx);
        let help = self.code_help.clone();
        let (project, path) = (self.project.clone(), self.path.clone());
        self.coding.asking = Some(cx.spawn(async move |this, cx| {
            let answer = if uses {
                help.references(&project, &path, at).await
            } else {
                help.definition(&project, &path, at).await
            };
            let _ = this.update(cx, |_, cx| match answer {
                Ok(found) if found.is_empty() => {
                    Toasts::info(
                        msg!("files-code-nothing", name = name),
                        ToastOptions::default(),
                        cx,
                    );
                }
                Ok(found) => cx.emit(PreviewEvent::Found { name, uses, found }),
                Err(e) => refused(&e, cx),
            });
        }));
    }

    /// Asks another name for the one under the cursor.
    pub(super) fn rename_name(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        if !self.is_helped() || editor.is_read_only() {
            return;
        }
        let Some(word) = editor.word_at(editor.cursor()) else {
            return;
        };
        let name = editor.lines()[word.start.line][word.start.col..word.end.col].to_string();
        let at = self.here(cx);
        self.send_text(cx);
        cx.emit(PreviewEvent::RenameName(name, at));
    }

    /// Lays the whole file out, then saves it when asked.
    pub(super) fn lay_out(&mut self, then_save: bool, cx: &mut Context<Self>) {
        self.send_text(cx);
        let indent = self.editor.read(cx).indent();
        let answer = self
            .code_help
            .format(&self.project, &self.path, indent.size, !indent.tabs);
        let text = self.editor.read(cx).text();
        self.coding.asking = Some(cx.spawn(async move |this, cx| {
            let late = cx.background_executor().timer(LAYOUT);
            let answer = futures::future::select(Box::pin(answer), Box::pin(late)).await;
            let _ = this.update(cx, |this, cx| {
                match answer {
                    // Changed meanwhile: the edits are of another text.
                    futures::future::Either::Left((Ok(edits), _)) => {
                        if this.editor.read(cx).text() == text {
                            let edits = for_editor(edits);
                            this.editor.update(cx, |e, cx| e.apply_edits(&edits, cx));
                        }
                    }
                    futures::future::Either::Left((Err(e), _)) if !then_save => refused(&e, cx),
                    futures::future::Either::Right(_) if !then_save => refused(&Refusal::default(), cx),
                    _ => {}
                }
                if then_save {
                    this.save_as_is(cx);
                }
            });
        }));
    }

    /// Whether saving lays the file out first.
    pub(super) fn lays_out_first(&self) -> bool {
        let ready = || {
            let status = self
                .helped
                .as_ref()
                .and_then(|p| self.code_help.status(&self.project, p));
            status.is_some_and(|s| s.phase == Phase::Ready)
        };
        self.settings.bool(keys::EDITOR_FORMAT_ON_SAVE) && ready()
    }

    /// Offers the fixes of the place of the cursor.
    pub(super) fn ask_fixes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_helped() {
            return;
        }
        self.send_text(cx);
        let selected = self.editor.read(cx).selection();
        let range = self.place(selected.start, cx)..self.place(selected.end, cx);
        let answer = self.code_help.actions(&self.project, &self.path, &range);
        self.coding.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(actions) if actions.is_empty() => {
                    Toasts::info(msg!("files-code-noFix"), ToastOptions::default(), cx);
                }
                Ok(actions) => {
                    let entries = actions
                        .iter()
                        .enumerate()
                        .map(|(i, a)| {
                            let item = MenuItem::new(format!("fix-{i}"), Text::data(a.title.clone()));
                            MenuEntry::from(if a.preferred {
                                item.icon(IconName::Star)
                            } else {
                                item
                            })
                        })
                        .collect();
                    this.coding.actions = actions;
                    let editor = this.editor.read(cx);
                    let at = editor.point_under(editor.cursor()).unwrap_or_default();
                    this.show_code_menu(entries, at, window, cx);
                }
                Err(e) => refused(&e, cx),
            });
        }));
    }

    fn show_code_menu(
        &mut self,
        entries: Vec<MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.help_menu.update(cx, |m, cx| {
            m.set_entries(entries, cx);
            m.open_at(at, window, cx);
        });
    }

    /// The menu of the text, at the place pressed.
    pub(super) fn open_text_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let writes = !self.editor.read(cx).is_read_only();
        let item = |id: &'static str, label: Msg, keys: &'static str| MenuItem::new(id, label).shortcut(keys);
        let mut entries: Vec<MenuEntry> = Vec::new();
        if self.is_helped() {
            entries.push(item("code-definition", msg!("files-code-definition"), "f12").into());
            entries.push(item("code-uses", msg!("files-code-uses"), "shift-f12").into());
            entries.push(item("code-about", msg!("files-code-about"), "shift-f1").into());
            if writes {
                entries.push(item("code-rename", msg!("files-code-rename"), "f2").into());
                entries.push(item("code-fixes", msg!("files-code-fixes"), "ctrl-.").into());
                entries.push(item("code-layout", msg!("files-code-layout"), "shift-alt-f").into());
            }
            entries.push(MenuEntry::Separator);
        }
        if writes {
            entries.push(item("text-cut", msg!("files-code-cut"), "ctrl-x").into());
        }
        entries.push(item("text-copy", msg!("files-code-copy"), "ctrl-c").into());
        if writes {
            entries.push(item("text-paste", msg!("files-code-paste"), "ctrl-v").into());
        }
        self.show_code_menu(entries, at, window, cx);
    }

    /// An entry of the menu of the text; false when it is not one of them.
    pub(super) fn on_code_menu(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match id {
            "code-definition" => self.find_name(false, cx),
            "code-uses" => self.find_name(true, cx),
            "code-about" => self.tell_name(self.editor.read(cx).cursor(), cx),
            "code-rename" => self.rename_name(cx),
            "code-fixes" => self.ask_fixes(window, cx),
            "code-layout" => self.lay_out(false, cx),
            "text-cut" => self.editor.update(cx, |e, cx| e.cut(window, cx)),
            "text-copy" => self.editor.update(cx, nexora_widgets::editor::Editor::copy),
            "text-paste" => self.editor.update(cx, |e, cx| e.paste(window, cx)),
            _ => {
                let Some(index) = id.strip_prefix("fix-").and_then(|i| i.parse::<usize>().ok()) else {
                    return false;
                };
                if let Some(action) = self.coding.actions.get(index).cloned() {
                    self.run_fix(&action, cx);
                }
            }
        }
        true
    }

    fn run_fix(&mut self, action: &Action, cx: &mut Context<Self>) {
        let answer = self.code_help.act(&self.project, &self.path, action);
        self.coding.asking = Some(cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, |_, cx| match answer {
                Ok(changes) => cx.emit(PreviewEvent::Edits(changes)),
                Err(e) => refused(&e, cx),
            });
        }));
    }

    /// The next problem of the file after the cursor, or the first one.
    pub(super) fn next_found(&mut self, back: bool, cx: &mut Context<Self>) {
        let here = self.here(cx);
        let mut places: Vec<Place> = self.found.iter().map(|p| p.range.start).collect();
        places.sort_unstable();
        let next = if back {
            places.iter().rev().find(|p| **p < here).or(places.last())
        } else {
            places.iter().find(|p| **p > here).or(places.first())
        };
        if let Some(p) = next.copied() {
            self.editor.update(cx, |e, cx| {
                let pos = e.pos_of((p.line, p.unit));
                e.put_cursor(pos, cx);
            });
        }
    }

    /// The keys of the language server; whether `key` was one.
    pub(super) fn on_code_key(
        &mut self,
        key: &gpui::Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = key.modifiers;
        if self.editing.is_none() || m.platform {
            return false;
        }
        match (key.key.as_str(), m.control, m.shift, m.alt) {
            ("f12", false, uses, false) => self.find_name(uses, cx),
            ("f2", false, false, false) => self.rename_name(cx),
            ("f8", false, back, false) => self.next_found(back, cx),
            ("f1", false, true, false) => self.tell_name(self.editor.read(cx).cursor(), cx),
            (".", true, _, false) => self.ask_fixes(window, cx),
            ("f", false, true, true) if self.is_helped() => self.lay_out(false, cx),
            ("space", true, true, false) => self.ask_call(cx),
            ("space", true, false, false) => self.ask_words(None, cx),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_what_is_written() {
        assert_eq!(rank("println", "pri"), Some(0));
        assert_eq!(rank("Println", "pri"), Some(1));
        assert_eq!(rank("eprintln", "pri"), Some(2));
        assert_eq!(rank("push_str", "pstr"), Some(3));
        assert_eq!(rank("push", "x"), None);
        assert_eq!(rank("reset", "st"), None);
        assert_eq!(rank("anything", ""), Some(0));
    }

    #[test]
    fn a_snippet_follows_the_indentation() {
        let (text, at) = indented("if x {\n\ty\n}", Some(8..9), "  ", "    ");
        assert_eq!(text, "if x {\n      y\n  }");
        assert_eq!(&text[at], "y");
        assert_eq!(indented("abc", None, "  ", "    "), ("abc".into(), 3..3));
        assert_eq!(indented("f()", Some(2..2), "", ""), ("f()".into(), 2..2));
    }

    #[test]
    fn a_message_is_shown_as_it_is() {
        assert_eq!(
            plain("expected `a_b`, *found* <x>"),
            "expected `a_b`\\, \\*found\\* \\<x\\>"
        );
        assert_eq!(plain("one ` alone\nnext"), "one \\` alone\\\nnext");
    }
}
