//! Every setting of the application. Keys, types, bounds and defaults of
//! released settings never change, so that stored values are kept.

use crate::{Definition, Kind};

/// Interface language (`system`, `en`, `fr`, `en-XA` for pseudo-localisation).
pub const LANGUAGE: &str = "general.language";
/// Start NEXORA when the user signs in to Windows.
pub const START_WITH_SYSTEM: &str = "general.startWithSystem";
/// Page shown at startup: `last` (where the user left), `dashboard` or
/// `projects`.
pub const START_PAGE: &str = "general.startPage";
/// `system`, `dark` or `light`.
pub const THEME: &str = "appearance.theme";
/// Accent colour, `#rrggbb`.
pub const ACCENT: &str = "appearance.accent";
/// Fewer animations.
pub const REDUCE_MOTION: &str = "appearance.reduceMotion";
/// Body text size of the interface, in points (13 by default).
pub const FONT_SIZE: &str = "appearance.fontSize";
/// Row spacing: `compact`, `comfortable` or `spacious`.
pub const DENSITY: &str = "appearance.density";
/// Interface scale, in percent.
pub const SCALE: &str = "appearance.scale";
/// Mica backdrop behind the window (Windows 11 22H2 and later).
pub const TRANSPARENCY: &str = "appearance.transparency";
/// `debug`, `info`, `warn` or `error`.
pub const LOG_LEVEL: &str = "advanced.logLevel";
/// The default accent colour (indigo).
pub const DEFAULT_ACCENT: &str = "#5b5bd6";

/// Daily database backup.
pub const BACKUP_DAILY: &str = "backup.daily";
/// Number of daily backups kept.
pub const BACKUP_KEEP: &str = "backup.keep";

/// `full_computer` or `selected_roots`.
pub const DISCOVERY_MODE: &str = "discovery.mode";
/// Look for repositories inside repositories.
pub const DISCOVERY_NESTED: &str = "discovery.nestedRepositories";
/// Follow symbolic links and junctions.
pub const DISCOVERY_FOLLOW_LINKS: &str = "discovery.followSymlinks";
/// Include bare repositories.
pub const DISCOVERY_BARE: &str = "discovery.includeBare";
/// Parallel walkers (0: automatic).
pub const DISCOVERY_CONCURRENCY: &str = "discovery.concurrency";
/// Deepest folder level walked.
pub const DISCOVERY_MAX_DEPTH: &str = "discovery.maxDepth";
/// Minutes between verifications of the known projects (0: off).
pub const DISCOVERY_VERIFY_INTERVAL: &str = "discovery.verifyInterval";
/// Repositories watched for changes (0: off).
pub const DISCOVERY_WATCH_LIMIT: &str = "discovery.watchLimit";
/// Hours between full scans (0: off).
pub const DISCOVERY_RESCAN_INTERVAL: &str = "discovery.rescanInterval";
/// Scan only when the computer is idle.
pub const DISCOVERY_RESCAN_IDLE: &str = "discovery.rescanWhenIdle";
/// Scan only on mains power.
pub const DISCOVERY_RESCAN_ON_POWER: &str = "discovery.rescanOnPower";
/// Pause the scan on battery.
pub const DISCOVERY_PAUSE_ON_BATTERY: &str = "discovery.pauseOnBattery";
/// Slow the scan down when the computer is busy.
pub const DISCOVERY_THROTTLE: &str = "discovery.throttleWhenBusy";
/// List submodules as projects.
pub const DISCOVERY_SUBMODULES: &str = "discovery.submodulesAsProjects";

/// Identifier of the default editor (empty: the first detected).
pub const EDITOR_DEFAULT: &str = "editor.default";
/// Custom command line with `{path}`, `{file}`, `{line}`, `{column}`.
pub const EDITOR_CUSTOM: &str = "editor.customCommand";
/// When the built-in editor writes the files by itself: `off`, `delay`
/// (once typing pauses) or `focus` (when it loses the focus).
pub const EDITOR_AUTO_SAVE: &str = "editor.autoSave";
/// The font of the built-in editor; empty: the monospace font of NEXORA.
pub const EDITOR_FONT_FAMILY: &str = "editor.fontFamily";
/// The size of its text, in pixels.
pub const EDITOR_FONT_SIZE: &str = "editor.fontSize";
/// The height of its lines, in percent of the size.
pub const EDITOR_LINE_HEIGHT: &str = "editor.lineHeight";
/// What a workspace switch does to the terminals of the workspace left:
/// `keep` them running, or `close` them (reopened on the way back).
pub const WORKSPACE_TERMINALS: &str = "workspaces.terminalsOnSwitch";
/// Spaces and tabs drawn in the built-in editor.
pub const EDITOR_WHITESPACE: &str = "editor.showWhitespace";
/// A line at each level of indentation in the built-in editor.
pub const EDITOR_INDENT_GUIDES: &str = "editor.indentGuides";
/// Long lines wrap at the width of the built-in editor (Alt+Z).
pub const EDITOR_WORD_WRAP: &str = "editor.wordWrap";
/// Signs that follow each other are drawn as one in the built-in editor.
pub const EDITOR_LIGATURES: &str = "editor.ligatures";
/// The whole text in small beside the built-in editor.
pub const EDITOR_MINIMAP: &str = "editor.minimap";
/// Who last changed the line of the cursor, told after it.
pub const EDITOR_INLINE_BLAME: &str = "editor.inlineBlame";
/// A new level is indented with spaces, in a file that does not tell.
pub const EDITOR_INSERT_SPACES: &str = "editor.insertSpaces";
/// The columns of a level, in a file that does not tell.
pub const EDITOR_TAB_SIZE: &str = "editor.tabSize";
/// Saving removes the spaces at the end of lines and ends the file with a
/// line break, where `.editorconfig` says nothing.
pub const EDITOR_TIDY: &str = "editor.tidyOnSave";
/// Words offered while typing, by the language server.
pub const EDITOR_SUGGEST: &str = "editor.suggest";
/// The language server lays a file out before it is saved.
pub const EDITOR_FORMAT_ON_SAVE: &str = "editor.formatOnSave";
/// Types and names of parameters told in the text.
pub const EDITOR_INLAY_HINTS: &str = "editor.inlayHints";
/// Language servers of the user: `ext, ext: command; …`.
pub const EDITOR_LANGUAGE_SERVERS: &str = "editor.languageServers";
/// The projects whose language servers may run or not, as JSON.
pub const EDITOR_TRUSTED: &str = "editor.trustedProjects";
/// The keys the user changed, by command, as JSON.
pub const SHORTCUTS: &str = "shortcuts.custom";
/// The outline of the file beside its text.
pub const EDITOR_OUTLINE: &str = "editor.outline";
/// The pause, in milliseconds, before an automatic save.
pub const EDITOR_AUTO_SAVE_DELAY: &str = "editor.autoSaveDelay";

/// Path of `git.exe` (empty: found in `PATH`).
pub const GIT_PATH: &str = "git.path";
/// `ff-only`, `rebase` or `merge`.
pub const GIT_PULL_STRATEGY: &str = "git.pullStrategy";
/// Fetch in the background.
pub const GIT_AUTO_FETCH: &str = "git.autoFetch";
/// Minutes between background fetches.
pub const GIT_AUTO_FETCH_INTERVAL: &str = "git.autoFetchInterval";
/// Comma-separated protected branch names.
pub const GIT_PROTECTED_BRANCHES: &str = "git.protectedBranches";
/// Minutes between GitHub synchronisations (`off`, `15`, `60`, `360`).
pub const GITHUB_SYNC_INTERVAL: &str = "github.syncInterval";
/// Folder of the repositories cloned and created (empty: the default one).
pub const GITHUB_FOLDER: &str = "github.folder";

/// Look for updates at start and every day.
pub const UPDATES_AUTO_CHECK: &str = "updates.autoCheck";
/// `stable` or `beta`.
pub const UPDATES_CHANNEL: &str = "updates.channel";

/// Custom shell (absolute `.exe` or `.com`).
pub const TERMINAL_CUSTOM_SHELL_PATH: &str = "terminal.customShellPath";
/// Arguments of the custom shell.
pub const TERMINAL_CUSTOM_SHELL_ARGS: &str = "terminal.customShellArgs";
/// Terminal font (empty: the interface font).
pub const TERMINAL_FONT_FAMILY: &str = "terminal.fontFamily";
/// Font size of the terminal.
pub const TERMINAL_FONT_SIZE: &str = "terminal.fontSize";
/// Line height, in percent of the size.
pub const TERMINAL_LINE_HEIGHT: &str = "terminal.lineHeight";
/// `block`, `bar` or `underline`.
pub const TERMINAL_CURSOR_STYLE: &str = "terminal.cursorStyle";
/// Blinking cursor.
pub const TERMINAL_CURSOR_BLINK: &str = "terminal.cursorBlink";
/// Copy the selection automatically.
pub const TERMINAL_COPY_ON_SELECT: &str = "terminal.copyOnSelect";
/// `copyPaste`, `paste` or `none`.
pub const TERMINAL_RIGHT_CLICK: &str = "terminal.rightClick";
/// Confirm a paste of several lines.
pub const TERMINAL_WARN_PASTE: &str = "terminal.warnMultilinePaste";
/// The shells tell of their commands (experimental).
pub const TERMINAL_INTEGRATION: &str = "terminal.shellIntegration";
/// Identifier of the default shell (empty: automatic).
pub const TERMINAL_DEFAULT_SHELL: &str = "terminal.defaultShell";
/// Terminals open at once.
pub const TERMINAL_MAX_SESSIONS: &str = "terminal.maxSessions";
/// Output kept per terminal, in MB.
pub const TERMINAL_SCROLLBACK: &str = "terminal.scrollbackMB";
/// Reopen the terminals at startup.
pub const TERMINAL_RESTORE: &str = "terminal.restore";
/// Show their previous output again.
pub const TERMINAL_RESTORE_CONTENT: &str = "terminal.restoreContent";
/// Run the approved startup commands when reopening.
pub const TERMINAL_RUN_STARTUP: &str = "terminal.runStartupOnRestore";

/// How each category of notifications is announced: `toast`, `center`,
/// `system` and `sound`, separated by commas (empty: never).
pub const NOTIFY_GIT: &str = "notifications.git";
/// See [`NOTIFY_GIT`].
pub const NOTIFY_GITHUB: &str = "notifications.github";
/// See [`NOTIFY_GIT`].
pub const NOTIFY_TERMINAL: &str = "notifications.terminal";
/// See [`NOTIFY_GIT`].
pub const NOTIFY_TASKS: &str = "notifications.tasks";
/// See [`NOTIFY_GIT`].
pub const NOTIFY_DISCOVERY: &str = "notifications.discovery";
/// See [`NOTIFY_GIT`].
pub const NOTIFY_EXTENSIONS: &str = "notifications.extensions";
/// Notifications of Windows even while the window of NEXORA is used.
pub const NOTIFY_SYSTEM_ALWAYS: &str = "notifications.systemAlways";
/// Do not disturb: notifications only go to the notification centre.
pub const DO_NOT_DISTURB: &str = "notifications.doNotDisturb";
/// Do not disturb every day between two times.
pub const QUIET_HOURS: &str = "notifications.quietHours";
/// Start of the quiet hours, `HH:MM`.
pub const QUIET_FROM: &str = "notifications.quietFrom";
/// End of the quiet hours, `HH:MM` (the next day when before the start).
pub const QUIET_TO: &str = "notifications.quietTo";
/// Errors are announced even when not to disturb.
pub const QUIET_LETS_ERRORS: &str = "notifications.quietLetsErrors";

/// Commits by day in the statistics.
pub const STATS_COMMITS: &str = "statistics.commits";
/// Tasks finished in the statistics.
pub const STATS_TASKS: &str = "statistics.tasks";
/// Terminals and commands in the statistics.
pub const STATS_TERMINALS: &str = "statistics.terminals";
/// Time spent by project; nothing is written while it is off.
pub const STATS_TIME: &str = "statistics.time";
/// Keeps the texts searched in the palette.
pub const SEARCH_HISTORY: &str = "search.history";
/// The names of the dependencies may be asked to a public service.
pub const CHECK_DEPENDENCIES: &str = "privacy.checkDependencies";

const fn matching(
    key: &'static str,
    default: &'static str,
    pattern: &'static str,
    category: &'static str,
) -> Definition {
    Definition::new(
        key,
        Kind::String {
            max_length: 64,
            pattern: Some(pattern),
        },
        crate::Default::String(default),
        category,
    )
}

/// The channels of a category: chosen in a table of their own.
/// Shown by a view of its own, not in the search.
const fn hidden(mut definition: Definition) -> Definition {
    definition.hidden = true;
    definition
}

const fn channels(key: &'static str) -> Definition {
    let mut definition = matching(
        key,
        "toast,center,system",
        "^(|(toast|center|system|sound)(,(toast|center|system|sound))*)$",
        "notifications",
    );
    definition.hidden = true;
    definition
}

const fn time(key: &'static str, default: &'static str) -> Definition {
    matching(key, default, "^([01][0-9]|2[0-3]):[0-5][0-9]$", "notifications")
}

const fn int(key: &'static str, default: i64, min: i64, max: i64, category: &'static str) -> Definition {
    Definition::new(
        key,
        Kind::Int { min, max },
        crate::Default::Int(default),
        category,
    )
}

const fn boolean(key: &'static str, default: bool, category: &'static str) -> Definition {
    Definition::new(key, Kind::Bool, crate::Default::Bool(default), category)
}

const fn text(
    key: &'static str,
    default: &'static str,
    max_length: usize,
    category: &'static str,
) -> Definition {
    Definition::new(
        key,
        Kind::String {
            max_length,
            pattern: None,
        },
        crate::Default::String(default),
        category,
    )
}

const fn choice(
    key: &'static str,
    default: &'static str,
    options: &'static [&'static str],
    category: &'static str,
) -> Definition {
    Definition::new(
        key,
        Kind::Enum { options },
        crate::Default::String(default),
        category,
    )
}

/// Every setting of the application.
#[must_use]
#[allow(clippy::too_many_lines)] // One line per setting.
pub fn all() -> Vec<Definition> {
    vec![
        // Core.
        Definition::new(
            LANGUAGE,
            Kind::String {
                max_length: 16,
                // Any language: one this version lacks follows Windows.
                pattern: Some("^(system|[a-z]{2,3}(-[A-Za-z]{2,4})?)$"),
            },
            crate::Default::String("system"),
            "general",
        ),
        boolean(START_WITH_SYSTEM, false, "general"),
        choice(START_PAGE, "last", &["last", "dashboard", "projects"], "general"),
        choice(THEME, "system", &["system", "dark", "light"], "appearance"),
        Definition::new(
            ACCENT,
            Kind::String {
                max_length: 256,
                pattern: Some("^#[0-9a-fA-F]{6}$"),
            },
            crate::Default::String(DEFAULT_ACCENT),
            "appearance",
        ),
        boolean(REDUCE_MOTION, false, "appearance"),
        int(FONT_SIZE, 13, 11, 20, "appearance"),
        choice(
            DENSITY,
            "comfortable",
            &["compact", "comfortable", "spacious"],
            "appearance",
        ),
        int(SCALE, 100, 80, 150, "appearance"),
        boolean(TRANSPARENCY, false, "appearance"),
        hidden(text(SHORTCUTS, "", 16_384, "shortcuts")),
        choice(LOG_LEVEL, "info", &["debug", "info", "warn", "error"], "advanced"),
        // Backups.
        boolean(BACKUP_DAILY, true, "backup"),
        int(BACKUP_KEEP, 7, 1, 60, "backup"),
        // Updates.
        boolean(UPDATES_AUTO_CHECK, true, "updates"),
        choice(UPDATES_CHANNEL, "stable", &["stable", "beta"], "updates"),
        // Discovery.
        choice(
            DISCOVERY_MODE,
            "full_computer",
            &["full_computer", "selected_roots"],
            "discovery",
        ),
        boolean(DISCOVERY_NESTED, false, "discovery"),
        boolean(DISCOVERY_FOLLOW_LINKS, false, "discovery"),
        boolean(DISCOVERY_BARE, false, "discovery"),
        int(DISCOVERY_CONCURRENCY, 0, 0, 16, "discovery"),
        int(DISCOVERY_MAX_DEPTH, 64, 1, 64, "discovery"),
        int(DISCOVERY_VERIFY_INTERVAL, 15, 0, 1440, "discovery"),
        int(DISCOVERY_WATCH_LIMIT, 100, 0, 1000, "discovery"),
        int(DISCOVERY_RESCAN_INTERVAL, 24, 0, 168, "discovery"),
        boolean(DISCOVERY_RESCAN_IDLE, true, "discovery"),
        boolean(DISCOVERY_RESCAN_ON_POWER, true, "discovery"),
        boolean(DISCOVERY_PAUSE_ON_BATTERY, true, "discovery"),
        boolean(DISCOVERY_THROTTLE, true, "discovery"),
        boolean(DISCOVERY_SUBMODULES, false, "discovery"),
        // Editors.
        text(EDITOR_DEFAULT, "", 64, "editor"),
        text(EDITOR_CUSTOM, "", 1024, "editor"),
        text(EDITOR_LANGUAGE_SERVERS, "", 4096, "editor"),
        hidden(text(EDITOR_TRUSTED, "", 65_536, "editor")),
        choice(EDITOR_AUTO_SAVE, "off", &["off", "delay", "focus"], "editor"),
        int(EDITOR_AUTO_SAVE_DELAY, 1000, 200, 60_000, "editor"),
        text(EDITOR_FONT_FAMILY, "", 128, "editor"),
        int(EDITOR_FONT_SIZE, 13, 8, 32, "editor"),
        int(EDITOR_LINE_HEIGHT, 150, 100, 300, "editor"),
        boolean(EDITOR_WHITESPACE, false, "editor"),
        boolean(EDITOR_INDENT_GUIDES, true, "editor"),
        boolean(EDITOR_WORD_WRAP, false, "editor"),
        boolean(EDITOR_LIGATURES, true, "editor"),
        boolean(EDITOR_MINIMAP, false, "editor"),
        boolean(EDITOR_INLINE_BLAME, true, "editor"),
        boolean(EDITOR_SUGGEST, true, "editor"),
        boolean(EDITOR_FORMAT_ON_SAVE, false, "editor"),
        boolean(EDITOR_INLAY_HINTS, false, "editor"),
        boolean(EDITOR_OUTLINE, false, "editor"),
        boolean(EDITOR_INSERT_SPACES, true, "editor"),
        int(EDITOR_TAB_SIZE, 4, 1, 8, "editor"),
        boolean(EDITOR_TIDY, false, "editor"),
        choice(WORKSPACE_TERMINALS, "keep", &["keep", "close"], "general"),
        // Git and GitHub.
        text(GIT_PATH, "", 1024, "git"),
        choice(
            GIT_PULL_STRATEGY,
            "ff-only",
            &["ff-only", "rebase", "merge"],
            "git",
        ),
        boolean(GIT_AUTO_FETCH, false, "git"),
        int(GIT_AUTO_FETCH_INTERVAL, 15, 5, 1440, "git"),
        text(GIT_PROTECTED_BRANCHES, "main, master", 512, "git"),
        text(GITHUB_FOLDER, "", 1024, "github"),
        choice(GITHUB_SYNC_INTERVAL, "60", &["off", "15", "60", "360"], "github"),
        // Notifications.
        channels(NOTIFY_GIT),
        channels(NOTIFY_GITHUB),
        channels(NOTIFY_TERMINAL),
        channels(NOTIFY_TASKS),
        channels(NOTIFY_DISCOVERY),
        channels(NOTIFY_EXTENSIONS),
        boolean(NOTIFY_SYSTEM_ALWAYS, false, "notifications"),
        boolean(DO_NOT_DISTURB, false, "notifications"),
        boolean(QUIET_HOURS, false, "notifications"),
        time(QUIET_FROM, "22:00"),
        time(QUIET_TO, "08:00"),
        boolean(QUIET_LETS_ERRORS, true, "notifications"),
        // Search.
        boolean(SEARCH_HISTORY, true, "search"),
        boolean(CHECK_DEPENDENCIES, false, "privacy"),
        boolean(STATS_COMMITS, true, "statistics"),
        boolean(STATS_TASKS, true, "statistics"),
        boolean(STATS_TERMINALS, true, "statistics"),
        boolean(STATS_TIME, false, "statistics"),
        // Terminal.
        text(TERMINAL_CUSTOM_SHELL_PATH, "", 1024, "terminal"),
        text(TERMINAL_CUSTOM_SHELL_ARGS, "", 1024, "terminal"),
        Definition::new(
            TERMINAL_FONT_FAMILY,
            Kind::String {
                max_length: 256,
                pattern: Some(r"^[^;{}<>\\]*$"),
            },
            crate::Default::String(""),
            "terminal",
        ),
        int(TERMINAL_FONT_SIZE, 13, 8, 32, "terminal"),
        int(TERMINAL_LINE_HEIGHT, 120, 100, 200, "terminal"),
        choice(
            TERMINAL_CURSOR_STYLE,
            "block",
            &["block", "bar", "underline"],
            "terminal",
        ),
        boolean(TERMINAL_CURSOR_BLINK, true, "terminal"),
        boolean(TERMINAL_COPY_ON_SELECT, false, "terminal"),
        choice(
            TERMINAL_RIGHT_CLICK,
            "copyPaste",
            &["copyPaste", "paste", "none"],
            "terminal",
        ),
        boolean(TERMINAL_WARN_PASTE, true, "terminal"),
        boolean(TERMINAL_INTEGRATION, false, "terminal"),
        text(TERMINAL_DEFAULT_SHELL, "", 128, "terminal"),
        int(TERMINAL_MAX_SESSIONS, 50, 1, 100, "terminal"),
        int(TERMINAL_SCROLLBACK, 2, 1, 16, "terminal"),
        boolean(TERMINAL_RESTORE, true, "terminal"),
        boolean(TERMINAL_RESTORE_CONTENT, true, "terminal"),
        boolean(TERMINAL_RUN_STARTUP, false, "terminal"),
    ]
}
