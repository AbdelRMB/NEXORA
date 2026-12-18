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
    /// Lists the keyboard shortcuts.
    ShortcutsHelp,
    /// Opens or closes the sidebar.
    ToggleSidebar,
    /// Opens or closes the bottom panel.
    ToggleBottom,
    /// Opens or closes the details panel.
    ToggleRight,
    /// Reorders and hides the sidebar entries.
    CustomizeSidebar,
    /// Sets the theme setting (`dark`, `light`, `system`).
    Theme(&'static str),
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
    /// Opens "Go to a project".
    GoToProject,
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
