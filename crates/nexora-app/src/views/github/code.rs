//! The code of the current repository as it is on GitHub, without cloning
//! nor fetching: the branches, tags and files on the left; the home page of
//! the repository or a file on the right.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::FluentBuilder,
};
use nexora_github::{ACCOUNT_CHANGED, EntryKind, FileTree, TreeEntry};
use nexora_i18n::{Text, msg};
use nexora_ui::i18n::t;
use nexora_ui::scale::{px, text_px};
use nexora_ui::state::observe_events;
use nexora_ui::text_input::Changed;
use nexora_ui::theme::{Theme, text};
use nexora_widgets::feedback::{EmptyState, ErrorState, Spinner};
use nexora_widgets::input::SearchInput;
use nexora_widgets::select::{Select, SelectChanged, SelectOption};
use nexora_widgets::tree::{TreeItem, TreeSelected, TreeView};
use nexora_widgets::{Button, ButtonSize, ButtonVariant, IconButton, IconName};

use super::conversation::Loading;
use crate::github::{GitHubService, RepoRefs};
use crate::views::files::icon_of;
use crate::views::git::model::split_path;

pub mod commit;
pub mod edit;
pub mod page;

/// Files listed for a search.
const MAX_FOUND: usize = 300;

/// A commit of the repository, and the name it was chosen by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct At {
    /// A branch, a tag, or the short hash.
    pub label: String,
    /// The commit.
    pub sha: String,
}

/// What to show on the right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeOpened {
    /// In which commit.
    pub at: At,
    /// A file; `None`: the home page.
    pub file: Option<TreeEntry>,
    /// It can be changed there: the last commit of a branch, in a repository
    /// the account may write to.
    pub writable: bool,
}

/// Create a file on this branch.
#[derive(Clone, Debug)]
pub struct NewFileRequested(pub At);

/// The values of the selector: a branch, a tag or a commit may have the
/// same name.
fn ref_options(refs: &RepoRefs, at: &At) -> Vec<SelectOption> {
    let mut out: Vec<SelectOption> = refs
        .branches
        .iter()
        .map(|b| (IconName::GitBranch, "b", b))
        .chain(refs.tags.iter().map(|t| (IconName::Tag, "t", t)))
        .map(|(icon, kind, r)| {
            SelectOption::new(format!("{kind}:{}", r.name), Text::data(r.name.clone())).icon(icon)
        })
        .collect();
    let commit = format!("c:{}", at.sha);
    if value_of(refs, at) == commit {
        out.insert(
            0,
            SelectOption::new(commit, Text::data(at.label.clone())).icon(IconName::GitCommitHorizontal),
        );
    }
    out
}

/// The value of the selector for `at`.
fn value_of(refs: &RepoRefs, at: &At) -> String {
    let named = |list: &[nexora_github::GitRef]| list.iter().any(|r| r.name == at.label && r.sha == at.sha);
    if named(&refs.branches) {
        format!("b:{}", at.label)
    } else if named(&refs.tags) {
        format!("t:{}", at.label)
    } else {
        format!("c:{}", at.sha)
    }
}

/// What a value of the selector means.
fn chosen(refs: &RepoRefs, value: &str) -> Option<At> {
    let (kind, name) = value.split_once(':')?;
    let list = match kind {
        "b" => &refs.branches,
        "t" => &refs.tags,
        _ => return None,
    };
    list.iter().find(|r| r.name == name).map(|r| At {
        label: r.name.clone(),
        sha: r.sha.clone(),
    })
}

fn leaf(entry: &TreeEntry, name: &str) -> TreeItem {
    let icon = match entry.kind {
        EntryKind::Submodule => IconName::FolderGit2,
        EntryKind::Link => IconName::Link,
        EntryKind::File | EntryKind::Folder => icon_of(name),
    };
    TreeItem::leaf(entry.path.clone(), Text::data(name.to_string())).icon(icon)
}

/// The rows of the tree: folders first, then files, by name.
fn rows(tree: &FileTree) -> Vec<TreeItem> {
    #[derive(Default)]
    struct Folder<'a> {
        folders: BTreeMap<(String, &'a str), Folder<'a>>,
        files: BTreeMap<(String, &'a str), &'a TreeEntry>,
    }
    fn items(folder: &Folder<'_>, path: &str) -> Vec<TreeItem> {
        let folders = folder.folders.iter().map(|((_, name), inner)| {
            let path = if path.is_empty() {
                (*name).to_string()
            } else {
                format!("{path}/{name}")
            };
            let children = items(inner, &path);
            TreeItem::branch(path, Text::data((*name).to_string()), children).icon(IconName::Folder)
        });
        let files = folder.files.iter().map(|((_, name), entry)| leaf(entry, name));
        folders.chain(files).collect()
    }
    let mut root = Folder::default();
    for entry in tree.entries.iter().filter(|e| e.kind != EntryKind::Folder) {
        let (dir, name) = split_path(&entry.path);
        let mut folder = &mut root;
        for part in dir.split('/').filter(|p| !p.is_empty()) {
            folder = folder.folders.entry((part.to_lowercase(), part)).or_default();
        }
        folder.files.insert((name.to_lowercase(), name), entry);
    }
    items(&root, "")
}

/// The files whose path has every word of `query`, best names first.
fn found<'a>(tree: &'a FileTree, query: &str) -> Vec<&'a TreeEntry> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut list: Vec<(bool, usize, &TreeEntry)> = tree
        .entries
        .iter()
        .filter(|e| e.kind != EntryKind::Folder)
        .filter_map(|e| {
            let path = e.path.to_lowercase();
            words.iter().all(|w| path.contains(w)).then(|| {
                let name = split_path(&path).1;
                (!words.iter().all(|w| name.contains(w)), path.len(), e)
            })
        })
        .collect();
    list.sort_by(|a, b| (a.0, a.1, &a.2.path).cmp(&(b.0, b.1, &b.2.path)));
    list.truncate(MAX_FOUND);
    list.into_iter().map(|(_, _, e)| e).collect()
}

/// The files of a commit, ready to be shown.
struct Files {
    tree: FileTree,
    rows: Vec<TreeItem>,
    by_path: HashMap<String, usize>,
}

/// The branches, tags and files.
pub struct CodeTree {
    github: GitHubService,
    project: String,
    refs: Loading<Rc<RepoRefs>>,
    at: At,
    files: Loading<Rc<Files>>,
    select: Entity<Select>,
    search: Entity<SearchInput>,
    query: String,
    view: Entity<TreeView>,
    /// The file to show once those of its commit are read.
    wanted: Option<String>,
    /// Raised by each read: an older one that ends later is ignored.
    reading: u64,
    /// The same, for the branches and tags.
    refs_reading: u64,
    _subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for CodeTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeTree")
            .field("project", &self.project)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<CodeOpened> for CodeTree {}
impl EventEmitter<NewFileRequested> for CodeTree {}

impl CodeTree {
    /// The code of `project`, read when first shown.
    pub fn new(github: GitHubService, project: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let select = cx.new(|cx| {
            Select::new("github-code-ref", msg!("github-code-ref"), Vec::new(), None, cx).searchable()
        });
        let search =
            cx.new(|cx| SearchInput::new(msg!("github-code-find"), msg!("github-code-find"), window, cx));
        let view = cx.new(|cx| TreeView::new(msg!("github-code-files"), Vec::new(), cx));
        let subscriptions = vec![
            cx.subscribe(&select, |this: &mut Self, _, e: &SelectChanged, cx| {
                let Loading::Ready(refs) = &this.refs else {
                    return;
                };
                if let Some(at) = chosen(refs, e.0.as_ref()) {
                    this.browse(at, cx);
                }
            }),
            cx.subscribe(&search, |this: &mut Self, _, e: &Changed, cx| {
                this.query = e.0.trim().to_string();
                this.fill(cx);
            }),
            cx.subscribe(&view, |this: &mut Self, _, e: &TreeSelected, cx| {
                this.select_path(e.0.as_ref(), cx);
            }),
        ];
        observe_events(cx, &[ACCOUNT_CHANGED], |this: &mut Self, _, cx| {
            // Nothing of the previous account stays on screen.
            this.reading += 1;
            this.refs_reading += 1;
            this.refs = Loading::Idle;
            this.files = Loading::Idle;
            this.at = At::default();
            cx.notify();
        });
        Self {
            github,
            project,
            refs: Loading::Idle,
            at: At::default(),
            files: Loading::Idle,
            select,
            search,
            query: String::new(),
            view,
            wanted: None,
            reading: 0,
            refs_reading: 0,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the branches and tags again (`force`: past the cache), then
    /// the files of the one shown.
    pub fn load(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.refs, Loading::Ready(_)) {
            self.refs = Loading::Busy;
        }
        self.refs_reading += 1;
        let reading = self.refs_reading;
        let (github, project) = (self.github.clone(), self.project.clone());
        crate::views::instant::github(
            self,
            &github,
            !force && !matches!(self.refs, Loading::Ready(_)),
            cx,
            move |github| github.code_refs(&project, force),
            move |this, result, cx| {
                if this.refs_reading != reading {
                    return;
                }
                match result {
                    Ok(refs) => {
                        // The same branch at its new commit, else the default one.
                        let label = this.at.label.clone();
                        let at = refs
                            .branches
                            .iter()
                            .chain(&refs.tags)
                            .find(|r| r.name == label)
                            .or(refs.branches.first())
                            .map(|r| At {
                                label: r.name.clone(),
                                sha: r.sha.clone(),
                            });
                        this.refs = Loading::Ready(Rc::new(refs));
                        // Nothing moved: the file open stays open.
                        let same = !force
                            && at.as_ref() == Some(&this.at)
                            && !matches!(this.files, Loading::Idle | Loading::Failed(_));
                        if let Some(at) = at.filter(|_| !same) {
                            this.browse(at, cx);
                        }
                    }
                    Err(e) => this.refs = Loading::Failed(e),
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// The focus of the search of a file.
    #[cfg(test)]
    pub(crate) fn search_focus(&self, cx: &gpui::App) -> gpui::FocusHandle {
        gpui::Focusable::focus_handle(&self.search, cx)
    }

    /// Shows the repository in the commit `sha`.
    pub fn browse_commit(&mut self, sha: String, cx: &mut Context<Self>) {
        let label = sha.get(..7).unwrap_or(&sha).to_string();
        self.browse(At { label, sha }, cx);
    }

    /// Shows the repository at `at`, on its home page.
    fn browse(&mut self, at: At, cx: &mut Context<Self>) {
        if let Loading::Ready(refs) = &self.refs {
            let (options, value) = (ref_options(refs, &at), value_of(refs, &at));
            self.select.update(cx, |s, cx| {
                s.set_options(options, cx);
                s.set_value(Some(value.into()), cx);
            });
        }
        self.at = at;
        self.wanted = None;
        self.view.update(cx, |v, cx| v.set_selected(None, cx));
        self.home(cx);
        self.load_files(cx);
    }

    /// Whether a commit can be added to what is shown.
    fn writable(&self) -> bool {
        matches!(&self.refs, Loading::Ready(refs)
            if refs.can_write && value_of(refs, &self.at).starts_with("b:"))
    }

    /// Shows the file `path` of the commit just added to `branch`.
    pub fn show_commit(&mut self, branch: &str, sha: String, path: Option<String>, cx: &mut Context<Self>) {
        if let Loading::Ready(refs) = &self.refs {
            let mut refs = RepoRefs::clone(refs);
            if let Some(known) = refs.branches.iter_mut().find(|b| b.name == branch) {
                known.sha.clone_from(&sha);
            } else {
                refs.branches.push(nexora_github::GitRef {
                    name: branch.to_string(),
                    sha: sha.clone(),
                });
            }
            self.refs = Loading::Ready(Rc::new(refs));
        }
        let label = branch.to_string();
        self.browse(At { label, sha }, cx);
        self.wanted = path;
    }

    fn home(&self, cx: &mut Context<Self>) {
        cx.emit(CodeOpened {
            at: self.at.clone(),
            file: None,
            writable: self.writable(),
        });
    }

    fn load_files(&mut self, cx: &mut Context<Self>) {
        self.files = Loading::Busy;
        self.reading += 1;
        let reading = self.reading;
        let (github, project, sha) = (self.github.clone(), self.project.clone(), self.at.sha.clone());
        crate::views::instant::github(
            self,
            &github,
            true,
            cx,
            move |github| {
                github.code_tree(&project, &sha).map(|tree| {
                    let rows = rows(&tree);
                    let by_path = tree
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.kind != EntryKind::Folder)
                        .map(|(i, e)| (e.path.clone(), i))
                        .collect();
                    Files { tree, rows, by_path }
                })
            },
            move |this, result, cx| {
                if this.reading != reading {
                    return;
                }
                this.files = match result {
                    Ok(files) => Loading::Ready(Rc::new(files)),
                    Err(e) => Loading::Failed(e),
                };
                this.fill(cx);
                if let Some(path) = this.wanted.take() {
                    this.view
                        .update(cx, |v, cx| v.set_selected(Some(path.clone().into()), cx));
                    this.select_path(&path, cx);
                }
            },
        );
        cx.notify();
    }

    /// Gives the tree its rows: every file, or those found.
    fn fill(&mut self, cx: &mut Context<Self>) {
        if let Loading::Ready(files) = &self.files {
            let rows = if self.query.is_empty() {
                files.rows.clone()
            } else {
                found(&files.tree, &self.query)
                    .into_iter()
                    .map(|e| {
                        let (dir, name) = split_path(&e.path);
                        let row = leaf(e, name);
                        if dir.is_empty() {
                            row
                        } else {
                            row.hint(dir.to_string())
                        }
                    })
                    .collect()
            };
            self.view.update(cx, |v, cx| v.set_roots(rows, cx));
        }
        cx.notify();
    }

    fn select_path(&mut self, path: &str, cx: &mut Context<Self>) {
        if let Loading::Ready(files) = &self.files
            && let Some(i) = files.by_path.get(path)
        {
            cx.emit(CodeOpened {
                at: self.at.clone(),
                file: Some(files.tree.entries[*i].clone()),
                writable: self.writable(),
            });
        }
    }

    fn body(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let error = match (&self.refs, &self.files) {
            (Loading::Failed(e), _) | (_, Loading::Failed(e)) => Some(e),
            _ => None,
        };
        if let Some(e) = error {
            return ErrorState::new("github-code-error", e)
                .on_retry(cx.listener(|this, _, _, cx| {
                    this.files = Loading::Idle;
                    this.load(true, cx);
                }))
                .into_any_element();
        }
        match (&self.refs, &self.files) {
            (Loading::Ready(refs), _) if refs.branches.is_empty() => div()
                .p(px(16.0))
                .child(EmptyState::new(IconName::Code, msg!("github-code-noCommit")))
                .into_any_element(),
            (_, Loading::Ready(files)) => {
                let nothing = !self.query.is_empty() && found(&files.tree, &self.query).is_empty();
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .when(files.tree.truncated, |d| {
                        d.child(
                            div()
                                .px(px(12.0))
                                .py(px(6.0))
                                .text_size(text_px(text::XS.size))
                                .text_color(theme.palette.warning)
                                .child(t(&msg!("github-code-truncated"), cx)),
                        )
                    })
                    .child(if nothing {
                        div()
                            .p(px(16.0))
                            .child(EmptyState::new(IconName::SearchX, msg!("github-code-notFound")))
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_h_0()
                            .child(self.view.clone())
                            .into_any_element()
                    })
                    .into_any_element()
            }
            _ => div().p(px(16.0)).child(Spinner::new()).into_any_element(),
        }
    }
}

impl Render for CodeTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if matches!(self.refs, Loading::Idle) {
            self.load(false, cx);
        }
        let theme = cx.global::<Theme>().clone();
        let ready = !self.at.sha.is_empty();
        let body = self.body(&theme, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .border_b_1()
                    .border_color(theme.palette.border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().min_w_0().child(self.select.clone()))
                            .child(
                                Button::new("github-code-home", msg!("github-code-home"))
                                    .icon(IconName::FolderGit2)
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .disabled(!ready)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view.update(cx, |v, cx| v.set_selected(None, cx));
                                        this.home(cx);
                                    })),
                            )
                            .when(self.writable(), |d| {
                                d.child(
                                    IconButton::new(
                                        "github-code-new",
                                        IconName::FilePlus,
                                        msg!("github-edit-new"),
                                    )
                                    .size(ButtonSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            cx.emit(NewFileRequested(this.at.clone()));
                                        },
                                    )),
                                )
                            })
                            .child(
                                IconButton::new(
                                    "github-code-refresh",
                                    IconName::RefreshCw,
                                    msg!("github-pulls-refresh"),
                                )
                                .size(ButtonSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|this, _, _, cx| this.load(true, cx))),
                            ),
                    )
                    .child(self.search.clone()),
            )
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexora_github::GitRef;

    fn tree(paths: &[&str]) -> FileTree {
        FileTree {
            entries: paths
                .iter()
                .map(|p| TreeEntry {
                    path: (*p).into(),
                    kind: EntryKind::File,
                    sha: String::new(),
                    size: 0,
                    executable: false,
                })
                .collect(),
            truncated: false,
        }
    }

    #[test]
    fn folders_come_first_then_files_by_name() {
        let rows = rows(&tree(&[
            "b.txt",
            "A.txt",
            "src/lib.rs",
            "src/a/x.rs",
            "docs/r.md",
        ]));
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_ref()).collect();
        assert_eq!(ids, ["docs", "src", "A.txt", "b.txt"]);
        let inner: Vec<&str> = rows[1].children.iter().flatten().map(|r| r.id.as_ref()).collect();
        assert_eq!(inner, ["src/a", "src/lib.rs"]);
    }

    #[test]
    fn a_file_is_found_by_its_name_before_its_folder() {
        let tree = tree(&["main/other.rs", "src/main.rs", "src/lib.rs"]);
        let paths = |q: &str| -> Vec<&str> { found(&tree, q).iter().map(|e| e.path.as_str()).collect() };
        assert_eq!(paths("MAIN"), ["src/main.rs", "main/other.rs"]);
        assert_eq!(paths("src lib"), ["src/lib.rs"]);
    }

    #[test]
    fn a_branch_and_a_tag_of_the_same_name_are_told_apart() {
        let r = |name: &str, sha: &str| GitRef {
            name: name.into(),
            sha: sha.into(),
        };
        let refs = RepoRefs {
            can_write: true,
            default: "v1".into(),
            branches: vec![r("v1", "aaa")],
            tags: vec![r("v1", "bbb")],
        };
        let tag = chosen(&refs, "t:v1").unwrap();
        assert_eq!(tag.sha, "bbb");
        assert_eq!(value_of(&refs, &tag), "t:v1");
        let commit = At {
            label: "ccc".into(),
            sha: "ccc".into(),
        };
        assert_eq!(value_of(&refs, &commit), "c:ccc");
        assert_eq!(ref_options(&refs, &commit).len(), 3);
        assert_eq!(ref_options(&refs, &tag).len(), 2);
    }
}
