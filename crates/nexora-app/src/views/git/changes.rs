//! The Changes part: changed files by section (list or tree), their diff
//! (or the two versions of an image), and the commit form below the list.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, Context, Entity, FontWeight, Image, ImageFormat, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Subscription, Window, div, img, prelude::FluentBuilder, uniform_list,
};
use nexora_git::{DiffOptions, DiffSide, Operation};
use nexora_i18n::{Text, msg};
use nexora_ui::a11y::Accessible;
use nexora_ui::i18n::{Format, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::choice::{Checkbox, Choice, SegmentedControl};
use nexora_widgets::dialog::Confirmation;
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::conflict::{ConflictAction, ConflictView};
use super::diff::{self, Layout, Prepared};
use super::lines::Picked;
use super::model::{
    ChangeItem, LetterTone, Section, TreeRow, after_index_change, items_of, split_path, tone_of, tree_rows,
};
use super::{GitView, Loaded, faint, notify};
use crate::git::{Details, GitService, is_image};

/// The two versions of an image: before, after.
type Images = (Option<Arc<Image>>, Option<Arc<Image>>);

/// The diff shown.
pub(super) struct Shown {
    key: String,
    pub(super) path: String,
    pub(super) section: Section,
    full: bool,
    pub(super) diff: Loaded<(Rc<Prepared>, Option<usize>)>,
    images: Option<Loaded<Images>>,
}

/// What the Changes part remembers.
pub(super) struct State {
    filter: Entity<SearchInput>,
    text: String,
    tree: bool,
    collapsed: HashSet<String>,
    active: Option<String>,
    /// A file to show once the changes are read.
    pub(super) wish: Option<(String, gpui::AnyWindowHandle)>,
    pub(super) shown: Option<Shown>,
    /// The assistants opened, by path: their choices stay while another
    /// file is shown.
    conflicts: HashMap<String, (Entity<ConflictView>, Subscription)>,
    pub(super) picked: Picked,
    layout: Layout,
    pub(super) ignore_whitespace: bool,
}

impl State {
    pub(super) fn new(
        window: &mut Window,
        cx: &mut Context<GitView>,
        subscriptions: &mut Vec<Subscription>,
    ) -> Self {
        let filter =
            cx.new(|cx| SearchInput::new(msg!("git-changes-filter"), msg!("git-changes-filter"), window, cx));
        subscriptions.push(cx.subscribe(&filter, |this: &mut GitView, _, e: &Changed, cx| {
            this.changes.text.clone_from(&e.0);
            cx.notify();
        }));
        Self {
            filter,
            text: String::new(),
            tree: false,
            collapsed: HashSet::new(),
            active: None,
            wish: None,
            shown: None,
            conflicts: HashMap::new(),
            picked: Picked::default(),
            layout: Layout::Unified,
            ignore_whitespace: false,
        }
    }
}

/// A row of the list.
#[derive(Clone, Debug)]
enum Row {
    Section(Section, usize),
    Folder {
        section: Section,
        path: String,
        name: String,
        depth: usize,
        expanded: bool,
    },
    File(usize, usize),
}

/// Files named in the discard confirmation.
const DISCARD_SHOWN: usize = 8;

/// Height of a row of the list.
const ROW: f32 = 26.0;

/// Rows of the list that stay visible above the commit form.
const MIN_ROWS: f32 = 3.0;

pub(super) fn side_of(section: Section) -> DiffSide {
    match section {
        Section::Staged => DiffSide::Staged,
        Section::Untracked => DiffSide::Untracked,
        Section::Conflicts | Section::Changes => DiffSide::Unstaged,
    }
}

fn image(bytes: Option<Vec<u8>>, path: &str) -> Option<Arc<Image>> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    let format = match ext.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        _ => return None,
    };
    bytes.map(|b| Arc::new(Image::from_bytes(format, b)))
}

/// The question asked before `items` lose their changes.
fn discard_question(items: &[ChangeItem]) -> Option<Confirmation> {
    if items.is_empty() {
        return None;
    }
    let count = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let mut spec = Confirmation::new(
        msg!("git-discard-title", count = count),
        msg!("git-discard-confirm"),
    );
    spec.description = Some(msg!("git-discard-description").into());
    spec.consequences = items
        .iter()
        .take(DISCARD_SHOWN)
        .map(|i| {
            if i.section == Section::Untracked {
                msg!("git-discard-untracked", path = i.path.clone()).into()
            } else {
                msg!("git-discard-tracked", path = i.path.clone()).into()
            }
        })
        .collect();
    if items.len() > DISCARD_SHOWN {
        let more = i64::try_from(items.len() - DISCARD_SHOWN).unwrap_or(i64::MAX);
        spec.consequences
            .push(msg!("git-discard-more", count = more).into());
    }
    Some(spec)
}

impl GitView {
    fn items(&self, details: &Details) -> Vec<ChangeItem> {
        items_of(&details.status.entries, &self.changes.text)
    }

    /// After a fresh read: forgets a file that is no longer changed, reads
    /// the diff shown again.
    pub(super) fn changes_loaded(&mut self, details: &Rc<Details>, cx: &mut Context<Self>) {
        let items = items_of(&details.status.entries, "");
        self.changes.conflicts.retain(|path, _| {
            items
                .iter()
                .any(|i| i.section == Section::Conflicts && i.path == *path)
        });
        let rebasing = details.operation == Operation::Rebase;
        for (view, _) in self.changes.conflicts.values() {
            view.update(cx, |v, cx| {
                v.set_rebasing(rebasing);
                v.refresh(cx);
            });
        }
        if let Some((path, window)) = self.changes.wish.take()
            && let Some(item) = items.iter().rev().find(|i| i.path == path).cloned()
        {
            let view = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |v, cx| v.select(&item, window, cx));
                });
            });
            return;
        }
        let Some(active) = self.changes.active.clone() else {
            return;
        };
        if let Some(item) = items.into_iter().find(|i| i.key == active) {
            if item.section != Section::Conflicts {
                let full = self.changes.shown.as_ref().is_some_and(|s| s.full);
                self.load_diff(&item, full, false, cx);
            }
        } else {
            self.changes.active = None;
            self.changes.shown = None;
        }
    }

    fn select(&mut self, item: &ChangeItem, window: &mut Window, cx: &mut Context<Self>) {
        self.changes.active = Some(item.key.clone());
        self.changes.picked = Picked::default();
        if item.section == Section::Conflicts {
            self.changes.shown = None;
            self.open_conflict(&item.path, window, cx);
        } else {
            self.load_diff(item, false, true, cx);
        }
        cx.notify();
    }

    /// Opens the assistant of a file in conflict, once.
    fn open_conflict(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.changes.conflicts.contains_key(path) {
            return;
        }
        let rebasing = self
            .details
            .ready()
            .is_some_and(|d| d.operation == Operation::Rebase);
        let (service, id, file) = (self.service.clone(), self.id.clone(), path.to_string());
        let view = cx.new(|cx| {
            let mut view = ConflictView::new(service, id, file, window, cx);
            view.set_rebasing(rebasing);
            view
        });
        let file = path.to_string();
        let subscription = cx.subscribe_in(
            &view,
            window,
            move |this: &mut Self, view, action: &ConflictAction, window, cx| {
                this.conflict_action(&file, view, action.clone(), window, cx);
            },
        );
        self.changes
            .conflicts
            .insert(path.to_string(), (view, subscription));
    }

    fn conflict_action(
        &mut self,
        path: &str,
        view: &Entity<ConflictView>,
        action: ConflictAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, ConflictAction::OpenEditor) && self.service.integrated_editor() {
            crate::shell::open_in_files(&self.id, path.to_string(), None, window, cx);
            return;
        }
        let file = path.to_string();
        // Whether the file is resolved.
        let work = move |s: &GitService, id: &str| match &action {
            ConflictAction::Keep(side) => s.resolve_conflict(id, &file, *side).map(|()| true),
            ConflictAction::Save { before, after } => {
                s.save_resolution(id, &file, before, after).map(|()| true)
            }
            ConflictAction::OpenEditor => s.open_in_editor(id, &file).map(|()| false),
        };
        view.update(cx, |v, cx| v.set_busy(true, cx));
        let (view, path) = (view.clone(), path.to_string());
        self.work(window, cx, work, move |this, result, window, cx| {
            view.update(cx, |v, cx| v.set_busy(false, cx));
            match result {
                Ok(true) => this.next_conflict(&path, window, cx),
                Ok(false) => {}
                // No external editor: the built-in one.
                Err(e) if e.code() == nexora_core::ErrorCode::EditorNotFound => {
                    crate::shell::open_in_files(&this.id, path, None, window, cx);
                }
                Err(e) => {
                    // The file may have changed on the disk.
                    view.update(cx, ConflictView::refresh);
                    notify(Err(e), None, cx);
                }
            }
        });
    }

    /// Shows another file in conflict once `done` is resolved, if it is
    /// still the one shown.
    fn next_conflict(&mut self, done: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = format!("{}:{done}", Section::Conflicts.id());
        if self.changes.active.as_ref() != Some(&key) {
            return;
        }
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let next = items_of(&details.status.entries, "")
            .into_iter()
            .find(|i| i.section == Section::Conflicts && i.path != done);
        if let Some(next) = next {
            self.select(&next, window, cx);
        }
    }

    /// The assistant of the file shown, when it is in conflict.
    fn active_conflict(&self) -> Option<Entity<ConflictView>> {
        let path = self
            .changes
            .active
            .as_deref()?
            .strip_prefix(Section::Conflicts.id())?
            .strip_prefix(':')?;
        self.changes.conflicts.get(path).map(|(view, _)| view.clone())
    }

    /// Reads the diff of `item` (`fresh`: shows a spinner meanwhile).
    fn load_diff(&mut self, item: &ChangeItem, full: bool, fresh: bool, cx: &mut Context<Self>) {
        let side = side_of(item.section);
        let is_img = is_image(&item.path);
        let keep = self.changes.shown.take().filter(|s| !fresh && s.key == item.key);
        let (diff, images) = match keep {
            Some(s) => (s.diff, s.images),
            None => (Loaded::Loading, is_img.then_some(Loaded::Loading)),
        };
        self.changes.shown = Some(Shown {
            key: item.key.clone(),
            path: item.path.clone(),
            section: item.section,
            full,
            diff,
            images,
        });
        let options = DiffOptions {
            path: item.path.clone(),
            side,
            ignore_whitespace: self.changes.ignore_whitespace,
            full,
        };
        let (service, id, key, path) = (
            self.service.clone(),
            self.id.clone(),
            item.key.clone(),
            item.path.clone(),
        );
        let staged = item.section == Section::Staged;
        let task = cx.background_spawn(async move {
            let diff = service.diff(&id, &options);
            let images = is_img.then(|| service.images(&id, &path, staged));
            (diff, images)
        });
        cx.spawn(async move |this, cx| {
            let (diff, images) = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(shown) = this.changes.shown.as_mut().filter(|s| s.key == key) else {
                    return;
                };
                shown.diff = match diff {
                    Ok(d) => {
                        // The lines chosen are those of the diff that was shown.
                        let same = matches!(&shown.diff, Loaded::Ready((p, _))
                            if p.files().first().is_some_and(|f| f.hunks == d.file.hunks));
                        if !same {
                            this.changes.picked = Picked::default();
                        }
                        let too_large = d.too_large.then_some(d.size);
                        Loaded::Ready((Rc::new(diff::prepare(vec![d.file], false)), too_large))
                    }
                    Err(e) => Loaded::Failed(e),
                };
                shown.images = images.map(|r| match r {
                    Ok((before, after)) => {
                        Loaded::Ready((image(before, &shown.path), image(after, &shown.path)))
                    }
                    Err(e) => Loaded::Failed(e),
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn reload_shown(&mut self, full: bool, cx: &mut Context<Self>) {
        self.read_shown(full, true, cx);
    }

    /// Reads the diff shown again, which stays on screen meanwhile.
    pub(super) fn refresh_shown(&mut self, cx: &mut Context<Self>) {
        let full = self.changes.shown.as_ref().is_some_and(|s| s.full);
        self.read_shown(full, false, cx);
    }

    fn read_shown(&mut self, full: bool, fresh: bool, cx: &mut Context<Self>) {
        let Some(details) = self.details.ready().cloned() else {
            return;
        };
        let Some(active) = self.changes.active.clone() else {
            return;
        };
        if let Some(item) = self.items(&details).into_iter().find(|i| i.key == active) {
            self.load_diff(&item, full, fresh, cx);
        }
    }

    fn stage(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.change_index(Some(paths), true, window, cx);
    }

    fn unstage(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.change_index(Some(paths), false, window, cx);
    }

    /// Stages or unstages `paths` (stages everything when `None`). The list
    /// shows it at once; git is read again when it is done, which also puts
    /// the files back if it failed.
    fn change_index(
        &mut self,
        paths: Option<Vec<String>>,
        stage: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(details) = self.details.ready() {
            let mut details = Details::clone(details);
            details.status.entries = after_index_change(&details.status.entries, paths.as_deref(), stage);
            let details = Rc::new(details);
            self.details = Loaded::Ready(details.clone());
            self.changes_loaded(&details, cx);
        }
        self.index.running += 1;
        self.index.epoch += 1;
        self.index.provisional = true;
        self.work(
            window,
            cx,
            move |s, id| match (paths, stage) {
                (None, _) => s.stage_all(id),
                (Some(paths), true) => s.stage(id, &paths),
                (Some(paths), false) => s.unstage(id, &paths),
            },
            |this, result, _, cx| {
                this.index.running -= 1;
                notify(result, None, cx);
                // A read already waiting is done after the change.
                if !this.loading {
                    this.load(cx);
                }
            },
        );
        cx.notify();
    }

    /// Gives up every change but the conflicts, staged or not and whatever
    /// the filter shows, after the confirmation.
    pub(super) fn ask_discard_all(&mut self, details: &Details, window: &mut Window, cx: &mut Context<Self>) {
        let mut items = items_of(&details.status.entries, "");
        items.retain(|i| i.section != Section::Conflicts);
        let mut seen = HashSet::new();
        items.retain(|i| seen.insert(i.path.clone()));
        if let Some(spec) = discard_question(&items) {
            self.confirm(spec, window, cx, |this, _, window, cx| {
                this.act(window, cx, GitService::discard_all, None);
            });
        }
    }

    /// Asks before throwing changes away: tracked files lose them (a copy
    /// is kept), untracked files go to the recycle bin.
    fn ask_discard(&mut self, items: &[ChangeItem], window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = discard_question(items) else {
            return;
        };
        let (untracked, tracked): (Vec<&ChangeItem>, Vec<&ChangeItem>) =
            items.iter().partition(|i| i.section == Section::Untracked);
        let tracked: Vec<String> = tracked.iter().map(|i| i.path.clone()).collect();
        let untracked: Vec<String> = untracked.iter().map(|i| i.path.clone()).collect();
        self.confirm(spec, window, cx, move |this, _, window, cx| {
            this.act(
                window,
                cx,
                move |s, id| s.discard(id, &tracked, &untracked, false),
                None,
            );
        });
    }

    fn rows(&self, items: &[ChangeItem]) -> Vec<Row> {
        let mut rows = Vec::new();
        for section in Section::ALL {
            let indexes: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.section == section)
                .map(|(n, _)| n)
                .collect();
            if indexes.is_empty() {
                continue;
            }
            rows.push(Row::Section(section, indexes.len()));
            if self.changes.collapsed.contains(section.id()) {
                continue;
            }
            if self.changes.tree {
                let refs: Vec<&ChangeItem> = indexes.iter().map(|&i| &items[i]).collect();
                let collapsed: HashSet<String> = self
                    .changes
                    .collapsed
                    .iter()
                    .filter_map(|k| k.strip_prefix(&format!("{}:", section.id())).map(str::to_string))
                    .collect();
                for row in tree_rows(&refs, &indexes, &collapsed) {
                    rows.push(match row {
                        TreeRow::Folder {
                            path,
                            name,
                            depth,
                            expanded,
                        } => Row::Folder {
                            section,
                            path,
                            name,
                            depth: depth + 1,
                            expanded,
                        },
                        TreeRow::File { item, depth } => Row::File(item, depth + 1),
                    });
                }
            } else {
                rows.extend(indexes.into_iter().map(|i| Row::File(i, 1)));
            }
        }
        rows
    }

    #[allow(clippy::too_many_lines, reason = "one row of each kind")]
    fn row(
        &self,
        row: &Row,
        items: &Rc<Vec<ChangeItem>>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = |id: SharedString, depth: usize| {
            div()
                .id(id)
                .h(px(ROW))
                .w_full()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pl(px(
                    8.0 + 14.0 * f32::from(u16::try_from(depth).unwrap_or(u16::MAX))
                ))
                .pr(px(6.0))
                .text_size(text_px(text::XS.size))
                .border_b_1()
                .border_color(theme.palette.border)
                .cursor_pointer()
                .hover(|s| s.bg(theme.palette.surface_hover))
        };
        match row {
            Row::Section(section, count) => {
                let section = *section;
                let open = !self.changes.collapsed.contains(section.id());
                let name = match section {
                    Section::Conflicts => msg!("git-changes-sections-conflicts"),
                    Section::Staged => msg!("git-changes-sections-staged"),
                    Section::Changes => msg!("git-changes-sections-changes"),
                    Section::Untracked => msg!("git-changes-sections-untracked"),
                };
                let label = t(&name, cx);
                let paths: Vec<String> = items
                    .iter()
                    .filter(|i| i.section == section)
                    .map(|i| i.path.clone())
                    .collect();
                let action = if section == Section::Staged {
                    IconButton::new(
                        SharedString::from(format!("git-unstage-{}", section.id())),
                        IconName::Minus,
                        msg!("git-changes-unstageAll"),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.unstage(paths.clone(), window, cx);
                    }))
                } else {
                    IconButton::new(
                        SharedString::from(format!("git-stage-{}", section.id())),
                        IconName::Plus,
                        msg!("git-changes-stageSection", section = label.to_string()),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.stage(paths.clone(), window, cx);
                    }))
                };
                base(format!("git-section-{}", section.id()).into(), 0)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.palette.text_muted)
                    .child(nexora_widgets::Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
                    .child(div().flex_1().child(label))
                    .child(faint(count.to_string(), theme))
                    .child(action)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let key = section.id().to_string();
                        if !this.changes.collapsed.remove(&key) {
                            this.changes.collapsed.insert(key);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            }
            Row::Folder {
                section,
                path,
                name,
                depth,
                expanded,
            } => {
                let key = format!("{}:{path}", section.id());
                base(format!("git-folder-{key}").into(), *depth)
                    .text_color(theme.palette.text_muted)
                    .child(nexora_widgets::Icon::new(if *expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    }))
                    .child(nexora_widgets::Icon::new(IconName::Folder))
                    .child(div().flex_1().truncate().child(name.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.changes.collapsed.remove(&key) {
                            this.changes.collapsed.insert(key.clone());
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            }
            Row::File(index, depth) => {
                let item = items[*index].clone();
                let active = self.changes.active.as_deref() == Some(item.key.as_str());
                let (dir, name) = split_path(&item.path);
                let color = match tone_of(item.letter) {
                    LetterTone::Added => theme.palette.git_added,
                    LetterTone::Modified => theme.palette.git_modified,
                    LetterTone::Deleted => theme.palette.git_deleted,
                    LetterTone::Renamed => theme.palette.git_renamed,
                    LetterTone::Conflict => theme.palette.git_conflict,
                };
                let stage_id = SharedString::from(format!("git-file-action-{}", item.key));
                let discard_id = SharedString::from(format!("git-file-discard-{}", item.key));
                let menu_id = SharedString::from(format!("git-file-menu-{}", item.key));
                let (menu_path, conflict) = (item.path.clone(), item.section == Section::Conflicts);
                let path = vec![item.path.clone()];
                let action = if item.section == Section::Staged {
                    IconButton::new(
                        stage_id,
                        IconName::Minus,
                        msg!("git-changes-unstageFile", path = item.path.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| this.unstage(path.clone(), window, cx)))
                } else {
                    IconButton::new(
                        stage_id,
                        IconName::Plus,
                        msg!("git-changes-stageFile", path = item.path.clone()),
                    )
                    .size(ButtonSize::Xs)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| this.stage(path.clone(), window, cx)))
                };
                let discarded = item.clone();
                let selected = item.clone();
                let chosen = item.clone();
                base(format!("git-file-{}", item.key).into(), *depth)
                    .accessible(Role::ListItem, item.path.clone())
                    .aria_selected(active)
                    .tab_index(0)
                    .focus_visible(|s| s.border_color(theme.focus_ring()))
                    .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            this.select(&chosen, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .when(active, |d| d.bg(theme.accent_subtle()))
                    .child(
                        div()
                            .w(px(12.0))
                            .flex_none()
                            .font_weight(FontWeight::BOLD)
                            .text_color(color)
                            .child(item.letter.to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(theme.palette.text)
                                    .child(name.to_string()),
                            )
                            .when(!self.changes.tree && !dir.is_empty(), |d| {
                                d.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(theme.palette.text_faint)
                                        .child(dir.to_string()),
                                )
                            }),
                    )
                    .when(
                        item.section != Section::Staged && item.section != Section::Conflicts,
                        |d| {
                            d.child(
                                IconButton::new(
                                    discard_id,
                                    IconName::Undo2,
                                    msg!("git-changes-discardFile", path = item.path.clone()),
                                )
                                .size(ButtonSize::Xs)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.ask_discard(std::slice::from_ref(&discarded), window, cx);
                                    },
                                )),
                            )
                        },
                    )
                    .when(item.section != Section::Staged, |d| {
                        d.child(
                            IconButton::new(
                                menu_id,
                                IconName::MoreHorizontal,
                                msg!("git-changes-actions", path = item.path.clone()),
                            )
                            // The menu opens where the tooltip would show: its name stays for screen readers.
                            .no_tooltip()
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.open_file_menu(&menu_path, conflict, window, cx);
                            })),
                        )
                    })
                    .child(action)
                    .on_click(cx.listener(move |this, _, window, cx| this.select(&selected, window, cx)))
                    .into_any_element()
            }
        }
    }

    fn list(&self, details: &Details, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let items = Rc::new(self.items(details));
        let rows = self.rows(&items);
        if details.status.entries.is_empty() {
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(EmptyState::new(IconName::CircleCheck, msg!("git-changes-clean")))
                .into_any_element();
        }
        let _ = theme;
        let count = rows.len();
        let rows = Rc::new(rows);
        // Built on every call: the list calls again to measure a row.
        let list = uniform_list(
            "git-changes",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let theme = cx.global::<Theme>().clone();
                range
                    .map(|i| this.row(&rows[i], &items, &theme, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .scrollbar()
        .into_any_element();
        // A long message never hides the files.
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(ROW * MIN_ROWS))
            .child(list)
            .into_any_element()
    }

    fn toolbar(&self, details: &Details, cx: &mut Context<Self>) -> AnyElement {
        let tree = self.changes.tree;
        let changed = details
            .status
            .entries
            .iter()
            .any(|e| e.unstaged() || e.kind == nexora_git::EntryKind::Untracked);
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .p(px(8.0))
            .child(div().flex_1().child(self.changes.filter.clone()))
            .child(
                IconButton::new(
                    "git-changes-layout",
                    if tree { IconName::Rows2 } else { IconName::Folder },
                    if tree {
                        msg!("git-changes-asList")
                    } else {
                        msg!("git-changes-asTree")
                    },
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.changes.tree = !this.changes.tree;
                    cx.notify();
                })),
            )
            .child(
                IconButton::new(
                    "git-stage-all",
                    IconName::Plus,
                    msg!("git-changes-stageEverything"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(!changed)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.change_index(None, true, window, cx);
                })),
            )
            .into_any_element()
    }

    pub(super) fn changes_layout(&self) -> Layout {
        self.changes.layout
    }

    fn diff_toolbar(&self, shown: &Shown, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let other = this.clone();
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(text_px(text::XS.size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(shown.path.clone()),
            )
            .child({
                let path = shown.path.clone();
                IconButton::new("git-file-history", IconName::History, msg!("git-changes-history"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.history_of(path.clone(), window, cx)),
                    )
            })
            .child(
                Checkbox::new(
                    "git-ignore-whitespace",
                    msg!("git-diff-ignoreWhitespace"),
                    self.changes.ignore_whitespace,
                )
                .on_change(move |on, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.changes.ignore_whitespace = on;
                        this.reload_shown(false, cx);
                    });
                }),
            )
            .child(
                SegmentedControl::new(
                    "git-diff-layout",
                    msg!("git-diff-layout"),
                    vec![
                        Choice::new("unified", msg!("git-diff-unified")),
                        Choice::new("split", msg!("git-diff-split")),
                    ],
                    match self.changes.layout {
                        Layout::Unified => "unified",
                        Layout::Split => "split",
                    },
                )
                .on_change(move |value, _, cx| {
                    let _ = other.update(cx, |this, cx| {
                        this.changes.layout = if value.as_ref() == "split" {
                            Layout::Split
                        } else {
                            Layout::Unified
                        };
                        cx.notify();
                    });
                }),
            )
            .into_any_element()
    }

    fn images(images: &Loaded<Images>, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (before, after) = match images {
            Loaded::Loading => return div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => return ErrorState::new("git-images-error", e).into_any_element(),
            Loaded::Ready(v) => v.clone(),
        };
        let side = |label: Text, image: Option<Arc<Image>>, cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(6.0))
                .child(faint(nexora_ui::i18n::text(&label, cx), theme))
                .child(match image {
                    Some(image) => div()
                        .h(px(240.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(theme.palette.border)
                        .bg(theme.palette.bg_subtle)
                        .child(img(image).size_full().object_fit(ObjectFit::Contain))
                        .into_any_element(),
                    None => faint(t(&msg!("git-diff-noImage"), cx), theme).into_any_element(),
                })
        };
        div()
            .flex()
            .gap(px(12.0))
            .p(px(12.0))
            .border_b_1()
            .border_color(theme.palette.border)
            .child(side(msg!("git-diff-before").into(), before, cx))
            .child(side(msg!("git-diff-after").into(), after, cx))
            .into_any_element()
    }

    fn diff_pane(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if let Some(view) = self.active_conflict() {
            return view.into_any_element();
        }
        let Some(shown) = &self.changes.shown else {
            return div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::FileDiff, msg!("git-view-pickFile")))
                .into_any_element();
        };
        let body = match &shown.diff {
            Loaded::Loading => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
            Loaded::Failed(e) => ErrorState::new("git-diff-error", e)
                .on_retry(cx.listener(|this, _, _, cx| this.reload_shown(false, cx)))
                .into_any_element(),
            Loaded::Ready((_, Some(size))) => {
                let size = Format::of(cx).bytes(u64::try_from(*size).unwrap_or(u64::MAX));
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .p(px(16.0))
                    .child(faint(t(&msg!("git-diff-tooLarge", size = size), cx), theme))
                    .child(
                        Button::new("git-diff-full", msg!("git-diff-showAnyway"))
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.reload_shown(true, cx))),
                    )
                    .into_any_element()
            }
            Loaded::Ready((prepared, None)) => diff::render_with(
                "git-diff-lines",
                prepared,
                self.changes.layout,
                self.picking(cx),
                theme,
            ),
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .child(self.diff_toolbar(shown, theme, cx))
            .when_some(shown.images.as_ref(), |d, images| {
                d.child(Self::images(images, theme, cx))
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    // Over the diff: choosing a line moves no other line.
                    .children(self.lines_bar(theme, cx)),
            )
            .into_any_element()
    }

    pub(super) fn render_changes(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .w(px(380.0))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .border_r_1()
                    .border_color(theme.palette.border)
                    .children(self.changes_sidebar(details, theme, window, cx)),
            )
            .child(self.changes_main(details, theme, cx))
            .into_any_element()
    }

    /// The left column of the changes: toolbar, files, commit form.
    pub(super) fn changes_sidebar(
        &mut self,
        details: &Rc<Details>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        vec![
            self.toolbar(details, cx),
            self.list(details, theme, cx),
            self.render_commit(details, theme, window, cx),
        ]
    }

    /// The right part of the changes: the diff of the file shown; in the
    /// GitHub Desktop layout, "No local changes" when there are none.
    pub(super) fn changes_main(
        &self,
        details: &Details,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.desktop_layout && details.status.entries.is_empty() {
            return self.no_local_changes(details, theme, cx);
        }
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .child(self.diff_pane(theme, cx))
            .into_any_element()
    }
}
