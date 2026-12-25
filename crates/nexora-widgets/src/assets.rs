//! Embedded assets of the components, served to GPUI by [`Assets`]: the
//! Lucide icons (ISC licence, see `assets/icons/LICENSE`) and the technology
//! logos (Simple Icons, CC0).

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

use crate::tech_icon::TechLogo;

macro_rules! icons {
    ($($name:ident = $file:literal,)+) => {
        /// An icon of the Lucide set.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName {
            $(#[doc = concat!("`", $file, "`")] $name,)+
        }

        impl IconName {
            /// Every icon.
            pub const ALL: &'static [IconName] = &[$(IconName::$name,)+];

            /// The asset path, `icons/<name>.svg`.
            #[must_use]
            pub const fn path(self) -> &'static str {
                match self {
                    $(IconName::$name => concat!("icons/", $file, ".svg"),)+
                }
            }

            fn bytes(self) -> &'static [u8] {
                match self {
                    $(IconName::$name => include_bytes!(concat!("../assets/icons/", $file, ".svg")),)+
                }
            }
        }
    };
}

icons! {
    Activity = "activity",
    AlertTriangle = "triangle-exclamation-point",
    Archive = "archive",
    ArchiveRestore = "archive-arrow-up",
    ArrowDown = "arrow-down",
    ArrowLeft = "arrow-left",
    ArrowRight = "arrow-right",
    ArrowUp = "arrow-up",
    Bell = "bell",
    Blocks = "blocks",
    Bold = "bold",
    Box = "box",
    Braces = "braces",
    Calendar = "calendar",
    CaseSensitive = "case-sensitive",
    ChartColumn = "chart-column",
    Check = "check",
    Cherry = "cherry",
    ChevronDown = "chevron-down",
    ChevronLeft = "chevron-left",
    ChevronRight = "chevron-right",
    ChevronUp = "chevron-up",
    Circle = "circle",
    CircleCheck = "circle-check",
    CircleDot = "circle-dot",
    CircleX = "circle-x",
    ClipboardPaste = "clipboard-paste",
    Cloud = "cloud",
    CloudDownload = "cloud-download",
    Download = "download",
    CloudOff = "cloud-off",
    Code = "code",
    Columns2 = "columns-2",
    Command = "command",
    Construction = "construction",
    Copy = "copy",
    CopyPlus = "copy-plus",
    Database = "database",
    DatabaseBackup = "database-backup",
    ExternalLink = "external-link",
    ShipWheel = "ship-wheel",
    Smile = "smile",
    Users = "users",
    Eye = "eye",
    EyeOff = "eye-off",
    File = "file",
    FileCode2 = "file-code-corner",
    FileText = "file-text",
    FileDiff = "file-diff",
    FileKey = "file-key",
    FilePlus = "file-plus",
    Flag = "flag",
    Folder = "folder",
    FolderGit2 = "folder-git-2",
    FolderOpen = "folder-open",
    FolderPlus = "folder-plus",
    FolderSearch = "folder-search",
    GitBranch = "git-branch",
    GitBranchPlus = "git-branch-plus",
    GitCommitHorizontal = "git-commit-horizontal",
    GitCompare = "git-compare",
    GitFork = "git-fork",
    GitPullRequest = "git-pull-request",
    GripVertical = "grip-vertical",
    Heading = "heading",
    History = "rotate-ccw-clock",
    Inbox = "inbox",
    Info = "info",
    Italic = "italic",
    KeyRound = "key-round",
    Keyboard = "keyboard",
    Layers = "layers",
    LayoutDashboard = "layout-dashboard",
    Link = "link",
    List = "list",
    ListTodo = "list-todo",
    LoaderCircle = "loader-circle",
    Lock = "lock",
    LogOut = "log-out",
    Maximize2 = "maximize-2",
    Merge = "merge",
    MessageSquare = "message-square",
    Minimize2 = "minimize-2",
    Minus = "minus",
    Monitor = "monitor",
    Moon = "moon",
    MoreHorizontal = "ellipsis",
    NotebookPen = "notebook-pen",
    Paintbrush = "paintbrush",
    Palette = "palette",
    PanelBottom = "panel-bottom",
    PanelLeft = "panel-left",
    PanelRight = "panel-right",
    Pause = "pause",
    Pencil = "pencil",
    Pin = "pin",
    Play = "play",
    Plus = "plus",
    RefreshCw = "refresh-cw",
    Replace = "replace",
    ReplaceAll = "replace-all",
    Regex = "regex",
    RotateCcw = "rotate-ccw",
    RotateCw = "rotate-cw",
    Rows2 = "rows-2",
    Save = "save",
    SaveAll = "save-all",
    Scissors = "scissors",
    Search = "search",
    SearchX = "search-x",
    Settings = "settings",
    ShieldCheck = "shield-check",
    SlidersHorizontal = "sliders-horizontal",
    Sparkles = "sparkles",
    SquareTerminal = "square-terminal",
    Star = "star",
    Sun = "sun",
    Tag = "tag",
    TextQuote = "text-quote",
    Trash2 = "trash",
    Undo2 = "undo-2",
    Upload = "upload",
    WholeWord = "whole-word",
    WifiOff = "wifi-off",
    X = "x",
}

/// The asset source of NEXORA: register it with `Application::with_assets`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let icon = IconName::ALL.iter().find(|i| i.path() == path).map(|i| i.bytes());
        let logo = || TechLogo::ALL.iter().find(|l| l.path() == path).map(|l| l.bytes());
        Ok(icon.or_else(logo).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(IconName::ALL
            .iter()
            .map(|i| i.path())
            .chain(TechLogo::ALL.iter().map(|l| l.path()))
            .filter(|p| p.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_an_svg_served_by_its_path() {
        for icon in IconName::ALL {
            let bytes = Assets.load(icon.path()).ok().flatten();
            let text = bytes.map_or_else(String::new, |b| String::from_utf8_lossy(&b).into_owned());
            assert!(
                text.starts_with("<svg") && text.contains("viewBox=\"0 0 24 24\""),
                "{icon:?}"
            );
        }
        assert_eq!(
            Assets.list("icons/").map(|l| l.len()).ok(),
            Some(IconName::ALL.len())
        );
        assert!(Assets.load("icons/missing.svg").ok().flatten().is_none());
    }
}
