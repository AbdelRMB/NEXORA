//! The right side of the code: the home page of the repository, a file
//! (its content, its blame, its history) or the history of the repository.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AppContext, ClickEvent, Context, Entity, EventEmitter, FontWeight, Image, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, Render, StatefulInteractiveElement, Styled, StyledImage,
    Subscription, Window, div, img, prelude::FluentBuilder, uniform_list,
};
use nexora_core::AppError;
use nexora_files::{Content, Encoding};
use nexora_github::{
    ACCOUNT_CHANGED, Attention, BlameRange, EntryKind, FileChange, PullCommit, TreeEntry, Watch, time_millis,
};
use nexora_i18n::{Msg, Text, format, msg};
use nexora_ui::i18n::{language, t};
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::code_view::CodeView;
use nexora_widgets::data::RelativeTime;
use nexora_widgets::feedback::{Badge, EmptyState, ErrorState, Spinner, Tag, Tone};
use nexora_widgets::markdown::Markdown;
use nexora_widgets::menu::{Menu, MenuChosen, MenuEntry, MenuItem};
use nexora_widgets::navigation::{TabItem, Tabs, TabsVariant};
use nexora_widgets::scroll::Scrollable as _;
use nexora_widgets::toast::{ToastOptions, Toasts};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, IconSize};

use super::super::conversation::{Loading, markdown};
use super::super::external;
use super::commit::{CommitClosed, CommitDialog, Proposal};
use super::edit::{EditClosed, FileEdit, Original};
use super::{At, CodeOpened, row_id};
use crate::github::{CodeCommit, GitHubService, RepoHome};
use crate::views::files::{format_of, language_of};
use crate::views::git::model::split_path;

/// Height of a line of the blame.
const ROW: f32 = 20.0;
/// Characters drawn of a line of the blame.
const MAX_CHARS: usize = 500;
/// Languages, releases and contributors shown on the home page.
const MAX_LANGUAGES: usize = 6;
const MAX_RELEASES: usize = 3;
const MAX_CONTRIBUTORS: usize = 12;

/// Browse the repository in this commit.
#[derive(Clone, Debug)]
pub struct BrowseCommit(pub String);

/// A commit was made here; the file to show in it.
#[derive(Clone, Debug)]
pub struct Committed {
    /// Its branch.
    pub branch: String,
    /// Its hash.
    pub sha: String,
    /// The file changed; none when it was deleted.
    pub path: Option<String>,
    /// A pull request was opened for it.
    pub pull: bool,
}

/// The part of a file, or of the repository, shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Content,
    Blame,
    History,
}

impl Part {
    const fn key(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Blame => "blame",
            Self::History => "history",
        }
    }

    fn parse(key: &str) -> Self {
        match key {
            "blame" => Self::Blame,
            "history" => Self::History,
            _ => Self::Content,
        }
    }
}

/// What a file shows.
enum Body {
    Text { partial: bool },
    Document(Entity<Markdown>),
    Image(Arc<Image>),
    Nothing(Msg),
}

/// A line of the blame: the range it starts, if any, and its text.
struct BlameLine {
    starts: Option<usize>,
    text: String,
}

/// The blame of a file.
struct Blame {
    ranges: Vec<BlameRange>,
    lines: Vec<BlameLine>,
}

/// Puts each range at its first line.
fn blame_lines(text: &str, ranges: &[BlameRange]) -> Vec<BlameLine> {
    let mut next = ranges.iter().enumerate().peekable();
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
            BlameLine {
                starts: next.next_if(|(_, r)| r.start <= number).map(|(at, _)| at),
                text: line
                    .chars()
                    .take(MAX_CHARS)
                    .collect::<String>()
                    .replace('\t', "    "),
            }
        })
        .collect()
}

/// What the account is told of a repository.
const fn watch_label(watch: Watch) -> Msg {
    match watch {
        Watch::Participating => msg!("github-watch-participating"),
        Watch::All => msg!("github-watch-all"),
        Watch::Ignored => msg!("github-watch-ignored"),
    }
}

/// The share of each language, in percent; the small ones are left out.
fn shares(languages: &[(String, u64)]) -> Vec<(&str, f64)> {
    let total: u64 = languages.iter().map(|(_, bytes)| bytes).sum();
    #[allow(clippy::cast_precision_loss, reason = "a share to one decimal")]
    let share = |bytes: u64| bytes as f64 * 100.0 / total.max(1) as f64;
    languages
        .iter()
        .take(MAX_LANGUAGES)
        .map(|(name, bytes)| (name.as_str(), share(*bytes)))
        .filter(|(_, share)| *share >= 0.1)
        .collect()
}

/// The home page or the file chosen.
pub struct CodePage {
    github: GitHubService,
    project: String,
    /// What is shown; none before the first choice.
    opened: Option<CodeOpened>,
    part: Part,
    home: Loading<Box<RepoHome>>,
    readme: Option<Entity<Markdown>>,
    /// The star and the notifications of the account; none until read.
    attention: Option<Attention>,
    watching: Entity<Menu>,
    file: Loading<Body>,
    /// The text of the file, for its blame and to copy it.
    source: String,
    /// How it is written, when the whole of it can be edited.
    encoding: Option<Encoding>,
    code: Entity<CodeView>,
    blame: Loading<Rc<Blame>>,
    history: Loading<Vec<PullCommit>>,
    /// Raised by each choice: what was asked before is ignored.
    reading: u64,
    saving: bool,
    /// The file being written.
    editing: Option<(Entity<FileEdit>, Subscription)>,
    /// The deletion being confirmed.
    deleting: Option<(Entity<CommitDialog>, Subscription)>,
}

impl std::fmt::Debug for CodePage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodePage")
            .field("project", &self.project)
            .field("opened", &self.opened)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<BrowseCommit> for CodePage {}
impl EventEmitter<Committed> for CodePage {}

impl CodePage {
    /// Nothing chosen yet.
    pub fn new(github: GitHubService, project: String, cx: &mut Context<Self>) -> Self {
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            this.reading += 1;
            this.opened = None;
            this.source.clear();
            cx.notify();
        });
        let watching = cx.new(|cx| Menu::new(msg!("github-watch"), Vec::new(), cx));
        cx.subscribe(&watching, |this: &mut Self, _, e: &MenuChosen, cx| {
            if let Some(level) = Watch::ALL.into_iter().find(|w| w.as_str() == e.0.as_ref()) {
                this.attend(None, Some(level), cx);
            }
        })
        .detach();
        Self {
            github,
            project,
            opened: None,
            part: Part::Content,
            home: Loading::Idle,
            readme: None,
            attention: None,
            watching,
            file: Loading::Idle,
            source: String::new(),
            encoding: None,
            code: cx.new(|cx| CodeView::new(msg!("github-code-content"), cx)),
            blame: Loading::Idle,
            history: Loading::Idle,
            reading: 0,
            saving: false,
            editing: None,
            deleting: None,
        }
    }

    /// A file is being written, and what was typed is not committed.
    pub fn is_changed(&self, cx: &gpui::App) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|(e, _)| e.read(cx).is_changed(cx))
    }

    /// Opens the editor on a new file of `at`.
    pub fn create(&mut self, at: At, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_changed(cx) {
            self.edit_on(at, None, window, cx);
        }
    }

    /// Opens the editor on the file shown.
    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry().cloned() else {
            return;
        };
        let original = Original {
            entry,
            text: self.encoding.map(|encoding| (self.source.clone(), encoding)),
        };
        self.edit_on(self.at(), Some(original), window, cx);
    }

    fn edit_on(&mut self, at: At, original: Option<Original>, window: &mut Window, cx: &mut Context<Self>) {
        let (github, project) = (self.github.clone(), self.project.clone());
        let edit = cx.new(|cx| FileEdit::new(github, project, at, original, window, cx));
        let done = cx.subscribe(&edit, |this: &mut Self, _, closed: &EditClosed, cx| {
            this.editing = None;
            match closed {
                EditClosed::Left(Some(next)) => this.show(next.clone(), cx),
                EditClosed::Left(None) => {}
                EditClosed::Committed(made, path) => Self::committed(made, Some(path.clone()), cx),
            }
            cx.notify();
        });
        self.editing = Some((edit, done));
        cx.notify();
    }

    /// Asks to confirm the deletion of the file shown.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.entry().map(|e| e.path.clone()) else {
            return;
        };
        let message = msg!(
            "github-edit-deleteMessage",
            name = split_path(&path).1.to_string()
        );
        let what = Proposal {
            at: self.at(),
            title: t(&message, cx).to_string(),
            changes: vec![FileChange::Delete { path }],
            new_path: None,
        };
        let (github, project) = (self.github.clone(), self.project.clone());
        let dialog = cx.new(|cx| CommitDialog::new(github, project, what, window, cx));
        let done = cx.subscribe(&dialog, |this: &mut Self, _, closed: &CommitClosed, cx| {
            this.deleting = None;
            if let Some(made) = &closed.0 {
                Self::committed(made, None, cx);
            }
            cx.notify();
        });
        self.deleting = Some((dialog, done));
        cx.notify();
    }

    /// Says what was done on GitHub.
    fn committed(made: &CodeCommit, path: Option<String>, cx: &mut Context<Self>) {
        let branch = made.branch.clone();
        match &made.pull {
            None => {
                let done = msg!("github-edit-committed", branch = branch.clone());
                Toasts::success(done, ToastOptions::default(), cx);
            }
            Some(Ok(number)) => {
                let done = msg!(
                    "github-edit-pullOpened",
                    branch = branch.clone(),
                    number = number.to_string()
                );
                Toasts::success(done, ToastOptions::default(), cx);
            }
            Some(Err(e)) => {
                tracing::warn!(error = %e, "pull request not opened");
                let done = msg!("github-edit-pullFailed", branch = branch.clone());
                Toasts::error(done, ToastOptions::default(), cx);
            }
        }
        cx.emit(Committed {
            branch,
            sha: made.sha.clone(),
            path,
            pull: matches!(made.pull, Some(Ok(_))),
        });
    }

    /// Shows the home page or a file; asks first when what is being written
    /// would be lost.
    pub fn show(&mut self, opened: CodeOpened, cx: &mut Context<Self>) {
        if let Some((edit, _)) = &self.editing {
            edit.clone().update(cx, |e, cx| e.leave(Some(opened), cx));
            return;
        }
        self.reading += 1;
        self.part = Part::Content;
        self.source.clear();
        self.encoding = None;
        self.file = Loading::Idle;
        self.blame = Loading::Idle;
        self.history = Loading::Idle;
        let file = opened.file.clone();
        self.opened = Some(opened);
        match file {
            Some(entry) => self.load_file(&entry, cx),
            None => self.load_home(false, cx),
        }
        cx.notify();
    }

    fn at(&self) -> At {
        self.opened.as_ref().map_or_default(|o| o.at.clone())
    }

    fn entry(&self) -> Option<&TreeEntry> {
        self.opened.as_ref()?.file.as_ref()
    }

    /// Runs `read` in the background, then `done` unless something else was
    /// chosen meanwhile.
    fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce(&GitHubService, &str) -> Result<T, AppError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, AppError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (reading, github, project) = (self.reading, self.github.clone(), self.project.clone());
        let task = cx.background_spawn(async move { read(&github, &project) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.reading == reading {
                    done(this, result, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn load_home(&mut self, force: bool, cx: &mut Context<Self>) {
        self.home = Loading::Busy;
        self.load_attention(cx);
        let sha = self.at().sha;
        self.read(
            move |github, project| github.code_home(project, &sha, force),
            |this, result, cx| {
                this.home = match result {
                    Ok(home) => {
                        this.readme = home.readme.as_ref().and_then(|r| markdown(&r.text, cx));
                        Loading::Ready(Box::new(home))
                    }
                    Err(e) => Loading::Failed(e),
                };
            },
            cx,
        );
    }

    /// Reads the star and the notifications: without them, their buttons
    /// are not shown.
    fn load_attention(&mut self, cx: &mut Context<Self>) {
        self.read(
            GitHubService::attention,
            |this, result, _| this.attention = result.ok(),
            cx,
        );
    }

    /// Stars the repository or takes the star back, or chooses what the
    /// account is told of it: shown at once, undone when GitHub refuses.
    fn attend(&mut self, star: Option<bool>, level: Option<Watch>, cx: &mut Context<Self>) {
        let Some(attention) = &mut self.attention else {
            return;
        };
        let was = attention.clone();
        let id = was.id.clone();
        if let Some(on) = star {
            attention.starred = on;
        }
        if level.is_some() {
            attention.watch = level;
        }
        self.read(
            move |github, _| {
                star.map_or(Ok(()), |on| github.star(&id, on))?;
                level.map_or(Ok(()), |w| github.watch(&id, w))
            },
            move |this, result, cx| {
                if let Err(e) = result {
                    this.attention = Some(was);
                    Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                }
            },
            cx,
        );
        cx.notify();
    }

    fn attention_buttons(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let attention = self.attention.as_ref()?;
        let starred = attention.starred;
        let star = Button::new(
            "github-code-star",
            if starred {
                msg!("github-star-starred")
            } else {
                msg!("github-star-add")
            },
        )
        .icon(IconName::Star)
        .size(ButtonSize::Sm)
        .pressed(starred)
        .on_click(cx.listener(move |this, _, _, cx| this.attend(Some(!starred), None, cx)));
        let watch = attention.watch.map(|now| {
            Button::new("github-code-watch", watch_label(now))
                .icon(IconName::Eye)
                .size(ButtonSize::Sm)
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    let entries = Watch::ALL.map(|w| {
                        let item = MenuItem::new(w.as_str(), watch_label(w));
                        MenuEntry::Item(if w == now {
                            item.icon(IconName::Check)
                        } else {
                            item
                        })
                    });
                    this.watching.update(cx, |m, cx| {
                        m.set_entries(entries.into(), cx);
                        m.open_at(event.position(), window, cx);
                    });
                }))
        });
        Some(
            div()
                .flex()
                .gap(px(8.0))
                .child(star)
                .children(watch)
                .into_any_element(),
        )
    }

    fn load_file(&mut self, entry: &TreeEntry, cx: &mut Context<Self>) {
        if entry.kind == EntryKind::Submodule {
            self.file = Loading::Ready(Body::Nothing(msg!("github-code-submodule")));
            return;
        }
        self.file = Loading::Busy;
        let (blob, path) = (entry.sha.clone(), entry.path.clone());
        let name = path.clone();
        self.read(
            move |github, project| github.code_file(project, &blob, &path),
            move |this, result, cx| {
                this.file = match result {
                    Ok(content) => Loading::Ready(this.body_of(content, &name, cx)),
                    Err(e) => Loading::Failed(e),
                };
            },
            cx,
        );
    }

    fn body_of(&mut self, content: Content, path: &str, cx: &mut Context<Self>) -> Body {
        match content {
            Content::Text {
                text,
                partial,
                encoding,
            } => {
                self.encoding = (!partial).then_some(encoding);
                let language = language_of(path);
                let document = matches!(language.as_str(), "md" | "markdown") && !partial;
                self.code
                    .update(cx, |c, cx| c.set_text(&text, &language, true, cx));
                let body = if text.is_empty() {
                    Body::Nothing(msg!("files-empty"))
                } else {
                    document
                        .then(|| markdown(&text, cx))
                        .flatten()
                        .map_or(Body::Text { partial }, Body::Document)
                };
                self.source = text;
                body
            }
            Content::Image { kind, bytes, .. } => {
                Body::Image(Arc::new(Image::from_bytes(format_of(kind), bytes)))
            }
            Content::TooLarge => Body::Nothing(msg!("files-imageTooLarge")),
            Content::Binary => Body::Nothing(msg!("github-code-binary")),
        }
    }

    fn choose(&mut self, part: Part, cx: &mut Context<Self>) {
        self.part = part;
        match part {
            Part::Blame if matches!(self.blame, Loading::Idle | Loading::Failed(_)) => self.load_blame(cx),
            Part::History if matches!(self.history, Loading::Idle | Loading::Failed(_)) => {
                self.load_history(cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn load_blame(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.entry().map(|e| e.path.clone()) else {
            return;
        };
        self.blame = Loading::Busy;
        let (sha, source) = (self.at().sha, self.source.clone());
        self.read(
            move |github, project| {
                let ranges = github.code_blame(project, &sha, &path)?;
                let lines = blame_lines(&source, &ranges);
                Ok(Blame { ranges, lines })
            },
            |this, result, _| {
                this.blame = match result {
                    Ok(blame) => Loading::Ready(Rc::new(blame)),
                    Err(e) => Loading::Failed(e),
                };
            },
            cx,
        );
    }

    fn load_history(&mut self, cx: &mut Context<Self>) {
        self.history = Loading::Busy;
        let (sha, path) = (self.at().sha, self.entry().map(|e| e.path.clone()));
        self.read(
            move |github, project| github.code_history(project, &sha, path.as_deref()),
            |this, result, _| {
                this.history = match result {
                    Ok(list) => Loading::Ready(list),
                    Err(e) => Loading::Failed(e),
                };
            },
            cx,
        );
    }

    /// Asks where to write the file shown, then downloads it.
    fn download(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.entry().cloned() else {
            return;
        };
        let name = split_path(&entry.path).1.to_string();
        let folder = std::env::var_os("USERPROFILE")
            .map_or_default(|home| std::path::PathBuf::from(home).join("Downloads"));
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        let (github, project) = (self.github.clone(), self.project.clone());
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(target))) = chosen.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.saving = true;
                cx.notify();
            });
            let result = cx
                .background_spawn(async move { github.download_code(&project, &entry.sha, &target) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(()) => {
                        let done = msg!("github-code-downloaded", name = name);
                        Toasts::success(done, ToastOptions::default(), cx);
                    }
                    Err(e) => {
                        Toasts::error(Msg::error(&e), ToastOptions::default(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Tabs {
        let file = self.entry().is_some();
        let mut items = vec![TabItem::new(
            "content",
            if file {
                msg!("github-code-content")
            } else {
                msg!("github-code-home")
            },
        )];
        if !self.source.is_empty() {
            items.push(TabItem::new("blame", msg!("github-code-blame")));
        }
        items.push(TabItem::new("history", msg!("github-code-history")));
        let this = cx.entity().downgrade();
        Tabs::new(
            "github-code-parts",
            msg!("github-code-parts"),
            items,
            self.part.key(),
        )
        .variant(TabsVariant::Pill)
        .on_select(move |value, _, cx| {
            let part = Part::parse(value.as_ref());
            let _ = this.update(cx, |this, cx| this.choose(part, cx));
        })
    }

    fn header(&self, opened: &CodeOpened, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let title = opened.file.as_ref().map_or_else(
            || match &self.home {
                Loading::Ready(home) => home.repo.full_name.clone(),
                _ => String::new(),
            },
            |e| e.path.clone(),
        );
        let web = self.github_page(opened);
        let size = opened
            .file
            .as_ref()
            .filter(|e| e.kind == EntryKind::File)
            .map(|e| format::bytes(e.size, language(cx)));
        let downloads = opened.file.as_ref().is_some_and(|e| e.kind == EntryKind::File);
        let source = self.source.clone();
        // Once read: whether its text can be edited is then known.
        let editable = opened.writable && downloads && matches!(self.file, Loading::Ready(_));
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(Badge::new(Text::data(opened.at.label.clone())))
            .children(size.map(|size| {
                div()
                    .text_size(text_px(text::XS.size))
                    .text_color(p.text_muted)
                    .child(size)
            }))
            .child(div().flex_1())
            .child(self.tabs(cx))
            .when(editable, |d| {
                d.child(
                    IconButton::new("github-code-edit", IconName::Pencil, msg!("github-edit-edit"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx))),
                )
                .child(
                    IconButton::new("github-code-delete", IconName::Trash2, msg!("github-edit-delete"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                )
            })
            .when(!source.is_empty(), |d| {
                d.child(
                    IconButton::new("github-code-copy", IconName::Copy, msg!("github-code-copy"))
                        .size(ButtonSize::Sm)
                        .variant(ButtonVariant::Ghost)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(source.clone()));
                            Toasts::success(msg!("github-code-copied"), ToastOptions::default(), cx);
                        }),
                )
            })
            .when(downloads, |d| {
                d.child(
                    IconButton::new(
                        "github-code-download",
                        IconName::CloudDownload,
                        msg!("github-code-download"),
                    )
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .loading(self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.download(cx))),
                )
            })
            .children(web.map(|url| {
                IconButton::new(
                    "github-code-web",
                    IconName::ExternalLink,
                    msg!("github-pulls-openOnGitHub"),
                )
                .size(ButtonSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, _, cx| external::open(&url, cx))
            }))
            .into_any_element()
    }

    /// The page of what is shown on GitHub, once the repository is known.
    fn github_page(&self, opened: &CodeOpened) -> Option<String> {
        let Loading::Ready(home) = &self.home else {
            return None;
        };
        let page = &home.repo.html_url;
        Some(match &opened.file {
            Some(e) => format!("{page}/blob/{}/{}", opened.at.sha, external::escaped(&e.path)),
            None => format!("{page}/tree/{}", opened.at.sha),
        })
    }

    #[allow(
        clippy::too_many_lines,
        reason = "the facts, one after the other, then the README"
    )]
    fn home(&self, home: &RepoHome, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let lang = language(cx);
        let repo = &home.repo;
        #[allow(clippy::cast_precision_loss, reason = "counts shown")]
        let count = |n: i64| format::number(n as f64, lang);
        let fact = |icon: IconName, text: gpui::SharedString| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(Icon::new(icon).size(IconSize::Sm).color(p.text_muted))
                .child(text)
        };
        let title = |label: &Msg, cx: &gpui::App| {
            div()
                .text_size(text_px(text::SM.size))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(label, cx))
        };
        let licence = repo.license.as_ref().map(|l| {
            l.spdx_id
                .clone()
                .filter(|id| !id.is_empty() && id != "NOASSERTION")
                .unwrap_or_else(|| l.name.clone())
        });
        let about = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .children(
                repo.description
                    .clone()
                    .filter(|d| !d.trim().is_empty())
                    .map(|d| div().child(d)),
            )
            .children(repo.homepage.clone().filter(|h| !h.trim().is_empty()).map(|h| {
                div()
                    .text_size(text_px(text::SM.size))
                    .text_color(p.text_muted)
                    .child(h)
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .text_size(text_px(text::SM.size))
                    .child(Badge::new(Msg::dynamic(
                        nexora_i18n::msg_prefix!("github-visibility-"),
                        repo.visibility(),
                    )))
                    .when(repo.archived, |d| {
                        d.child(Badge::new(msg!("github-code-archived")).tone(Tone::Warning))
                    })
                    .when(repo.is_template, |d| {
                        d.child(Badge::new(msg!("github-code-template")))
                    })
                    .child(fact(
                        IconName::Star,
                        t(&msg!("github-code-stars", count = count(repo.stars)), cx),
                    ))
                    .child(fact(
                        IconName::GitFork,
                        t(&msg!("github-code-forks", count = count(repo.forks)), cx),
                    ))
                    .child(fact(
                        IconName::Eye,
                        t(&msg!("github-code-watchers", count = count(repo.watchers)), cx),
                    ))
                    .children(licence.map(|l| fact(IconName::ShieldCheck, l.into()))),
            )
            .children(self.attention_buttons(cx))
            .when(!repo.topics.is_empty(), |d| {
                d.child(
                    div().flex().flex_wrap().gap(px(4.0)).children(
                        repo.topics
                            .iter()
                            .enumerate()
                            .map(|(i, topic)| Tag::new(("github-code-topic", i), Text::data(topic.clone()))),
                    ),
                )
            });
        let languages = shares(&home.languages);
        let languages = (!languages.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(title(&msg!("github-code-languages"), cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.0))
                        .text_size(text_px(text::SM.size))
                        .children(languages.into_iter().map(|(name, share)| {
                            div().flex().gap(px(4.0)).child(name.to_string()).child(
                                div()
                                    .text_color(p.text_muted)
                                    .child(format!("{} %", format::number_with(share, lang, 1))),
                            )
                        })),
                )
        });
        let published: Vec<_> = home
            .releases
            .iter()
            .filter(|r| !r.draft)
            .take(MAX_RELEASES)
            .collect();
        let releases = (!published.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(title(&msg!("github-code-releases"), cx))
                .children(published.into_iter().enumerate().map(|(i, r)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(text_px(text::SM.size))
                        .child(Icon::new(IconName::Tag).size(IconSize::Sm).color(p.text_muted))
                        .child(div().min_w_0().truncate().child(r.title().to_string()))
                        .when(r.prerelease, |d| {
                            d.child(Badge::new(msg!("github-releases-prerelease")).tone(Tone::Warning))
                        })
                        .child(
                            div()
                                .text_color(p.text_muted)
                                .child(RelativeTime::new(("github-code-release", i), r.at())),
                        )
                }))
        });
        let people: Vec<_> = home
            .contributors
            .iter()
            .filter(|c| !c.login.is_empty())
            .take(MAX_CONTRIBUTORS)
            .collect();
        let contributors = (!people.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(title(&msg!("github-code-contributors"), cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(12.0))
                        .text_size(text_px(text::SM.size))
                        .children(people.into_iter().map(|c| {
                            let commits = i64::try_from(c.contributions).unwrap_or(i64::MAX);
                            div()
                                .flex()
                                .gap(px(4.0))
                                .child(c.login.clone())
                                .child(div().text_color(p.text_muted).child(count(commits)))
                        })),
                )
        });
        let readme = match (&self.readme, &home.readme) {
            (Some(view), Some(readme)) => div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(p.border)
                .child(
                    div()
                        .text_size(text_px(text::SM.size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(readme.path.clone()),
                )
                .child(view.clone())
                .into_any_element(),
            _ => div()
                .text_color(p.text_muted)
                .child(t(&msg!("github-code-noReadme"), cx))
                .into_any_element(),
        };
        div()
            .id("github-code-home-page")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .p(px(16.0))
            .overflow_y_scroll()
            .child(about)
            .children(languages)
            .children(releases)
            .children(contributors)
            .child(readme)
            .scrollbar()
            .into_any_element()
    }

    fn file(&self, body: &Body, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let fill = || div().flex().flex_col().flex_1().min_h_0().min_w_0();
        match body {
            Body::Text { partial } => fill()
                .when(*partial, |d| {
                    d.child(
                        div()
                            .px(px(16.0))
                            .py(px(6.0))
                            .text_size(text_px(text::XS.size))
                            .text_color(theme.palette.warning)
                            .child(t(&msg!("github-code-partial"), cx)),
                    )
                })
                .child(div().flex_1().min_h_0().child(self.code.clone()))
                .into_any_element(),
            Body::Document(view) => fill()
                .child(
                    div()
                        .id("github-code-document")
                        .flex_1()
                        .min_h_0()
                        .p(px(16.0))
                        .overflow_y_scroll()
                        .child(view.clone())
                        .scrollbar(),
                )
                .into_any_element(),
            Body::Image(image) => fill()
                .p(px(16.0))
                .child(img(image.clone()).size_full().object_fit(ObjectFit::ScaleDown))
                .into_any_element(),
            Body::Nothing(why) => fill()
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::File, why.clone()))
                .into_any_element(),
        }
    }

    fn blame_row(blame: &Blame, i: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        let line = &blame.lines[i];
        let range = line.starts.map(|at| &blame.ranges[at]);
        let who = div()
            .id(row_id("github-code-blame-commit", i))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .w(px(320.0))
            .px(px(8.0))
            .border_r_1()
            .border_color(p.border)
            .font(nexora_ui::fonts::sans())
            .text_size(text_px(text::XS.size))
            .text_color(p.text_muted)
            .when_some(range, |d, r| {
                let sha = r.sha.clone();
                d.cursor_pointer()
                    .hover(|s| s.bg(p.surface_hover))
                    .child(div().flex_1().min_w_0().truncate().child(r.title.clone()))
                    .child(div().max_w(px(90.0)).truncate().child(r.author.clone()))
                    .child(RelativeTime::new(("github-code-blame-at", i), r.at))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(BrowseCommit(sha.clone()))))
            });
        div()
            .flex()
            .h(px(ROW))
            .when(range.is_some() && i > 0, |d| {
                d.border_t_1().border_color(p.border)
            })
            .font(nexora_ui::fonts::mono())
            .text_size(text_px(text::SM.size))
            .whitespace_nowrap()
            .child(who)
            .child(
                div()
                    .flex_none()
                    .w(px(52.0))
                    .pr(px(10.0))
                    .text_right()
                    .text_color(p.text_faint)
                    .child((i + 1).to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(line.text.clone()),
            )
            .into_any_element()
    }

    fn blame(blame: &Rc<Blame>, cx: &mut Context<Self>) -> AnyElement {
        let shown = blame.clone();
        uniform_list(
            "github-code-blame",
            blame.lines.len(),
            cx.processor(move |_, range: Range<usize>, _, cx| {
                let theme = cx.global::<Theme>().clone();
                range
                    .map(|i| Self::blame_row(&shown, i, &theme, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .scrollbar()
        .into_any_element()
    }

    fn history(list: &[PullCommit], theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let p = theme.palette;
        div()
            .id("github-code-history-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(list.iter().enumerate().map(|(i, c)| {
                let sha = c.sha.clone();
                let author = c
                    .author
                    .as_ref()
                    .map(|a| a.login.clone())
                    .filter(|l| !l.is_empty())
                    .unwrap_or_else(|| c.commit.author.name.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(c.title().to_string()))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .text_size(text_px(text::XS.size))
                                    .text_color(p.text_muted)
                                    .child(author)
                                    .child(RelativeTime::new(
                                        ("github-code-commit-at", i),
                                        time_millis(&c.commit.author.date),
                                    ))
                                    .child(
                                        div()
                                            .font(nexora_ui::fonts::mono())
                                            .child(sha.get(..7).unwrap_or_default().to_string()),
                                    ),
                            ),
                    )
                    .child(
                        Button::new(("github-code-browse", i), msg!("github-code-browse"))
                            .size(ButtonSize::Xs)
                            .variant(ButtonVariant::Ghost)
                            .icon(IconName::Code)
                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(BrowseCommit(sha.clone())))),
                    )
            }))
            .scrollbar()
            .into_any_element()
    }

    fn busy() -> AnyElement {
        div().p(px(16.0)).child(Spinner::new()).into_any_element()
    }

    fn failed(e: &AppError, part: Part, cx: &mut Context<Self>) -> AnyElement {
        ErrorState::new("github-code-page-error", e)
            .on_retry(cx.listener(move |this, _, _, cx| {
                match (part, this.entry().cloned()) {
                    (Part::Content, Some(entry)) => this.load_file(&entry, cx),
                    (Part::Content, None) => this.load_home(true, cx),
                    (part, _) => this.choose(part, cx),
                }
                cx.notify();
            }))
            .into_any_element()
    }
}

impl Render for CodePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let root = div().flex().flex_col().size_full().min_h_0().min_w_0();
        if let Some((edit, _)) = &self.editing {
            return root.child(edit.clone());
        }
        let Some(opened) = self.opened.clone() else {
            return root
                .items_center()
                .justify_center()
                .child(EmptyState::new(IconName::Code, msg!("github-code-pick")));
        };
        let header = self.header(&opened, &theme, cx);
        let body = match self.part {
            Part::Content if opened.file.is_some() => match &self.file {
                Loading::Ready(body) => self.file(body, &theme, cx),
                Loading::Failed(e) => Self::failed(e, Part::Content, cx),
                _ => Self::busy(),
            },
            Part::Content => match &self.home {
                Loading::Ready(home) => self.home(home, &theme, cx),
                Loading::Failed(e) => Self::failed(e, Part::Content, cx),
                _ => Self::busy(),
            },
            Part::Blame => match &self.blame {
                Loading::Ready(blame) => Self::blame(blame, cx),
                Loading::Failed(e) => Self::failed(e, Part::Blame, cx),
                _ => Self::busy(),
            },
            Part::History => match &self.history {
                Loading::Ready(list) => Self::history(list, &theme, cx),
                Loading::Failed(e) => Self::failed(e, Part::History, cx),
                _ => Self::busy(),
            },
        };
        root.child(header)
            .child(body)
            .child(self.watching.clone())
            .children(self.deleting.as_ref().map(|(d, _)| d.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_range_of_the_blame_is_named_once() {
        let range = |start, end| BlameRange {
            start,
            end,
            ..BlameRange::default()
        };
        let lines = blame_lines("a\n\tb\nc\nd", &[range(1, 2), range(3, 4)]);
        let starts: Vec<Option<usize>> = lines.iter().map(|l| l.starts).collect();
        assert_eq!(starts, [Some(0), None, Some(1), None]);
        assert_eq!(lines[1].text, "    b");
        assert!(blame_lines("a", &[])[0].starts.is_none());
    }

    #[test]
    fn languages_are_shown_by_share() {
        let list = [("Rust".to_string(), 999_900), ("C".to_string(), 100)];
        let shown = shares(&list);
        assert_eq!(shown.len(), 1, "a hundredth of a percent is left out");
        assert!((shown[0].1 - 99.99).abs() < 0.001);
        assert_eq!(shares(&[]), []);
    }
}
