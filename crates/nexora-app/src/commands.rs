//! The commands of the shell: shown in the palette, some with a shortcut.
//! Only commands of modules that exist are listed.

use nexora_i18n::{Msg, msg};
use nexora_ui::shortcuts::Scope;
use nexora_widgets::IconName;

pub use crate::views::terminal::area::TerminalCommand;
use crate::views::terminal::panes::Direction;

use crate::nav::{Page, Route};

/// What a command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Opens or closes the command palette.
    Palette,
    /// Opens the palette on the commands.
    PaletteCommands,
    /// Lists the keyboard shortcuts.
    ShortcutsHelp,
    /// Opens or closes the sidebar.
    ToggleSidebar,
    /// Opens or closes the bottom panel.
    ToggleBottom,
    /// Opens or closes the details panel.
    ToggleRight,
    /// Opens or closes the notification centre.
    Notifications,
    /// Turns "do not disturb" on or off.
    DoNotDisturb,
    /// Reorders and hides the sidebar entries.
    CustomizeSidebar,
    /// Sets the theme setting (`dark`, `light`, `system`).
    Theme(&'static str),
    /// Changes the interface scale by one step (`Ctrl` with `+`, `-`, `0`).
    Zoom(Zoom),
    /// Opens a route.
    Go(Route),
    /// Previous route.
    Back,
    /// Next route.
    Forward,
    /// Acts on the terminals shown.
    Terminal(TerminalCommand),
    /// Runs a saved command (after approval) in the project shown.
    RunSaved(uuid::Uuid),
    /// Opens the quick entry of a task.
    NewTask,
    /// Creates a note and opens it.
    NewNote,
    /// Opens the note of the day.
    TodayNote,
    /// Opens the form of a new snippet.
    NewSnippet,
    /// Opens the form of a new snippet on the text selected last.
    SnippetFromSelection,
    /// Shows a snippet.
    ShowSnippet(uuid::Uuid),
    /// Searches a file of the project shown.
    GoToFile,
    /// Lists the symbols of the file shown.
    GoToSymbol,
    /// Lists the symbols of the project.
    GoToName,
    /// Puts the cursor in the file shown: line and column, from 1.
    GoToPlace(usize, usize),
    /// Opens "Go to a project".
    GoToProject,
    /// Opens the workspace selector.
    Workspaces,
    /// Rebuilds the full text index.
    RebuildSearch,
    /// Opens the tasks on one of them.
    ShowTask(uuid::Uuid),
    /// Opens the notes on one of them.
    ShowNote(uuid::Uuid),
    /// Makes a workspace active; `None` is "All projects".
    SwitchWorkspace(Option<uuid::Uuid>),
    /// Searches the computer for projects again.
    RefreshProjects,
    /// Asks for a folder, then searches it for projects.
    ScanFolder,
    /// Opens the branch picker of the project shown.
    SwitchBranch,
    /// Opens a project in its editor.
    ProjectEditor(uuid::Uuid),
    /// Opens a terminal in the folder of a project.
    ProjectTerminal(uuid::Uuid),
    /// Opens a page, or runs a command, of an extension the user added
    /// ([`Entry::key`](crate::plugins::Entry::key)).
    Extension(uuid::Uuid),
}

/// A change of the interface scale (`appearance.scale`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zoom {
    /// One step larger.
    In,
    /// One step smaller.
    Out,
    /// Back to 100 %.
    Reset,
}

impl Zoom {
    /// Interface scales, in percent, that the steps go through.
    pub const STEPS: [i64; 8] = [80, 90, 100, 110, 120, 130, 140, 150];

    /// The scale after this change of `percent` (any value, even between
    /// two steps); stays within the steps.
    #[must_use]
    pub fn apply(self, percent: i64) -> i64 {
        let steps = Self::STEPS;
        match self {
            Zoom::Reset => 100,
            Zoom::In => steps
                .into_iter()
                .find(|s| *s > percent)
                .unwrap_or(steps[steps.len() - 1]),
            Zoom::Out => steps.into_iter().rev().find(|s| *s < percent).unwrap_or(steps[0]),
        }
    }

    /// The zoom typed with Ctrl (no other modifier but Shift): `+` or `=`
    /// (main keyboard or keypad), `-`, `0`. Read from the character of the
    /// key, so it works on any layout (on AZERTY, `-` is on the 6 key).
    #[must_use]
    pub fn of_keystroke(keystroke: &gpui::Keystroke) -> Option<Self> {
        let m = &keystroke.modifiers;
        if !m.control || m.alt || m.platform || m.function {
            return None;
        }
        match keystroke.key.as_str() {
            "+" | "=" | "plus" | "add" => Some(Zoom::In),
            "-" | "minus" | "subtract" => Some(Zoom::Out),
            "0" if !m.shift => Some(Zoom::Reset),
            _ => None,
        }
    }
}

/// A command of the palette.
#[derive(Clone, Debug)]
pub struct Command {
    /// Stable identifier, also the identifier of its shortcut.
    pub id: String,
    /// Its name.
    pub title: Msg,
    /// Its group in the palette.
    pub group: Msg,
    /// Its icon.
    pub icon: IconName,
    /// Default shortcut.
    pub keys: Option<&'static str>,
    /// Other words that find it (English, not shown).
    pub keywords: &'static [&'static str],
    /// What it does.
    pub action: Action,
    /// Where its shortcut works.
    pub scope: Scope,
}

impl Command {
    /// "Run: name", for a saved command of the project shown.
    #[must_use]
    pub fn run_saved(id: uuid::Uuid, name: &str) -> Self {
        Self::new(
            &format!("terminal.run.{id}"),
            msg!("commands-terminal-run", name = name.to_string()),
            msg!("commands-groups-terminal"),
            IconName::Play,
            Action::RunSaved(id),
        )
    }

    /// "Workspace: name", to switch from the palette.
    #[must_use]
    pub fn switch_workspace(id: Option<uuid::Uuid>, name: &str) -> Self {
        let key = id.map_or_else(|| "all".to_string(), |id| id.to_string());
        Self::new(
            &format!("workspaces.switch.{key}"),
            msg!("commands-workspaces-to", name = name.to_string()),
            msg!("commands-groups-projects"),
            IconName::Layers,
            Action::SwitchWorkspace(id),
        )
    }

    /// A page or a command of an extension the user added, named `title`.
    #[must_use]
    pub fn of_extension(entry: &crate::plugins::Entry, name: &str, title: String) -> Self {
        Self::new(
            &entry.id,
            msg!("commands-extension", name = name.to_string(), title = title),
            msg!("commands-groups-extensions"),
            IconName::Blocks,
            Action::Extension(entry.key()),
        )
    }

    fn new(id: &str, title: Msg, group: Msg, icon: IconName, action: Action) -> Self {
        Self {
            id: id.to_string(),
            title,
            group,
            icon,
            keys: None,
            keywords: &[],
            action,
            scope: Scope::Global,
        }
    }

    /// Its shortcut works only while a terminal has the focus.
    const fn in_terminal(mut self) -> Self {
        self.scope = Scope::Terminal;
        self
    }

    const fn keys(mut self, keys: &'static str) -> Self {
        self.keys = Some(keys);
        self
    }

    const fn keywords(mut self, keywords: &'static [&'static str]) -> Self {
        self.keywords = keywords;
        self
    }
}

/// Every command, in the order of the palette.
#[must_use]
#[allow(clippy::too_many_lines, reason = "a flat list of commands")]
pub fn all() -> Vec<Command> {
    let general = || msg!("commands-groups-general");
    let layout = || msg!("commands-groups-layout");
    let appearance = || msg!("commands-groups-appearance");
    let navigation = || msg!("commands-groups-navigation");
    let mut list = vec![
        Command::new(
            "palette.open",
            msg!("commands-palette-open"),
            general(),
            IconName::Command,
            Action::Palette,
        )
        .keys("Mod+K"),
        Command::new(
            "palette.commands",
            msg!("commands-palette-openCommands"),
            general(),
            IconName::Command,
            Action::PaletteCommands,
        )
        .keys("Mod+Shift+P"),
        Command::new(
            "shortcuts.help",
            msg!("commands-shortcuts-help"),
            general(),
            IconName::Keyboard,
            Action::ShortcutsHelp,
        )
        .keys("Mod+/"),
        Command::new(
            "layout.toggleSidebar",
            msg!("commands-layout-toggleSidebar"),
            layout(),
            IconName::PanelLeft,
            Action::ToggleSidebar,
        )
        .keys("Mod+B"),
        Command::new(
            "layout.toggleBottomPanel",
            msg!("commands-layout-toggleBottomPanel"),
            layout(),
            IconName::PanelBottom,
            Action::ToggleBottom,
        )
        .keys("Mod+J"),
        Command::new(
            "layout.toggleRightPanel",
            msg!("commands-layout-toggleRightPanel"),
            layout(),
            IconName::PanelRight,
            Action::ToggleRight,
        )
        .keys("Mod+Alt+B"),
        Command::new(
            "sidebar.customize",
            msg!("commands-layout-customizeSidebar"),
            layout(),
            IconName::SlidersHorizontal,
            Action::CustomizeSidebar,
        ),
        Command::new(
            "notifications.open",
            msg!("commands-notifications-open"),
            general(),
            IconName::Bell,
            Action::Notifications,
        )
        .keywords(&["notification", "bell", "alerts", "inbox"]),
        Command::new(
            "notifications.doNotDisturb",
            msg!("commands-notifications-doNotDisturb"),
            general(),
            IconName::Moon,
            Action::DoNotDisturb,
        )
        .keywords(&["notification", "quiet", "silent", "mute", "focus"]),
        Command::new(
            "theme.dark",
            msg!("commands-theme-dark"),
            appearance(),
            IconName::Moon,
            Action::Theme("dark"),
        ),
        Command::new(
            "theme.light",
            msg!("commands-theme-light"),
            appearance(),
            IconName::Sun,
            Action::Theme("light"),
        ),
        Command::new(
            "theme.system",
            msg!("commands-theme-system"),
            appearance(),
            IconName::Monitor,
            Action::Theme("system"),
        ),
        Command::new(
            "appearance.zoomIn",
            msg!("commands-zoom-in"),
            appearance(),
            IconName::Plus,
            Action::Zoom(Zoom::In),
        )
        .keys("Mod+Plus")
        .keywords(&["zoom", "scale", "bigger", "larger"]),
        Command::new(
            "appearance.zoomOut",
            msg!("commands-zoom-out"),
            appearance(),
            IconName::Minus,
            Action::Zoom(Zoom::Out),
        )
        .keys("Mod+-")
        .keywords(&["zoom", "scale", "smaller"]),
        Command::new(
            "appearance.zoomReset",
            msg!("commands-zoom-reset"),
            appearance(),
            IconName::RotateCcw,
            Action::Zoom(Zoom::Reset),
        )
        .keys("Mod+0")
        .keywords(&["zoom", "scale", "reset", "100"]),
    ];
    for page in Page::ALL {
        let mut command = Command::new(
            &format!("nav.{}", page.id()),
            page.label(),
            navigation(),
            page.icon(),
            Action::Go(Route::of(page)),
        );
        if let Some(keys) = page.shortcut() {
            command = command.keys(keys);
        }
        list.push(command);
    }
    let projects = || msg!("commands-groups-projects");
    list.push(
        Command::new(
            "workspaces.switch",
            msg!("commands-workspaces-switch"),
            projects(),
            IconName::Layers,
            Action::Workspaces,
        )
        .keys("Mod+Alt+W")
        .keywords(&["workspace", "context"]),
    );
    list.push(
        Command::new(
            "search.rebuild",
            msg!("commands-search-rebuild"),
            projects(),
            IconName::RefreshCw,
            Action::RebuildSearch,
        )
        .keywords(&["index", "fts", "search"]),
    );
    list.push(
        Command::new(
            "projects.goTo",
            msg!("commands-projects-goTo"),
            projects(),
            IconName::FolderGit2,
            Action::GoToProject,
        )
        .keys("Mod+P")
        .keywords(&["project", "open", "switch"]),
    );
    list.push(
        Command::new(
            "tasks.new",
            msg!("commands-tasks-new"),
            msg!("commands-groups-tasks"),
            IconName::ListTodo,
            Action::NewTask,
        )
        .keys("Mod+Shift+N")
        .keywords(&["task", "todo", "add", "create"]),
    );
    list.push(
        Command::new(
            "notes.new",
            msg!("commands-notes-new"),
            msg!("commands-groups-notes"),
            IconName::NotebookPen,
            Action::NewNote,
        )
        .keys("Mod+Alt+N")
        .keywords(&["note", "write", "add", "create", "quick"]),
    );
    list.push(
        Command::new(
            "notes.today",
            msg!("commands-notes-today"),
            msg!("commands-groups-notes"),
            IconName::Calendar,
            Action::TodayNote,
        )
        .keywords(&["note", "today", "daily", "journal", "day"]),
    );
    list.push(
        Command::new(
            "snippets.new",
            msg!("commands-snippets-new"),
            msg!("commands-groups-snippets"),
            IconName::Braces,
            Action::NewSnippet,
        )
        .keywords(&["snippet", "code", "add", "create"]),
    );
    list.push(
        Command::new(
            "snippets.fromSelection",
            msg!("commands-snippets-fromSelection"),
            msg!("commands-groups-snippets"),
            IconName::Braces,
            Action::SnippetFromSelection,
        )
        .keys("Mod+Alt+S")
        .keywords(&["snippet", "selection", "selected", "save"]),
    );
    list.push(
        Command::new(
            "projects.goToFile",
            msg!("commands-projects-goToFile"),
            projects(),
            IconName::File,
            Action::GoToFile,
        )
        .keys("Mod+P")
        .keywords(&["file", "search", "find", "open"]),
    );
    list.push(
        Command::new(
            "editor.goToSymbol",
            msg!("commands-editor-goToSymbol"),
            projects(),
            IconName::List,
            Action::GoToSymbol,
        )
        .keys("Mod+Shift+O")
        .keywords(&["outline", "symbol", "function", "heading"]),
    );
    list.push(
        Command::new(
            "editor.goToName",
            msg!("commands-editor-goToName"),
            projects(),
            IconName::Braces,
            Action::GoToName,
        )
        .keys("Mod+T")
        .keywords(&["symbol", "function", "type", "class", "workspace"]),
    );
    list.push(
        Command::new(
            "git.switchBranch",
            msg!("commands-git-switchBranch"),
            msg!("commands-groups-git"),
            IconName::GitBranch,
            Action::SwitchBranch,
        )
        .keys("Mod+Shift+B")
        .keywords(&["branch", "checkout", "switch"]),
    );
    list.push(
        Command::new(
            "git.repositories",
            msg!("commands-git-repositories"),
            msg!("commands-groups-git"),
            IconName::FolderGit2,
            Action::Go(Route::Repositories),
        )
        .keywords(&["git", "repositories", "status"]),
    );
    list.extend(terminal_commands());
    list.push(
        Command::new(
            "navigation.back",
            msg!("commands-navigation-back"),
            navigation(),
            IconName::ArrowLeft,
            Action::Back,
        )
        .keys("Alt+Left")
        .keywords(&["history", "previous"]),
    );
    list.push(
        Command::new(
            "navigation.forward",
            msg!("commands-navigation-forward"),
            navigation(),
            IconName::ArrowRight,
            Action::Forward,
        )
        .keys("Alt+Right")
        .keywords(&["history", "next"]),
    );
    list.push(
        Command::new(
            "projects.refresh",
            msg!("commands-projects-refresh"),
            projects(),
            IconName::RefreshCw,
            Action::RefreshProjects,
        )
        .keywords(&["scan", "github", "refresh"]),
    );
    list.push(
        Command::new(
            "projects.scanFolder",
            msg!("commands-projects-scanFolder"),
            projects(),
            IconName::FolderSearch,
            Action::ScanFolder,
        )
        .keywords(&["scan", "search", "folder", "drive"]),
    );
    list
}

/// The commands matching `query`, best first: indices into `texts` (the
/// title of each command followed by its keywords). Case and accents are
/// ignored ("theme" finds "Thème"); an empty query keeps every command in
/// its order.
#[must_use]
pub fn rank(texts: &[String], query: &str) -> Vec<usize> {
    use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
    use nucleo_matcher::{Config, Matcher};

    if query.trim().is_empty() {
        return (0..texts.len()).collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let indexed: Vec<(usize, &str)> = texts.iter().map(String::as_str).enumerate().collect();
    let mut scored: Vec<(usize, u32)> = indexed
        .iter()
        .filter_map(|(i, text)| {
            let mut buf = Vec::new();
            pattern
                .score(nucleo_matcher::Utf32Str::new(text, &mut buf), &mut matcher)
                .map(|score| (*i, score))
        })
        .collect();
    // Stable: equal scores keep the order of the palette.
    scored.sort_by_key(|s| std::cmp::Reverse(s.1));
    scored.into_iter().map(|(i, _)| i).collect()
}

/// The commands of the terminals.
#[allow(clippy::too_many_lines, reason = "one command after the other")]
fn terminal_commands() -> Vec<Command> {
    let group = || msg!("commands-groups-terminal");
    let t = |id: &str, title: Msg, icon: IconName, command: TerminalCommand| {
        Command::new(id, title, group(), icon, Action::Terminal(command))
    };
    vec![
        t(
            "terminal.newTab",
            msg!("commands-terminal-new"),
            IconName::SquareTerminal,
            TerminalCommand::New,
        )
        .keys("Mod+Shift+T")
        .keywords(&["terminal", "shell", "console"]),
        t(
            "terminal.splitRight",
            msg!("terminal-tabs-splitRight"),
            IconName::Columns2,
            TerminalCommand::SplitRight,
        )
        .keywords(&["terminal", "pane"]),
        t(
            "terminal.splitDown",
            msg!("terminal-tabs-splitDown"),
            IconName::Rows2,
            TerminalCommand::SplitDown,
        )
        .keywords(&["terminal", "pane"]),
        t(
            "terminal.closePane",
            msg!("terminal-shortcuts-closePane"),
            IconName::X,
            TerminalCommand::Close,
        )
        .keys("Mod+Shift+W")
        .in_terminal(),
        t(
            "terminal.zoom",
            msg!("terminal-shortcuts-zoom"),
            IconName::Maximize2,
            TerminalCommand::Zoom,
        )
        .keys("Mod+Shift+Enter")
        .in_terminal(),
        t(
            "terminal.nextTab",
            msg!("terminal-shortcuts-nextTab"),
            IconName::ArrowRight,
            TerminalCommand::NextTab,
        )
        .keys("Ctrl+Tab")
        .in_terminal(),
        t(
            "terminal.previousTab",
            msg!("terminal-shortcuts-previousTab"),
            IconName::ArrowLeft,
            TerminalCommand::PreviousTab,
        )
        .keys("Ctrl+Shift+Tab")
        .in_terminal(),
        t(
            "terminal.previousCommand",
            msg!("terminal-shortcuts-previousCommand"),
            IconName::ArrowUp,
            TerminalCommand::PreviousCommand,
        )
        .keys("Mod+Shift+Up")
        .in_terminal(),
        t(
            "terminal.nextCommand",
            msg!("terminal-shortcuts-nextCommand"),
            IconName::ArrowDown,
            TerminalCommand::NextCommand,
        )
        .keys("Mod+Shift+Down")
        .in_terminal(),
        t(
            "terminal.explain",
            msg!("terminal-explain"),
            IconName::Sparkles,
            TerminalCommand::Explain,
        ),
        t(
            "terminal.paneLeft",
            msg!("terminal-shortcuts-paneLeft"),
            IconName::ArrowLeft,
            TerminalCommand::Pane(Direction::Left),
        )
        .keys("Alt+Left")
        .in_terminal(),
        t(
            "terminal.paneRight",
            msg!("terminal-shortcuts-paneRight"),
            IconName::ArrowRight,
            TerminalCommand::Pane(Direction::Right),
        )
        .keys("Alt+Right")
        .in_terminal(),
        t(
            "terminal.paneUp",
            msg!("terminal-shortcuts-paneUp"),
            IconName::ArrowUp,
            TerminalCommand::Pane(Direction::Up),
        )
        .keys("Alt+Up")
        .in_terminal(),
        t(
            "terminal.paneDown",
            msg!("terminal-shortcuts-paneDown"),
            IconName::ArrowDown,
            TerminalCommand::Pane(Direction::Down),
        )
        .keys("Alt+Down")
        .in_terminal(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_unique_and_shortcuts_parse() {
        let list = all();
        let mut ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), list.len());
        for command in &list {
            if let Some(keys) = command.keys {
                assert!(
                    nexora_ui::shortcuts::parse_sequence(keys, false).is_ok(),
                    "{keys}"
                );
            }
        }
    }

    #[test]
    fn zoom_moves_by_steps_and_stays_within_the_range() {
        assert_eq!(Zoom::In.apply(100), 110);
        assert_eq!(Zoom::Out.apply(100), 90);
        assert_eq!(Zoom::In.apply(150), 150);
        assert_eq!(Zoom::Out.apply(80), 80);
        // A value set by hand between two steps goes to the next one.
        assert_eq!(Zoom::In.apply(105), 110);
        assert_eq!(Zoom::Out.apply(105), 100);
        assert_eq!(Zoom::Reset.apply(140), 100);
    }

    #[test]
    fn zoom_keys_are_read_from_the_typed_character() {
        let zoom = |keys: &'static str| Zoom::of_keystroke(&gpui::Keystroke::parse(keys).unwrap());
        assert_eq!(zoom("ctrl-="), Some(Zoom::In));
        assert_eq!(zoom("ctrl-shift-+"), Some(Zoom::In));
        assert_eq!(zoom("ctrl--"), Some(Zoom::Out));
        assert_eq!(zoom("ctrl-0"), Some(Zoom::Reset));
        assert_eq!(zoom("-"), None);
        assert_eq!(zoom("ctrl-alt--"), None);
        assert_eq!(zoom("ctrl-k"), None);
    }

    #[test]
    fn ranking_ignores_case_and_accents_and_puts_the_best_first() {
        let texts: Vec<String> = [
            "Utiliser le thème sombre",
            "Paramètres",
            "Basculer le panneau inférieur",
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(rank(&texts, "THEME"), [0]);
        assert_eq!(rank(&texts, "parametres"), [1]);
        assert_eq!(rank(&texts, ""), [0, 1, 2]);
        assert_eq!(rank(&texts, "zzz"), Vec::<usize>::new());
        let texts: Vec<String> = ["Go to a project", "Toggle sidebar", "Tasks"]
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(rank(&texts, "tasks").first(), Some(&2));
    }
}
