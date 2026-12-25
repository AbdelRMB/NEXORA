//! The file shown beside the tree: its text, its document, its image, or
//! only what is known of it.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, EventEmitter, Focusable, FontWeight, Image,
    ImageFormat, InteractiveElement, IntoElement, KeyDownEvent, ObjectFit, ParentElement, Pixels, Point,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription, Task,
    Window, div, img, prelude::FluentBuilder,
};
use imara_diff::{Algorithm, Diff, InternedInput};
use nexora_core::{AppError, ErrorCode};
use nexora_editor::LineEnding;
use nexora_files::{Content, Encoding, ImageKind, MAX_EDITABLE, Opened, Preview, Stamp};
use nexora_git::{DiffLine, FileDiff, Hunk, LineKind};
use nexora_i18n::{Msg, msg};
use nexora_settings::{Registry, definitions as keys};
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::{Changed, Submitted};
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Choice, SegmentedControl};
use nexora_widgets::code_view::{CodeView, LineActivated};
use nexora_widgets::data::{RelativeTime, now_millis};
use nexora_widgets::editor::{Editor, EditorEvent, LineMark};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::markdown::Markdown;
use nexora_widgets::menu::Menu;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::state::icon_of;
use crate::files::Files;
use crate::views::blame::Blame;
use crate::views::git::diff;
use crate::views::git::model::split_path;
use crate::views::github::conversation::Loading;

/// What is asked from the preview.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PreviewEvent {
    /// Open the file in the editor, at a line (0: none).
    Editor(u32),
    /// Open the file with the application of Windows.
    System,
    /// Open its menu.
    Menu(Point<Pixels>),
    /// Add it to the favourites, or remove it.
    Favorite,
    /// Show its changes.
    Changes,
    /// Places of a name, where it is used or defined.
    Found {
        name: String,
        uses: bool,
        found: Vec<nexora_lsp::Location>,
    },
    /// Ask another name for this one.
    RenameName(String, nexora_lsp::Place),
    /// Changes of the language server.
    Edits(nexora_lsp::Changes),
    /// Show the problems of the project, or hide them.
    Problems,
    /// Show a commit in the Git tab.
    Commit(String),
    /// Back to the tree, in a narrow window.
    Back,
}

/// The content, ready to draw.
enum Body {
    Text {
        encoding: Encoding,
        partial: bool,
    },
    Image(Arc<Image>),
    /// Why nothing is drawn, and whether another application may do it.
    Nothing {
        why: Msg,
        opens: bool,
    },
}

/// A text file being edited.
pub(super) struct Editing {
    encoding: Encoding,
    /// Its state on the disk when read or saved.
    stamp: Stamp,
    format: nexora_editor::Format,
    read_only: bool,
}

/// What a file read gives.
type Loaded = (Preview, Option<Opened>, nexora_editor::Format);

/// The lines of `lines` changed since `committed`, for the margin.
fn marks_of(committed: &str, lines: &[String]) -> Vec<(Range<usize>, LineMark)> {
    let joined = |lines: &mut dyn Iterator<Item = &str>| {
        let mut out = String::new();
        for line in lines {
            out.push_str(line.strip_suffix('\r').unwrap_or(line));
            out.push('\n');
        }
        out
    };
    let old = joined(&mut committed.split('\n'));
    let new = joined(&mut lines.iter().map(String::as_str));
    let input = InternedInput::new(old.as_str(), new.as_str());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let mut marks = Vec::new();
    for hunk in diff.hunks() {
        let after = hunk.after.start as usize..hunk.after.end as usize;
        let before = (hunk.before.end - hunk.before.start) as usize;
        if after.is_empty() {
            marks.push((after, LineMark::Removed));
            continue;
        }
        // The lines that replace others are changed, the rest is new.
        let changed = after.start + before.min(after.len());
        if changed > after.start {
            marks.push((after.start..changed, LineMark::Modified));
        }
        if changed < after.end {
            marks.push((changed..after.end, LineMark::Added));
        }
    }
    marks
}

/// A block of lines changed since the last commit.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    /// The lines of the commit it replaces.
    before: Vec<String>,
    /// Its lines in the text, from 0 (empty: lines removed there).
    after: Range<usize>,
}

/// The block changed at `line`: on it, or removed just before or after it.
fn block_at(committed: &str, lines: &[String], line: usize) -> Option<Block> {
    let old: Vec<&str> = committed
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let joined = |lines: &mut dyn Iterator<Item = &str>| {
        let mut out = String::new();
        for line in lines {
            out.push_str(line.strip_suffix('\r').unwrap_or(line));
            out.push('\n');
        }
        out
    };
    let before = joined(&mut old.iter().copied());
    let after = joined(&mut lines.iter().map(String::as_str));
    let input = InternedInput::new(before.as_str(), after.as_str());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    diff.hunks().find_map(|hunk| {
        let after = hunk.after.start as usize..hunk.after.end as usize;
        let hit = if after.is_empty() {
            after.start == line || after.start == line + 1
        } else {
            after.contains(&line)
        };
        hit.then(|| Block {
            before: old[hunk.before.start as usize..hunk.before.end as usize]
                .iter()
                .map(|l| (*l).to_string())
                .collect(),
            after,
        })
    })
}

/// Lines kept around a change when comparing.
const CONTEXT: usize = 3;

fn context_lines(
    old: &[&str],
    lines: &mut Vec<DiffLine>,
    (at_old, at_new): (&mut usize, &mut usize),
    until: usize,
) {
    while *at_old < until {
        lines.push(DiffLine {
            kind: LineKind::Context,
            text: old[*at_old].to_string(),
            old: u32::try_from(*at_old + 1).unwrap_or(u32::MAX),
            new: u32::try_from(*at_new + 1).unwrap_or(u32::MAX),
            no_newline: false,
        });
        *at_old += 1;
        *at_new += 1;
    }
}

/// What differs between the text on the disk and the text typed.
fn compare(path: &str, disk: &str, mine: &str) -> FileDiff {
    let split = |text: &str| -> Vec<String> {
        let mut lines: Vec<String> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect();
        if lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines
    };
    let (old, new) = (split(disk), split(mine));
    let (old, new): (Vec<&str>, Vec<&str>) = (
        old.iter().map(String::as_str).collect(),
        new.iter().map(String::as_str).collect(),
    );
    let joined = |lines: &[&str]| {
        let mut out = String::new();
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
        out
    };
    let (before, after) = (joined(&old), joined(&new));
    let input = InternedInput::new(before.as_str(), after.as_str());
    let mut diff = Diff::compute(Algorithm::Histogram, &input);
    diff.postprocess_lines(&input);
    let changes: Vec<(Range<usize>, Range<usize>)> = diff
        .hunks()
        .map(|h| {
            (
                h.before.start as usize..h.before.end as usize,
                h.after.start as usize..h.after.end as usize,
            )
        })
        .collect();
    let number = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
    let mut file = FileDiff {
        path: path.to_string(),
        old_path: path.to_string(),
        ..FileDiff::default()
    };
    let mut first = 0;
    while first < changes.len() {
        // Changes close together make one block.
        let mut last = first;
        while last + 1 < changes.len() && changes[last + 1].0.start - changes[last].0.end <= 2 * CONTEXT {
            last += 1;
        }
        let old_start = changes[first].0.start.saturating_sub(CONTEXT);
        let new_start = changes[first].1.start - (changes[first].0.start - old_start);
        let old_end = (changes[last].0.end + CONTEXT).min(old.len());
        let (mut at_old, mut at_new) = (old_start, new_start);
        let mut lines = Vec::new();
        for (before, after) in &changes[first..=last] {
            context_lines(&old, &mut lines, (&mut at_old, &mut at_new), before.start);
            for line in before.clone() {
                lines.push(DiffLine {
                    kind: LineKind::Deleted,
                    text: old[line].to_string(),
                    old: number(line + 1),
                    new: 0,
                    no_newline: false,
                });
            }
            for line in after.clone() {
                lines.push(DiffLine {
                    kind: LineKind::Added,
                    text: new[line].to_string(),
                    old: 0,
                    new: number(line + 1),
                    no_newline: false,
                });
            }
            file.deletions += number(before.len());
            file.additions += number(after.len());
            (at_old, at_new) = (before.end, after.end);
        }
        context_lines(&old, &mut lines, (&mut at_old, &mut at_new), old_end);
        let (old_lines, new_lines) = (old_end - old_start, at_new - new_start);
        file.hunks.push(Hunk {
            header: format!(
                "@@ -{},{old_lines} +{},{new_lines} @@",
                old_start + 1,
                new_start + 1
            ),
            old_start: number(old_start + 1),
            old_lines: number(old_lines),
            new_start: number(new_start + 1),
            new_lines: number(new_lines),
            lines,
        });
        first = last + 1;
    }
    file
}

enum State {
    Loading,
    Failed(AppError),
    Ready { size: u64, modified: i64, body: Body },
}

/// The file shown.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches of the display"
)]
pub(super) struct FilePreview {
    pub(super) files: Files,
    pub(super) project: String,
    pub(super) path: String,
    state: State,
    /// Its text, to copy; empty without one.
    text: SharedString,
    code: Entity<CodeView>,
    /// A Markdown file, drawn.
    document: Option<(Entity<Markdown>, ScrollHandle)>,
    /// Shows the text of a document or of a drawing.
    source: bool,
    find: Entity<SearchInput>,
    finding: bool,
    /// The symbols of the text, when they are shown.
    pub(super) outline: Option<Rc<Vec<nexora_widgets::code::Symbol>>>,
    pub(super) outlining: Option<Task<()>>,
    /// The commit of each line is shown, once read.
    blame: Option<Loading<Rc<Blame>>>,
    pub(super) editor: Entity<Editor>,
    pub(super) editing: Option<Editing>,
    /// The file at the last commit, for the marks of the margin.
    pub(super) committed: Option<Arc<String>>,
    marking: Option<Task<()>>,
    /// Who changed each line, told after the line of the cursor.
    pub(super) authors: Option<super::authors::Authors>,
    /// They were asked when read last.
    pub(super) authors_on: bool,
    pub(super) reading_authors: Option<Task<()>>,
    pub(super) code_help: crate::code_help::CodeHelp,
    /// The path shown to the language server.
    pub(super) helped: Option<String>,
    /// The text to give it once typing pauses.
    pub(super) sending: Option<Task<()>>,
    /// The problems it found in the file.
    pub(super) found: Vec<nexora_lsp::Problem>,
    pub(super) help_menu: Entity<Menu>,
    pub(super) coding: super::coding::Coding,
    /// What it said, when shown.
    pub(super) server_log: Option<SharedString>,
    saving: bool,
    /// Changed on the disk while changed here too.
    conflict: bool,
    /// The next save writes over the change made on the disk.
    overwrite: bool,
    /// Told by the view: the letter of git, favourite, alone on screen.
    pub(super) letter: Option<char>,
    pub(super) favorite: bool,
    pub(super) alone: bool,
    /// Where to put the cursor once the file is read: line, column.
    at: Option<(usize, usize)>,
    /// Changes not saved to give back once the file is read.
    restore: Option<String>,
    pub(super) settings: Arc<Registry>,
    /// The block of a Git mark clicked.
    block: Option<Block>,
    /// The blocks of a merge in conflict, and whether the file had some.
    pub(super) clashes: Vec<super::clash::Clash>,
    pub(super) had_clashes: bool,
    /// The mistakes of a workflow of GitHub Actions.
    pub(super) problems: Vec<nexora_github::WorkflowProblem>,
    /// The disk and the text typed side by side, during a conflict.
    comparing: Option<Rc<diff::Prepared>>,
    /// The automatic save waiting for typing to pause.
    auto_saving: Option<Task<()>>,
    epoch: usize,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PreviewEvent> for FilePreview {}

pub(crate) fn format_of(kind: ImageKind) -> ImageFormat {
    match kind {
        ImageKind::Png => ImageFormat::Png,
        ImageKind::Jpeg => ImageFormat::Jpeg,
        ImageKind::Gif => ImageFormat::Gif,
        ImageKind::Webp => ImageFormat::Webp,
        ImageKind::Bmp => ImageFormat::Bmp,
        ImageKind::Ico => ImageFormat::Ico,
    }
}

/// The language of a file, for its colours: its extension, or its name.
pub(crate) fn language_of(path: &str) -> String {
    let (_, name) = split_path(path);
    let lower = name.to_lowercase();
    match lower.as_str() {
        "dockerfile" | "makefile" => lower,
        ".gitignore" | ".dockerignore" | ".env" | ".editorconfig" => "ini".into(),
        "cargo.lock" => "toml".into(),
        _ => lower.rsplit_once('.').map_or_default(|(_, ext)| ext.to_string()),
    }
}

fn is_document(path: &str) -> bool {
    matches!(language_of(path).as_str(), "md" | "markdown")
}

impl FilePreview {
    #[allow(clippy::too_many_lines, reason = "the parts of the view and their events")]
    pub(super) fn new(
        files: Files,
        code_help: crate::code_help::CodeHelp,
        project: String,
        settings: Arc<Registry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let code = cx.new(|cx| CodeView::new(msg!("files-content"), cx));
        let find = cx.new(|cx| SearchInput::new(msg!("files-find"), msg!("files-find"), window, cx));
        let editor = cx.new(|cx| Editor::new(msg!("files-content"), window, cx));
        nexora_ui::state::observe_events(
            cx,
            &[nexora_core::events::SETTINGS_CHANGED],
            |this: &mut Self, _, cx| {
                // Shown or hidden from another file, or the settings.
                if this.settings.bool(keys::EDITOR_OUTLINE) != this.outline.is_some() {
                    this.read_outline(Duration::ZERO, cx);
                    cx.notify();
                }
                if this.settings.bool(keys::EDITOR_INLINE_BLAME) != this.authors_on {
                    this.read_authors(cx);
                }
                this.follow_choice(cx);
                this.ask_hints(cx);
            },
        );
        nexora_ui::state::observe_events(cx, &[crate::code_help::CODE_CHANGED], Self::on_code_changed);
        cx.on_release(|this, _| this.leave_server()).detach();
        let help_menu = cx.new(|cx| Menu::new(msg!("files-help-menu"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe_in(&editor, window, Self::on_editor),
            cx.on_focus_out(&editor.focus_handle(cx), window, |this: &mut Self, _, _, cx| {
                if this.settings.string(keys::EDITOR_AUTO_SAVE) == "focus" {
                    this.save_changes(cx);
                }
            }),
            cx.subscribe_in(
                &help_menu,
                window,
                |this: &mut Self, _, e: &nexora_widgets::menu::MenuChosen, window, cx| {
                    if !this.on_code_menu(&e.0, window, cx) {
                        this.on_server_menu(e, cx);
                    }
                },
            ),
            cx.subscribe(&code, |_, _, e: &LineActivated, cx| {
                cx.emit(PreviewEvent::Editor(e.0));
            }),
            cx.subscribe(&find, |this: &mut Self, _, e: &Changed, cx| {
                this.code.update(cx, |c, cx| c.find(&e.0, cx));
                cx.notify();
            }),
            cx.subscribe(&find, |this: &mut Self, _, _: &Submitted, cx| this.step(1, cx)),
        ];
        Self {
            files,
            project,
            path: String::new(),
            state: State::Loading,
            text: SharedString::default(),
            code,
            document: None,
            source: false,
            find,
            finding: false,
            outline: None,
            outlining: None,
            blame: None,
            editor,
            editing: None,
            committed: None,
            authors: None,
            authors_on: false,
            reading_authors: None,
            code_help,
            helped: None,
            sending: None,
            found: Vec::new(),
            help_menu,
            coding: super::coding::Coding::default(),
            server_log: None,
            marking: None,
            saving: false,
            conflict: false,
            overwrite: false,
            letter: None,
            favorite: false,
            alone: false,
            at: None,
            restore: None,
            settings,
            block: None,
            clashes: Vec::new(),
            had_clashes: false,
            problems: Vec::new(),
            comparing: None,
            auto_saving: None,
            epoch: 0,
            _subscriptions: subscriptions,
        }
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    /// The line selected, 0 without one.
    pub(super) fn line(&self, cx: &gpui::App) -> u32 {
        if self.editing.is_some() {
            return u32::try_from(self.editor.read(cx).position().0).unwrap_or(0);
        }
        self.code.read(cx).selected_line().unwrap_or(0)
    }

    /// The document drawn again from the text edited.
    fn refresh_document(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            return;
        }
        let text = self.editor.read(cx).text();
        if let Some((document, _)) = &self.document {
            document.update(cx, |d, cx| {
                d.replace(nexora_widgets::markdown::parse(&text), None, cx);
            });
        }
    }

    /// Changes typed and not saved.
    pub(super) fn is_modified(&self, cx: &gpui::App) -> bool {
        self.editing.is_some() && self.editor.read(cx).is_modified()
    }

    /// Shows another file.
    pub(super) fn show(&mut self, path: &str, cx: &mut Context<Self>) {
        self.path = path.to_string();
        self.state = State::Loading;
        self.at = None;
        self.restore = None;
        self.source = false;
        self.forget();
        self.editing = None;
        self.editor.update(cx, |e, cx| {
            e.open("", "", true, &nexora_editor::Format::default(), cx);
        });
        self.leave_server();
        self.found.clear();
        self.committed = None;
        self.block = None;
        self.clashes.clear();
        self.problems.clear();
        self.had_clashes = false;
        self.marking = None;
        self.conflict = false;
        self.overwrite = false;
        self.load(true, cx);
        cx.notify();
    }

    /// Shows a file, the cursor at a line and a column (from 1) when given.
    pub(super) fn show_at(&mut self, path: &str, at: Option<(usize, usize)>, cx: &mut Context<Self>) {
        if path != self.path || matches!(self.state, State::Failed(_)) {
            self.show(path, cx);
        } else if matches!(self.state, State::Ready { .. }) {
            if let Some((line, column)) = at {
                self.go_to(line, column, cx);
            }
            return;
        }
        self.at = at;
    }

    /// Gives back changes not saved once the file shown is read.
    pub(super) fn restore_later(&mut self, text: String) {
        self.restore = Some(text);
    }

    /// The cursor: line and column, from 1.
    pub(super) fn cursor(&self, cx: &gpui::App) -> (usize, usize) {
        if let Some(at) = self.at {
            return at;
        }
        if self.editing.is_some() {
            let (line, column, _) = self.editor.read(cx).position();
            return (line, column);
        }
        (self.line(cx).max(1) as usize, 1)
    }

    /// The text typed and not saved, given back or not yet.
    pub(super) fn unsaved_text(&self, cx: &gpui::App) -> Option<String> {
        if let Some(text) = &self.restore {
            return Some(text.clone());
        }
        self.is_modified(cx).then(|| self.editor.read(cx).text())
    }

    /// The cursor at a line and a column, in the text.
    pub(super) fn go_to(&mut self, line: usize, column: usize, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.source = true;
            self.blame = None;
            self.editor.update(cx, |e, cx| e.go_to(line, column, cx));
            cx.notify();
        }
    }

    /// Gives the focus to the text.
    pub(super) fn focus_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.editor.focus_handle(cx), cx);
    }

    /// Reads the file again: it may have changed on the disk.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.load(false, cx);
    }

    fn load(&mut self, fresh: bool, cx: &mut Context<Self>) {
        self.epoch += 1;
        let epoch = self.epoch;
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let known = match &self.state {
            State::Ready { size, modified, .. } if !fresh => Some((*size, *modified)),
            _ => None,
        };
        let task = cx.background_spawn(async move {
            let preview = files.preview(&project, &path)?;
            let text = matches!(preview.content, Content::Text { .. }) && preview.size <= MAX_EDITABLE;
            let opened = if text {
                files.open(&project, &path).ok()
            } else {
                None
            };
            let format = if opened.is_some() {
                files.format(&project, &path)
            } else {
                nexora_editor::Format::default()
            };
            Ok::<Loaded, AppError>((preview, opened, format))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.epoch != epoch {
                    return;
                }
                match result {
                    Ok((p, ..)) if known == Some((p.size, p.modified)) => return,
                    Ok((preview, opened, format)) => {
                        if let Some(opened) = opened {
                            if !this.edit(&opened, format, fresh, cx) {
                                return;
                            }
                        } else {
                            this.editing = None;
                        }
                        this.ready(preview, fresh, cx);
                        if this.blame.is_some() {
                            this.read_blame(cx);
                        }
                        if let Some(text) = this.restore.take()
                            && this.editing.is_some()
                            && text != this.editor.read(cx).text()
                        {
                            this.editor.update(cx, |e, cx| e.restore(&text, cx));
                        }
                        this.find_clashes(cx);
                        this.find_problems(cx);
                        this.read_outline(Duration::ZERO, cx);
                        this.follow_server(cx);
                        if let Some((line, column)) = this.at.take() {
                            this.go_to(line, column, cx);
                        }
                    }
                    // Gone or unreadable while changed here: the text typed
                    // stays, the user chooses.
                    Err(_) if !fresh && this.is_modified(cx) => this.conflict = true,
                    Err(e) => {
                        this.state = State::Failed(e);
                        this.editing = None;
                        this.forget();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows `opened` in the editor; false when the text typed is kept over
    /// a change on the disk.
    fn edit(
        &mut self,
        opened: &Opened,
        format: nexora_editor::Format,
        fresh: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let language = language_of(&self.path);
        let editing = Editing {
            encoding: opened.encoding,
            stamp: opened.stamp,
            format,
            read_only: opened.read_only,
        };
        let same = self.editing.as_ref().is_some_and(|e| e.stamp == opened.stamp);
        if fresh || self.editing.is_none() {
            self.editor.update(cx, |e, cx| {
                e.open(&opened.text, &language, opened.read_only, &editing.format, cx);
            });
            self.read_committed(cx);
        } else if same {
            return true;
        } else if self.editor.read(cx).is_modified() {
            // Both changed: the user chooses.
            self.conflict = true;
            cx.notify();
            return false;
        } else {
            self.editor.update(cx, |e, cx| e.reload(&opened.text, cx));
        }
        self.editing = Some(editing);
        true
    }

    /// Reads the file as of the last commit, then marks the lines changed.
    fn read_committed(&mut self, cx: &mut Context<Self>) {
        self.committed = None;
        let utf8 = self
            .editing
            .as_ref()
            .is_none_or(|e| matches!(e.encoding, Encoding::Utf8 | Encoding::Utf8Bom));
        if !utf8 {
            return;
        }
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move { files.committed(&project, &asked) });
        cx.spawn(async move |this, cx| {
            let committed = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.path == path {
                    this.committed = committed.map(Arc::new);
                    this.mark_later(cx);
                    this.read_authors(cx);
                }
            });
        })
        .detach();
    }

    /// Marks the lines changed since the last commit, once typing pauses.
    fn mark_later(&mut self, cx: &mut Context<Self>) {
        let Some(committed) = self.committed.clone() else {
            self.editor.update(cx, |e, cx| e.set_marks(Vec::new(), cx));
            return;
        };
        self.marking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let Ok(lines) = this.update(cx, |this, cx| this.editor.read(cx).lines().to_vec()) else {
                return;
            };
            let marks = cx
                .background_spawn(async move { marks_of(&committed, &lines) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.editor.update(cx, |e, cx| e.set_marks(marks, cx));
            });
        }));
    }

    /// Saves once typing pauses, when the settings ask.
    fn save_later(&mut self, cx: &mut Context<Self>) {
        if self.settings.string(keys::EDITOR_AUTO_SAVE) != "delay" {
            return;
        }
        let pause = u64::try_from(self.settings.int(keys::EDITOR_AUTO_SAVE_DELAY)).unwrap_or(1000);
        self.auto_saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(pause)).await;
            let _ = this.update(cx, Self::save_changes);
        }));
    }

    /// Saves the changes, unless the file changed on the disk meanwhile.
    fn save_changes(&mut self, cx: &mut Context<Self>) {
        if self.is_modified(cx) && !self.conflict {
            self.write(true, cx);
        }
    }

    /// Writes the text edited.
    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if self.lays_out_first() && self.is_modified(cx) {
            self.lay_out(true, cx);
        } else {
            self.save_as_is(cx);
        }
    }

    pub(super) fn save_as_is(&mut self, cx: &mut Context<Self>) {
        self.write(false, cx);
    }

    /// Whether its text can be changed.
    pub(super) fn writes(&self, cx: &gpui::App) -> bool {
        self.editing.is_some() && !self.editor.read(cx).is_read_only()
    }

    /// Changes places of its text, not saved.
    pub(super) fn change(&mut self, edits: &[crate::files::PlaceEdit], cx: &mut Context<Self>) {
        self.editor.update(cx, |e, cx| e.apply_edits(edits, cx));
    }

    /// Writes it, by itself (`automatic`) or as asked.
    fn write(&mut self, automatic: bool, cx: &mut Context<Self>) {
        let Some(editing) = &self.editing else { return };
        if editing.read_only || self.saving {
            return;
        }
        let mut format = editing.format;
        if self.settings.bool(keys::EDITOR_TIDY) {
            // Two spaces at the end of a line are a line break in Markdown.
            let markdown = matches!(language_of(&self.path).as_str(), "md" | "mdx" | "markdown");
            format.trim = format.trim.or((!markdown).then_some(true));
            format.final_newline = format.final_newline.or(Some(true));
        }
        self.editor
            .update(cx, |e, cx| e.prepare_save(&format, automatic, cx));
        let text = self.editor.read(cx).text();
        let expected = (!self.overwrite).then_some(editing.stamp);
        let encoding = editing.encoding;
        self.saving = true;
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move {
            let stamp = files.save(&project, &asked, &text, encoding, expected);
            (stamp, text)
        });
        cx.spawn(async move |this, cx| {
            let (result, text) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                if this.path != path {
                    return;
                }
                match result {
                    Ok(stamp) => {
                        if let Some(editing) = &mut this.editing {
                            editing.stamp = stamp;
                        }
                        if let State::Ready { size, modified, .. } = &mut this.state {
                            (*size, *modified) = (stamp.size, stamp.modified);
                        }
                        this.conflict = false;
                        this.overwrite = false;
                        // What was typed while writing is still to save.
                        if this.editor.read(cx).text() == text {
                            this.editor.update(cx, Editor::mark_saved);
                        }
                        this.text = text.into();
                        this.read_authors(cx);
                        this.send_text(cx);
                        this.code_help.saved(&this.project, &this.path);
                    }
                    Err(e) if e.code() == ErrorCode::Conflict => this.conflict = true,
                    Err(e) => crate::views::tasks::detail::failed(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows what the block changed at `line` replaced, or hides it.
    fn show_block(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(committed) = &self.committed else { return };
        let block = block_at(committed, self.editor.read(cx).lines(), line);
        self.block = if self.block == block { None } else { block };
        cx.notify();
    }

    /// The block of the commit put back in the text (Ctrl+Z undoes it).
    fn revert_block(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.block.take() else { return };
        self.editor
            .update(cx, |e, cx| e.replace_lines(block.after, &block.before, cx));
        cx.notify();
    }

    /// The block added to the index (the file saved first).
    fn stage_block(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.block.clone() else { return };
        if self.is_modified(cx) {
            return;
        }
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let task = cx.background_spawn(async move { files.stage_lines(&project, &path, block.after) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(()) => {
                        this.block = None;
                        Toasts::success(msg!("files-blockStaged"), ToastOptions::default(), cx);
                    }
                    Err(e) => crate::views::tasks::detail::failed(&e, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn block_bar(&self, block: &Block, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const SHOWN: usize = 12;
        let (first, last) = (block.after.start + 1, block.after.end.max(block.after.start + 1));
        let title = if block.before.is_empty() {
            msg!("files-blockAdded", from = first, to = last)
        } else if block.after.is_empty() {
            msg!("files-blockRemoved", count = block.before.len())
        } else {
            msg!("files-blockChanged", from = first, to = last)
        };
        let modified = self.is_modified(cx);
        let hidden = block.before.len().saturating_sub(SHOWN);
        div()
            .id("file-block")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(text_px(text::SM.size))
                            .child(t(&title, cx)),
                    )
                    .child(
                        Button::new("file-block-revert", msg!("files-blockRevert"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.revert_block(cx))),
                    )
                    .child(
                        Button::new(
                            "file-block-stage",
                            if modified {
                                msg!("files-blockSaveFirst")
                            } else {
                                msg!("files-blockStage")
                            },
                        )
                        .size(ButtonSize::Sm)
                        .disabled(modified)
                        .on_click(cx.listener(|this, _, _, cx| this.stage_block(cx))),
                    )
                    .child(
                        IconButton::new("file-block-close", IconName::X, msg!("files-blockClose"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.block = None;
                                cx.notify();
                            })),
                    ),
            )
            .when(!block.before.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .font(nexora_ui::fonts::mono())
                        .text_size(text_px(text::SM.size))
                        .bg(theme.palette.git_deleted.alpha(0.12))
                        .children(block.before.iter().take(SHOWN).map(|line| {
                            div().px(px(8.0)).whitespace_nowrap().overflow_hidden().child(
                                if line.is_empty() {
                                    " ".to_string()
                                } else {
                                    line.clone()
                                },
                            )
                        }))
                        .when(hidden > 0, |d| {
                            d.child(
                                div()
                                    .px(px(8.0))
                                    .text_color(theme.palette.text_muted)
                                    .child(t(&msg!("files-blockMore", count = hidden), cx)),
                            )
                        }),
                )
            })
    }

    /// Shows the text on the disk beside the text typed, or hides it.
    fn compare(&mut self, cx: &mut Context<Self>) {
        if self.comparing.take().is_some() {
            cx.notify();
            return;
        }
        let mine = self.editor.read(cx).text();
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move {
            let disk = files
                .open(&project, &asked)
                .map_or_else(|_| String::new(), |o| o.text);
            diff::prepare(vec![compare(&asked, &disk, &mine)], false)
        });
        cx.spawn(async move |this, cx| {
            let prepared = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.path == path && this.conflict {
                    this.comparing = Some(Rc::new(prepared));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The change on the disk replaces the text typed.
    fn take_disk(&mut self, cx: &mut Context<Self>) {
        self.comparing = None;
        self.conflict = false;
        self.editing = None;
        self.load(false, cx);
        cx.notify();
    }

    /// The text typed is kept; the next save writes over the disk.
    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        self.comparing = None;
        self.conflict = false;
        self.overwrite = true;
        cx.notify();
    }

    /// Nothing of the last file is copied or searched.
    fn forget(&mut self) {
        self.text = SharedString::default();
        self.document = None;
        self.finding = false;
        self.blame = None;
        self.outline = None;
        self.outlining = None;
    }

    /// Shows the commit of each line, or the text again.
    fn toggle_blame(&mut self, cx: &mut Context<Self>) {
        if self.blame.take().is_none() {
            self.show_blame(cx);
        }
        cx.notify();
    }

    /// Shows the commit of each line.
    pub(super) fn show_blame(&mut self, cx: &mut Context<Self>) {
        self.finding = false;
        self.read_blame(cx);
        cx.notify();
    }

    /// Reads the commit of each line of the file, as it is on the disk.
    fn read_blame(&mut self, cx: &mut Context<Self>) {
        self.blame = Some(Loading::Busy);
        let (files, project, path) = (self.files.clone(), self.project.clone(), self.path.clone());
        let asked = path.clone();
        let task = cx.background_spawn(async move { files.blame(&project, &asked) });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| {
                // Closed meanwhile, or another file.
                if this.blame.is_none() || this.path != path {
                    return;
                }
                let read = read.map(|(text, ranges)| {
                    Rc::new(Blame::new(&text, ranges.into_iter().map(Into::into).collect()))
                });
                this.blame = Some(match read {
                    Ok(blame) => Loading::Ready(blame),
                    Err(e) => Loading::Failed(e),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn blame_body(read: &Loading<Rc<Blame>>, cx: &Context<Self>) -> AnyElement {
        match read {
            Loading::Idle | Loading::Busy => center(Spinner::new()),
            Loading::Ready(blame) => {
                let this = cx.entity().downgrade();
                blame.render("file-blame-lines", move |hash, _, cx| {
                    let _ = this.update(cx, |_, cx| cx.emit(PreviewEvent::Commit(hash.to_string())));
                })
            }
            Loading::Failed(e) => ErrorState::new("file-blame-error", e)
                .on_retry(cx.listener(|this, _, _, cx| {
                    this.read_blame(cx);
                    cx.notify();
                }))
                .into_any_element(),
        }
    }

    fn ready(&mut self, preview: Preview, fresh: bool, cx: &mut Context<Self>) {
        let mut source = None;
        let body = match preview.content {
            // An empty file opened in the editor is written in it.
            Content::Text { text, .. } if text.is_empty() && self.editing.is_none() => Body::Nothing {
                why: msg!("files-empty"),
                opens: false,
            },
            Content::Text {
                text,
                encoding,
                partial,
            } => {
                source = Some(text);
                Body::Text { encoding, partial }
            }
            Content::Image {
                kind,
                bytes,
                source: drawing,
            } => {
                source = drawing;
                Body::Image(Arc::new(Image::from_bytes(format_of(kind), bytes)))
            }
            Content::TooLarge => Body::Nothing {
                why: msg!("files-imageTooLarge"),
                opens: true,
            },
            Content::Binary => Body::Nothing {
                why: msg!("files-binary"),
                opens: true,
            },
        };
        let text = source.unwrap_or_default();
        // An empty document is written, not read.
        if matches!(body, Body::Text { partial: false, .. }) && is_document(&self.path) && !text.is_empty() {
            let old = self.document.take().filter(|_| !fresh);
            self.document = Some(if let Some((document, scroll)) = old {
                document.update(cx, |d, cx| {
                    d.replace(nexora_widgets::markdown::parse(&text), None, cx);
                });
                (document, scroll)
            } else {
                let scroll = ScrollHandle::new();
                let handle = scroll.clone();
                let document = cx.new(|cx| {
                    Markdown::new(&text, cx)
                        .windowed(handle)
                        .on_link(|url, _, cx| crate::views::github::external::open(url, cx))
                });
                (document, scroll)
            });
        } else {
            self.document = None;
        }
        let language = language_of(&self.path);
        self.code
            .update(cx, |c, cx| c.set_text(&text, &language, fresh, cx));
        self.text = text.into();
        self.state = State::Ready {
            size: preview.size,
            modified: preview.modified,
            body,
        };
    }

    /// The text of the file is on screen.
    pub(super) fn reads_text(&self) -> bool {
        match &self.state {
            State::Ready { body, .. } => match body {
                Body::Text { .. } => self.document.is_none() || self.source,
                Body::Image(_) => self.source,
                Body::Nothing { .. } => false,
            },
            _ => false,
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.code.update(cx, |c, cx| c.step(by, cx));
        cx.notify();
    }

    /// Opens the search in the file, or closes it.
    fn set_finding(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.source = on || self.source;
            if on {
                self.blame = None;
                self.editor.update(cx, |e, cx| e.show_find(window, cx));
            }
            cx.notify();
            return;
        }
        self.finding = on;
        if on {
            self.blame = None;
            // It looks in the text.
            self.source = true;
            window.focus(&self.find.focus_handle(cx), cx);
        } else {
            self.find.update(cx, |f, cx| f.clear(window, cx));
            window.focus(&self.code.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn on_editor(
        &mut self,
        _: &Entity<Editor>,
        e: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            EditorEvent::Save => self.save(cx),
            EditorEvent::MarkClicked(line) => self.show_block(*line, cx),
            EditorEvent::Changed => {
                self.block = None;
                self.find_clashes(cx);
                self.find_problems(cx);
                self.outline_later(cx);
                self.mark_later(cx);
                self.follow_authors(cx);
                self.send_text_soon(cx);
                self.hints_later(cx);
                self.follow_words(cx);
                self.save_later(cx);
                cx.notify();
            }
            EditorEvent::Moved => {
                self.tell_author(cx);
                self.follow_words(cx);
                cx.notify();
            }
            EditorEvent::NoteOpened => self.open_author(cx),
            EditorEvent::ToggleWrap => {
                let on = !self.settings.bool(keys::EDITOR_WORD_WRAP);
                if let Err(e) = self
                    .settings
                    .set(&[(keys::EDITOR_WORD_WRAP, serde_json::json!(on))])
                {
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            }
            EditorEvent::Typed(c) => self.typed(*c, cx),
            EditorEvent::ChoiceShown(row) => self.describe_choice(*row, cx),
            EditorEvent::Chosen(row) => self.take_choice(*row, cx),
            EditorEvent::Rested(pos) => self.tell_name(*pos, cx),
            EditorEvent::Followed => self.find_name(false, cx),
            EditorEvent::MenuAsked(at) => self.open_text_menu(*at, window, cx),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        if self.on_code_key(&event.keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "f" if m.control && !m.alt && !m.shift && !self.text.is_empty() => {
                self.set_finding(true, window, cx);
            }
            "escape" if self.finding => self.set_finding(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let text = if self.editing.is_some() {
            self.editor.read(cx).text()
        } else {
            self.text.to_string()
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        Toasts::success(msg!("files-copied"), ToastOptions::default(), cx);
    }

    #[allow(clippy::too_many_lines, reason = "one row of buttons")]
    fn head(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (folder, name) = split_path(&self.path);
        let button = |id: &'static str, icon, label| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        let star = button(
            "file-favorite",
            IconName::Star,
            if self.favorite {
                msg!("files-unfavorite")
            } else {
                msg!("files-favorite")
            },
        )
        .pressed(self.favorite);
        let star = if self.favorite {
            star.color(theme.palette.warning.into())
        } else {
            star
        };
        let has_text = !self.text.is_empty() || self.editing.is_some();
        let modified = self.is_modified(cx);
        let can_save = modified && !self.saving && self.editing.as_ref().is_some_and(|e| !e.read_only);
        let both = self.document.is_some()
            || (has_text
                && matches!(
                    &self.state,
                    State::Ready {
                        body: Body::Image(_),
                        ..
                    }
                ));
        let this = cx.entity().downgrade();
        let views = both.then(|| {
            SegmentedControl::new(
                "file-source",
                msg!("files-display"),
                vec![
                    Choice::new("rendered", msg!("files-rendered")),
                    Choice::new("source", msg!("files-source")),
                ],
                if self.source { "source" } else { "rendered" },
            )
            .on_change(move |value, _, cx| {
                let source = value.as_ref() == "source";
                let _ = this.update(cx, |this, cx| {
                    this.source = source;
                    this.finding &= source;
                    if !source {
                        this.refresh_document(cx);
                    }
                    cx.notify();
                });
            })
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(44.0))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .when(self.alone, |d| {
                d.child(
                    button("file-back", IconName::ArrowLeft, msg!("files-back"))
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Back))),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Icon::new(icon_of(name))
                            .size(IconSize::Sm)
                            .color(theme.palette.text_muted),
                    )
                    .child(
                        div()
                            .flex_shrink(1.0)
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(nexora_i18n::visible(name).into_owned()),
                    )
                    .when(modified, |d| {
                        d.child(
                            div()
                                .id("file-modified-dot")
                                .flex_none()
                                .size(px(8.0))
                                .rounded_full()
                                .bg(theme.palette.warning)
                                .tooltip(nexora_widgets::tooltip::tooltip(
                                    msg!("files-unsaved"),
                                    Some("ctrl-s"),
                                )),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.text_faint)
                            .child(folder.to_string()),
                    ),
            )
            .children(views.map(|v| div().flex().flex_none().items_center().mr(px(4.0)).child(v)))
            .when(has_text, |d| {
                d.child(
                    button("file-find", IconName::Search, msg!("files-find"))
                        .pressed(self.finding)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.set_finding(!this.finding, window, cx);
                        })),
                )
                .when(self.editing.is_some(), |d| {
                    d.child(
                        button("file-outline", IconName::List, msg!("files-outline-toggle"))
                            .pressed(self.settings.bool(keys::EDITOR_OUTLINE))
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_outline(cx))),
                    )
                })
                .when(self.committed.is_some(), |d| {
                    d.child(
                        button(
                            "file-blame",
                            IconName::GitCommitHorizontal,
                            msg!("files-blame-title"),
                        )
                        .pressed(self.blame.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_blame(cx))),
                    )
                })
                .child(
                    button("file-copy", IconName::Copy, msg!("files-copy"))
                        .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                )
            })
            .child(star.on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Favorite))))
            .when(modified, |d| {
                d.child(
                    Button::new("file-save", msg!("files-save"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Primary)
                        .icon(IconName::Save)
                        .disabled(!can_save)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save(cx);
                            window.focus(&this.editor.focus_handle(cx), cx);
                        })),
                )
            })
            .child(
                button("file-more", IconName::MoreHorizontal, msg!("files-actions"))
                    .no_tooltip()
                    .on_click(cx.listener(|_, e: &gpui::ClickEvent, _, cx| {
                        cx.emit(PreviewEvent::Menu(e.position()));
                    })),
            )
            .child(
                Button::new("file-editor", msg!("files-editor"))
                    .size(ButtonSize::Sm)
                    .icon(IconName::ExternalLink)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let line = if this.reads_text() { this.line(cx) } else { 0 };
                        cx.emit(PreviewEvent::Editor(line));
                    })),
            )
    }

    /// Size, date, encoding and lines.
    fn facts(
        &self,
        size: u64,
        modified: i64,
        body: &Body,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut facts = vec![Format::of(cx).bytes(size)];
        if let Body::Text { encoding, .. } = body {
            facts.push(encoding.name().to_string());
        }
        if let Some(editing) = &self.editing {
            let editor = self.editor.read(cx);
            let (line, column, cursors) = editor.position();
            let indent = editor.indent();
            facts.push(t(&msg!("files-lines", count = editor.lines().len()), cx).to_string());
            facts.push(
                match editor.ending() {
                    LineEnding::Lf => "LF",
                    LineEnding::CrLf => "CRLF",
                }
                .to_string(),
            );
            facts.push(
                t(
                    &if indent.tabs {
                        msg!("files-indentTabs", size = indent.size)
                    } else {
                        msg!("files-indentSpaces", size = indent.size)
                    },
                    cx,
                )
                .to_string(),
            );
            facts.push(t(&msg!("files-position", line = line, column = column), cx).to_string());
            if cursors > 1 {
                facts.push(t(&msg!("files-cursors", count = cursors), cx).to_string());
            }
            if editing.read_only {
                facts.push(t(&msg!("files-readOnly"), cx).to_string());
            }
        } else if !self.text.is_empty() && !matches!(body, Body::Text { partial: true, .. }) {
            let count = self.code.read(cx).line_count();
            facts.push(t(&msg!("files-lines", count = count), cx).to_string());
        }
        let changes = self.letter.map(|_| {
            Button::new("file-changes", msg!("files-showChanges"))
                .size(ButtonSize::Xs)
                .icon(IconName::FileDiff)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Changes)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(28.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .text_size(text_px(text::XS.size))
            .text_color(theme.palette.text_faint)
            .children(facts)
            .when(modified > 0, |d| {
                d.child(RelativeTime::new("file-modified", modified).now(now_millis()))
            })
            .child(div().flex_1())
            .children(self.server_state(cx))
            .children(changes)
    }

    fn conflict_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .bg(theme.palette.warning.alpha(0.12))
            .child(
                Icon::new(IconName::AlertTriangle)
                    .size(IconSize::Sm)
                    .color(theme.palette.warning),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(text_px(text::SM.size))
                    .child(t(&msg!("files-changedOnDisk"), cx)),
            )
            .child(
                Button::new("file-compare", msg!("files-compare"))
                    .size(ButtonSize::Sm)
                    .variant(if self.comparing.is_some() {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.compare(cx))),
            )
            .child(
                Button::new("file-take-disk", msg!("files-takeDisk"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| this.take_disk(cx))),
            )
            .child(
                Button::new("file-keep-mine", msg!("files-keepMine"))
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(|this, _, _, cx| this.keep_mine(cx))),
            )
    }

    fn find_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (at, count) = self.code.read(cx).results();
        let button = |id: &'static str, icon, label| IconButton::new(id, icon, label).size(ButtonSize::Sm);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(div().flex_1().min_w_0().child(self.find.clone()))
            .child(
                div()
                    .px(px(4.0))
                    .text_size(text_px(text::SM.size))
                    .text_color(theme.palette.text_muted)
                    .child(format!("{at}/{count}")),
            )
            .child(
                button("file-find-previous", IconName::ChevronUp, msg!("files-previous"))
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))),
            )
            .child(
                button("file-find-next", IconName::ChevronDown, msg!("files-next"))
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step(1, cx))),
            )
            .child(
                button("file-find-close", IconName::X, msg!("files-findClose"))
                    .on_click(cx.listener(|this, _, window, cx| this.set_finding(false, window, cx))),
            )
    }

    fn body(&self, body: &Body, cx: &Context<Self>) -> AnyElement {
        if let Some(read) = &self.blame {
            return Self::blame_body(read, cx);
        }
        if self.reads_text() {
            if self.editing.is_some() {
                return self.editor.clone().into_any_element();
            }
            return self.code.clone().into_any_element();
        }
        match body {
            Body::Image(image) => div()
                .size_full()
                .p(px(16.0))
                .child(img(image.clone()).size_full().object_fit(ObjectFit::ScaleDown))
                .into_any_element(),
            Body::Text { .. } => {
                let Some((document, scroll)) = &self.document else {
                    return div().into_any_element();
                };
                div()
                    .id(SharedString::from(format!("file-document-{}", self.path)))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .p(px(20.0))
                    .child(document.clone())
                    .into_any_element()
            }
            Body::Nothing { why, opens } => {
                let state = EmptyState::new(IconName::File, why.clone());
                center(if *opens {
                    state.action(
                        Button::new("file-system", msg!("files-openSystem"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::System))),
                    )
                } else {
                    state
                })
            }
        }
    }

    fn failed(&self, error: &AppError, cx: &Context<Self>) -> AnyElement {
        if error.code() == ErrorCode::PathNotFound {
            let state = EmptyState::new(IconName::File, msg!("files-gone"));
            return center(if self.letter.is_some() {
                state.action(
                    Button::new("file-gone-changes", msg!("files-showChanges"))
                        .size(ButtonSize::Sm)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Changes))),
                )
            } else {
                state
            });
        }
        if error.code() == ErrorCode::PathOutsideRoot {
            return center(
                EmptyState::new(IconName::Link, msg!("files-outside"))
                    .description(msg!("files-outsideDescription")),
            );
        }
        ErrorState::new("file-error", error)
            .on_retry(cx.listener(|this, _, _, cx| {
                let path = this.path.clone();
                this.show(&path, cx);
            }))
            .into_any_element()
    }
}

fn center(child: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .child(child)
        .into_any_element()
}

impl Render for FilePreview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let outline = self.outline_panel(&theme, window, cx);
        let view = div()
            .id("file-preview")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .on_key_down(cx.listener(Self::on_key))
            .child(self.head(&theme, cx));
        let content = match &self.state {
            State::Loading => center(Spinner::new()),
            State::Failed(e) => self.failed(e, cx),
            State::Ready { body, .. } => self.body(body, cx),
        };
        let facts = match &self.state {
            State::Ready { size, modified, body } => {
                Some(self.facts(*size, *modified, body, &theme, cx).into_any_element())
            }
            _ => None,
        };
        let partial = self.editing.is_none()
            && matches!(
                &self.state,
                State::Ready {
                    body: Body::Text { partial: true, .. },
                    ..
                }
            );
        view.children(facts)
            .when(partial, |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(16.0))
                        .py(px(6.0))
                        .text_size(text_px(text::XS.size))
                        .text_color(theme.palette.warning)
                        .child(t(&msg!("files-partial"), cx)),
                )
            })
            .when(self.conflict, |d| d.child(self.conflict_bar(&theme, cx)))
            .children(self.clash_bar(&theme, cx))
            .children(self.workflow_bar(&theme, cx))
            .children(self.server_bar(&theme, cx))
            .when_some(self.block.clone(), |d, block| {
                d.child(self.block_bar(&block, &theme, cx))
            })
            .when(self.finding, |d| d.child(self.find_bar(&theme, cx)))
            .child(
                div().flex_1().min_h_0().child(match &self.comparing {
                    Some(prepared) => div()
                        .id("file-comparison")
                        .size_full()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .px(px(16.0))
                                .py(px(4.0))
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.text_muted)
                                .child(div().flex_1().child(t(&msg!("files-diskVersion"), cx)))
                                .child(div().flex_1().child(t(&msg!("files-myVersion"), cx))),
                        )
                        .child(div().flex_1().min_h_0().child(diff::render(
                            "file-comparison-rows",
                            prepared,
                            diff::Layout::Split,
                            &theme,
                        )))
                        .into_any_element(),
                    None => div()
                        .flex()
                        .size_full()
                        .child(div().flex_1().min_w_0().h_full().child(content))
                        .children(outline)
                        .into_any_element(),
                }),
            )
            .children(self.log_panel(&theme, cx))
            .child(nexora_ui::a11y::announcer(self.problem_told(cx)))
            .child(self.help_menu.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_name() {
        for (path, language) in [
            ("src/main.rs", "rs"),
            ("Dockerfile", "dockerfile"),
            (".gitignore", "ini"),
            ("a/README.MD", "md"),
            ("LICENSE", ""),
        ] {
            assert_eq!(language_of(path), language, "{path}");
        }
        assert!(is_document("README.md") && !is_document("a.rs"));
    }

    #[test]
    fn the_block_of_a_mark_is_found() {
        let lines = |text: &str| text.split('\n').map(String::from).collect::<Vec<_>>();
        let committed = "a\nb\nc\nd\n";
        let now = lines("a\nB\nc\nnew\nd\n");
        let changed = block_at(committed, &now, 1).unwrap();
        assert_eq!((changed.before, changed.after), (vec!["b".to_string()], 1..2));
        let added = block_at(committed, &now, 3).unwrap();
        assert_eq!((added.before, added.after), (Vec::new(), 3..4));
        assert_eq!(block_at(committed, &now, 0), None);
        // Removed lines: found from the line before or after them.
        let now = lines("a\nd\n");
        let removed = block_at(committed, &now, 0).unwrap();
        assert_eq!(
            (removed.before, removed.after.clone()),
            (vec!["b".to_string(), "c".to_string()], 1..1)
        );
        assert_eq!(block_at(committed, &now, 1).unwrap().after, 1..1);
    }

    #[test]
    fn the_disk_and_the_text_typed_are_compared() {
        use LineKind::{Added, Context, Deleted};
        let disk = (1..=20)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\r\n")
            + "\r\n";
        let mine = disk
            .replace("line 2\r\n", "line two\r\n")
            .replace("line 4\r\n", "")
            .replace("line 18\r\n", "line 18\r\nnew\r\n");
        let file = compare("a.txt", &disk, &mine);
        assert_eq!((file.additions, file.deletions), (2, 2));
        // Changes close together make one block, far ones another.
        assert_eq!(file.hunks.len(), 2);
        let first = &file.hunks[0];
        assert_eq!(first.header, "@@ -1,7 +1,6 @@");
        let kinds: Vec<LineKind> = first.lines.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            [
                Context, Deleted, Added, Context, Deleted, Context, Context, Context
            ]
        );
        assert_eq!(first.lines[2].text, "line two");
        let second = &file.hunks[1];
        assert_eq!(second.header, "@@ -16,5 +15,6 @@");
        assert_eq!(second.lines.last().unwrap().text, "line 20");
        assert_eq!(compare("a.txt", "same\n", "same\n").hunks, Vec::new());
    }

    #[test]
    fn lines_changed_since_the_commit_are_marked() {
        let lines = |text: &str| text.split('\n').map(ToString::to_string).collect::<Vec<_>>();
        let committed = "a\r\nb\r\nc\r\nd\r\n";
        assert_eq!(marks_of(committed, &lines("a\nb\nc\nd\n")), []);
        assert_eq!(
            marks_of(committed, &lines("a\nB\nc\nnew\nd\n")),
            [(1..2, LineMark::Modified), (3..4, LineMark::Added)]
        );
        assert_eq!(
            marks_of(committed, &lines("a\nB\nB2\nc\nd\n")),
            [(1..2, LineMark::Modified), (2..3, LineMark::Added)]
        );
        assert_eq!(marks_of(committed, &lines("a\nd\n")), [(1..1, LineMark::Removed)]);
    }
}
