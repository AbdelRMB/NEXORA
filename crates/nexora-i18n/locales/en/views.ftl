views-dashboard-commit = Commit
views-dashboard-description = Overview of your workspace
views-dashboard-platform = Platform
views-dashboard-version = Version
views-dashboard-activity-mine = My commits
views-dashboard-add = Add a widget
views-dashboard-attention-ahead =
    { $count ->
        [one] { $count } commit to push
       *[other] { $count } commits to push
    }
views-dashboard-attention-behind =
    { $count ->
        [one] { $count } commit to pull
       *[other] { $count } commits to pull
    }
views-dashboard-attention-changes =
    { $count ->
        [one] { $count } change
       *[other] { $count } changes
    }
views-dashboard-attention-conflicts =
    { $count ->
        [one] { $count } conflict
       *[other] { $count } conflicts
    }
views-dashboard-customize = Customize
views-dashboard-discovery-cancelled = The last search was stopped
views-dashboard-discovery-completed =
    { $count ->
        [one] Last search: { $count } repository found
       *[other] Last search: { $count } repositories found
    }
views-dashboard-discovery-failed = The last search failed
views-dashboard-discovery-never = No search for projects yet
views-dashboard-discovery-new =
    { $count ->
        [one] { $count } new project
       *[other] { $count } new projects
    }
views-dashboard-discovery-rescan = Search again
views-dashboard-discovery-running =
    { $count ->
        [one] Searching… { $count } repository found
       *[other] Searching… { $count } repositories found
    }
views-dashboard-done = Done
views-dashboard-editHint = Drag a widget by its handle to move it, or focus the handle and use the arrow keys.
views-dashboard-empty-favorites = No favorite projects
views-dashboard-empty-favoritesHint = Pin a project from the Projects view to see it here.
views-dashboard-empty-gitActivity = No commits yet
views-dashboard-empty-gitAttention = Everything is up to date
views-dashboard-empty-gitAttentionHint = No conflicts, changes or commits waiting.
views-dashboard-empty-myActivity = None of your commits found
views-dashboard-empty-recentProjects = No project opened yet
views-dashboard-empty-recentlyModified = No recent changes detected
views-dashboard-empty-shortcuts = No shortcuts
views-dashboard-empty-shortcutsHint = Add a project, a command, a note, a view or a web address with the + button.
views-dashboard-empty-terminals = No terminal open
views-dashboard-empty-terminalsHint = Open one from a project or the Terminals view.
views-dashboard-emptyDescription = Choose Customize, then Add a widget.
views-dashboard-emptyTitle = The dashboard is empty
views-dashboard-loadError = Unable to load the dashboard
views-dashboard-move = Move { $widget }
views-dashboard-narrower = Narrower
views-dashboard-openTerminal = Open a terminal
views-dashboard-remove = Remove the widget
views-dashboard-reset = Default layout
views-dashboard-seeAll = See all
views-dashboard-shorter = Shorter
views-dashboard-shortcuts-add = Add a shortcut
views-dashboard-shortcuts-commands = Saved commands
views-dashboard-shortcuts-projects = Projects
views-dashboard-shortcuts-remove = Remove the shortcut
views-dashboard-shortcuts-views = Views
views-dashboard-taller = Taller
views-dashboard-terminal-exited = Exited ({ $code })
views-dashboard-terminal-idle = Idle
views-dashboard-terminal-running = { $program }
views-dashboard-wider = Wider
views-dashboard-widgets-build = This build
views-dashboard-widgets-discovery = Project search
views-dashboard-widgets-favorites = Favorites
views-dashboard-widgets-gettingStarted = Getting started
views-dashboard-widgets-gitActivity = Recent Git activity
views-dashboard-widgets-gitAttention = Needs attention
views-dashboard-widgets-recentProjects = Recent projects
views-dashboard-widgets-recentlyModified = Recently modified
views-dashboard-widgets-shortcuts = Shortcuts
views-dashboard-widgets-terminals = Active terminals
views-project-about = About
views-project-activity = Recent activity
views-project-activityKinds-commit = Commit { $subject }
views-project-activityKinds-opened =
    { $target ->
         [editor] Opened in { $editor }
        *[other] Shown in the file explorer
    }
views-project-activityKinds-terminal = Terminal opened
views-project-ahead =
    { $count ->
         [one] { $count } commit ahead
        *[other] { $count } commits ahead
    }
views-project-behind =
    { $count ->
         [one] { $count } commit behind
        *[other] { $count } commits behind
    }
views-project-commands = Commands
views-project-commandsHint = Save commands in the Terminals tab to launch them from here.
views-project-copyPath = Copy the path
views-project-files = Files
views-project-git = Git
views-project-github = GitHub
views-project-language = Main language: { $language }
views-project-noActivity = Nothing yet.
views-project-noDescription = No description. Add one in the Settings tab.
views-project-noTechnology = No technology detected.
views-project-notFound = Project not found
views-project-notGit = This folder is not a Git repository.
views-project-openOnGitHub = Open on GitHub
views-project-overview = Overview
views-project-pathCopied = Path copied
views-project-sections = Project sections
views-project-settings-addTag = Add a tag
views-project-settings-color = Color
views-project-settings-description = Description
views-project-settings-name = Display name
views-project-settings-nameDescription = The folder stays { $folder }. Leave empty to show the folder name.
views-project-settings-removeTag = Remove the tag { $tag }
views-project-settings-removeTitle = Remove from NEXORA
views-project-settings-reset = Cancel the changes
views-project-settings-save = Save
views-project-settings-saved = Project saved
views-project-settings-status = Status
views-project-settings-statusDescription = Archived projects leave the default list but stay searchable; hidden ones only appear in the Hidden view.
views-project-settings-tags = Tags
views-project-soon-git = Changes, commits, branches and history of the repository, without leaving NEXORA.
views-project-soonTitle = { $module }: coming soon
views-project-tabs-files = Editor
views-project-tabs-git = Git
views-project-tabs-notes = Notes
views-project-tabs-overview = Overview
views-project-tabs-settings = Settings
views-project-tabs-tasks = Tasks
views-project-tabs-terminals = Terminals
views-project-technologies = Technologies
views-project-terminals = Terminals

views-environments-description = The development tools found on this computer. NEXORA installs nothing.
views-environments-refresh = Read the tools again
views-environments-reading = Reading the tools…
views-environments-none = No known tool
views-environments-tools = Tools
views-environments-summary = { $found } of { $total } tools found
views-environments-installed = Version { $version }
views-environments-missing = Not installed
views-environments-storeAlias = Microsoft Store alias
views-environments-failed = Unreadable version
views-environments-installs = { $count } installations
views-environments-install = Install
views-environments-active = Active
views-environments-aliasNote = Store alias, not an installation
views-environments-showPath = Show the PATH folders
views-environments-hidePath = Hide the PATH folders
views-environments-duplicate = Duplicate
views-environments-notFound = Not found
views-environments-expected = Environment
views-environments-noExpected = This project names no tool version.
views-environments-sources = Read from .nvmrc, package.json, go.mod, rust-toolchain, pyproject.toml, .tool-versions, global.json…
views-environments-mismatch = This project expects { $tool } { $expected }, { $installed } is installed.
views-environments-fit-compatible = Compatible
views-environments-fit-incompatible = Incompatible
views-environments-fit-missing = Missing
views-environments-fit-unknown = Unknown
views-environments-variables = Environment variables
views-environments-variablesHint = They are given to the terminals and commands of the project (default profile). Secret values stay in the Windows vault.
views-environments-noVars = No variable in this profile.
views-environments-key = Name
views-environments-keyHint = VARIABLE_NAME
views-environments-value = Value
views-environments-secret = Secret
views-environments-add = Add
views-environments-reveal = Show or hide the value
views-environments-copy = Copy the value
views-environments-copied = Value copied
views-environments-deleteVar = Delete the variable
views-environments-profileDefault = { $name } (default)
views-environments-makeDefault = Make default
views-environments-deleteProfile = Delete the profile
views-environments-newProfile = New profile
views-environments-profileHint = test
views-environments-addProfile = Add the profile
views-environments-import = Import { $file }
views-environments-imported = { $count } variables imported
views-dashboard-empty-pinnedNotes = No pinned notes
views-dashboard-empty-pinnedNotesHint = Pin a note from its menu to keep it here.
views-dashboard-empty-tasks = Nothing to do right now
views-dashboard-empty-tasksHint = Late tasks, those due today and those in progress show here.
views-dashboard-widgets-notifications = Notifications
views-dashboard-widgets-pinnedNotes = Pinned notes
views-dashboard-widgets-tasks = Tasks to do
views-dashboard-widgets-gitHub = GitHub activity
views-dashboard-presets = Layouts
views-dashboard-preset-code = Code focus
views-dashboard-preset-review = GitHub review
views-dashboard-preset-planning = Project management
views-dashboard-undo = Undo
views-dashboard-replaced = Layout replaced
views-dashboard-gallery = Widgets
views-dashboard-galleryClose = Close the gallery
views-dashboard-galleryHint = Click a widget to add it at the end, or drag it to its place.
views-dashboard-galleryEmpty = Every widget is on the dashboard.
views-dashboard-github-failed = The last workflow failed
views-dashboard-empty-gitHub = Nothing is waiting for you on GitHub
views-dashboard-empty-gitHubHint = Failed workflows, reviews asked and your open pull requests appear here.
views-dashboard-about-recentProjects = The projects you opened last, with their editor and terminal.
views-dashboard-about-favorites = Your pinned projects, with their branch and Git state.
views-dashboard-about-recentlyModified = The projects whose files changed last.
views-dashboard-about-gitAttention = Repositories with conflicts, changes or commits to push or pull.
views-dashboard-about-terminals = The open terminals and what runs in them.
views-dashboard-about-gitActivity = The last commit of each repository, or only yours.
views-dashboard-about-gitHub = Failed workflows, pull requests to review and your own.
views-dashboard-about-tasks = Tasks late, due today or in progress.
views-dashboard-about-notifications = The latest notifications.
views-dashboard-about-pinnedNotes = The notes you pinned.
views-dashboard-about-shortcuts = Buttons for a project, a saved command or a view.
views-dashboard-about-discovery = The last search for projects and what it found.
views-dashboard-about-gettingStarted = The first steps in NEXORA.
views-dashboard-about-build = Version, commit and platform.
views-environments-managers = Version managers
views-environments-noVersions = No version installed with it
views-environments-showVars = Show the system variables
views-environments-hideVars = Hide the system variables
views-environments-varsHint = Read only. The values that look like secrets stay hidden.
views-environments-hidden = Hidden value
views-project-tabs-dependencies = Dependencies
views-dependencies-search = Search a dependency
views-dependencies-count =
    { $count ->
        [one] { $count } dependency
       *[other] { $count } dependencies
    }
views-dependencies-refresh = Read the manifests again
views-dependencies-none = No dependency declared
views-dependencies-noneHint = NEXORA reads package.json, Cargo.toml, go.mod, pyproject.toml, requirements.txt, pom.xml and composer.json.
views-dependencies-noMatch = No dependency matches
views-dependencies-invalid = Not valid
views-dependencies-anyVersion = Any version
views-dependencies-scope-runtime = Runtime
views-dependencies-scope-dev = Development
views-dependencies-scope-build = Build
views-dependencies-scope-peer = Peer
views-dependencies-scope-optional = Optional
views-search-field = Search everything
views-search-placeholder = Search projects, tasks, notes, files, commits…
views-search-kind = Type
views-search-kind-any = Every type
views-search-project = Project
views-search-project-any = Every project
views-search-period = Period
views-search-period-any = Any time
views-search-period-day = Last 24 hours
views-search-period-week = Last 7 days
views-search-period-month = Last 30 days
views-search-period-year = Last year
views-search-more = Show more
views-search-all = Show all
views-search-start = Search in NEXORA
views-search-startHint = Projects, tasks, notes, snippets, files, commits, branches, tools, and the pull requests and issues already read.
views-search-none = Nothing found
views-search-noneHint = Change the words or the filters.
views-search-places = Files, commits and branches come from your favorite and recent projects. Choose a project to search in another one.
views-dashboard-shortcuts-url = Web address…
views-dashboard-shortcuts-urlTitle = Add a web address
views-dashboard-shortcuts-urlLabel = Address
views-dashboard-shortcuts-urlAdd = Add
views-dashboard-shortcuts-urlInvalid = This is not a web address (https://…).
views-stats-description = Computed on this computer. Nothing is sent.
views-stats-period = Period
views-stats-week = 7 days
views-stats-month = 30 days
views-stats-year = 1 year
views-stats-refresh = Count again
views-stats-export = Export as CSV
views-stats-exported = Statistics exported
views-stats-projects = Projects
views-stats-active =
    { $count ->
        [one] { $count } active this month
       *[other] { $count } active this month
    }
views-stats-repositories = Git repositories
views-stats-onGitHub = { $count } on GitHub
views-stats-commits = Your commits
views-stats-inProjects =
    { $count ->
        [one] in { $count } project
       *[other] in { $count } projects
    }
views-stats-commitCount =
    { $count ->
        [one] { $count } commit
       *[other] { $count } commits
    }
views-stats-counting = Counting the commits…
views-stats-noCommit = No commit of yours in this period.
views-stats-calendar = Every day of the year
views-stats-less = Less
views-stats-more = More
views-stats-dayValue = { $day }: { $value }
views-stats-weekValue = { $first } – { $last }: { $value }
views-stats-byProject = Commits by project
views-stats-time = Time spent
views-stats-timeByProject = Time by project
views-stats-timeOff = Off. NEXORA can measure the time spent on each project while you use it, and nothing else on the computer.
views-stats-noTime = No time measured in this period yet.
views-stats-openPrivacy = Privacy settings
views-stats-minutes = { $minutes } min
views-stats-hours = { $hours } h { $minutes }
views-stats-languages = Languages
views-stats-technologies = Technologies
views-stats-disks = Disks
views-stats-unknown = Unknown
views-stats-others =
    { $count ->
        [one] { $count } other
       *[other] { $count } others
    }
views-stats-tasksDone = Tasks finished
views-stats-tasksOpen = { $open } open, { $late } late
views-stats-taskCount =
    { $count ->
        [one] { $count } task
       *[other] { $count } tasks
    }
views-stats-taskAverage = Finished on average { $time } after their creation.
views-stats-noTask = No task finished in this period.
views-stats-terminals = Terminals opened
views-stats-terminalCount =
    { $count ->
        [one] { $count } terminal
       *[other] { $count } terminals
    }
views-stats-noTerminal = No terminal opened in this period.
views-stats-commands = Saved commands run
views-stats-resources = Resources used
views-stats-cpu = Processor
views-stats-memory = Memory
views-stats-total = Total
views-stats-percent = { $value }%
views-stats-ownerApp = NEXORA
views-stats-ownerTerminal = Terminal
views-stats-ownerTools = Git and other tools
views-stats-health = NEXORA itself
views-stats-healthScan = Last complete search
views-stats-healthGit = Last reading of the repositories
views-stats-healthQuota = GitHub requests left
views-stats-healthDatabase = Database
views-stats-healthCache = GitHub cache
views-dashboard-widgets-commits = Commits of the week
views-dashboard-widgets-languages = Languages
views-dashboard-widgets-activeProjects = Active projects
views-dashboard-about-commits = Your commits of the last seven days.
views-dashboard-about-languages = The main languages of your projects.
views-dashboard-about-activeProjects = Projects modified in the last thirty days.
views-dashboard-empty-commits = No commit of yours this week
views-dashboard-empty-commitsOff = Commit statistics are off
views-dashboard-empty-languages = No language found yet
views-dashboard-empty-activeProjects = No project modified this month
views-extensions-description = Choose the parts of NEXORA you use, and add others.
views-extensions-pageOff = { $name }: extension not installed
views-extensions-pageOffDescription = Your data are still there. Install the extension to get them back.
views-extensions-turnOn = Turn on
views-extensions-about-github = Repositories, issues, pull requests, Actions and releases.
views-extensions-about-tasks = Tasks of your projects, with due dates and reminders.
views-extensions-about-notes = Markdown notes, global or of a project.
views-extensions-about-snippets = Pieces of code to keep and copy.
views-extensions-about-environments = Development tools of this computer, versions and variables of the projects.
views-extensions-about-statistics = Commits, tasks, terminals and time, counted on this computer.
views-extensions-about-docker = Containers, images and logs of the Docker engine of this computer. Starts, stops and removes them when you ask.
views-extensions-about-kubernetes = Pods and logs of the clusters your kubectl knows. Read only.
views-extensions-about-forges = Merge requests, issues and pipelines of the projects on GitLab and Bitbucket. Read only.
views-extensions-about-databases = SQLite, PostgreSQL and MySQL databases: tables, queries and rows. Only reads them, unless you allow changes.
views-extensions-can-projectsRead = Read the list of projects
views-extensions-can-gitRead = Read the repositories and their history
views-extensions-can-gitWrite = Change the repositories (commit, push)
views-extensions-can-githubRead = Read GitHub with your account
views-extensions-can-githubWrite = Write on GitHub with your account
views-extensions-can-terminalCreate = Open terminals
views-extensions-can-notificationsSend = Send notifications
views-extensions-can-network = Connect to { $domain }
views-extensions-can-storageOwn = Keep its own data on this computer
views-extensions-can-filesReadProject = Read the files of the projects
views-extensions-projectTab = { $name } tab of the projects
views-extensions-adds-views = Pages: { $names }
views-extensions-adds-commands = Commands: { $names }
views-extensions-adds-widgets = Dashboard: { $names }
views-extensions-adds-search = Search results: { $names }
views-extensions-adds-statusBar = Status bar: { $names }
views-extensions-adds-settings = Settings: { $names }
views-extensions-addsTitle = What it adds
views-extensions-canTitle = What it can do
views-extensions-journalTitle = Recent activity
views-extensions-event-enabled = Turned on
views-extensions-event-disabled = Turned off
views-extensions-event-granted = Allowed: { $permission }
views-extensions-event-revoked = No longer allowed: { $permission }
views-extensions-event-denied = Refused: { $permission }
views-extensions-event-failed = Stopped: { $error }
views-extensions-eventLine = { $event } · { $when }
views-extensions-incompatible = Not compatible
views-extensions-failed = Stopped after an error
views-extensions-settings = Settings
views-extensions-offDescription = Its pages, commands, widgets and search results go. Your data stay on this computer.
views-extensions-offConfirm = Turn off
views-extensions-install = Install from a file…
views-extensions-installTitle = Install { $name }?
views-extensions-installConfirm = Install
views-extensions-updateTitle = Update { $name }?
views-extensions-update = Update
views-extensions-onTitle = Turn on { $name }?
views-extensions-consent = Version { $version }, by { $author }. NEXORA does not check who the author is: only go on if you trust where this file comes from. Key of the author: { $key }. What it asks for:
views-extensions-asks = { $permission }
views-extensions-asksSensitive = { $permission } (sensitive)
views-extensions-asksNothing = No permission
views-extensions-installed = Extension installed
views-extensions-added = Added from a file
views-extensions-remove = Uninstall
views-extensions-removeTitle = Uninstall { $name }?
views-extensions-removeDescription = The extension and all it keeps on this computer are deleted.
views-extensions-back = Back to the extensions
views-extensions-pageOf = Page of the extension { $name }
views-extensions-running = The extension is working…
views-extensions-done = The extension has nothing to show.
views-extensions-stopped = It was turned off. You can turn it on again in the list.
views-extensions-revoke = Take back: { $permission }
views-extensions-search = Search extensions
views-extensions-refresh = Refresh the catalogue
views-extensions-partInstalled = Installed ({ $count })
views-extensions-partAvailable = Available ({ $count })
views-extensions-nothing = No extension matches.
views-extensions-loading = Reading the catalogue…
views-extensions-offline = The other extensions cannot be shown.
views-extensions-choose = Choose an extension
views-extensions-chooseHint = What it does and what it can read is shown here.
views-extensions-off = Turned off
views-extensions-included = Included with NEXORA
views-extensions-fromCatalogue = NEXORA catalogue
views-extensions-by = { $author } · version { $version }
views-extensions-rating =
    { $count ->
         [one] { $average } / 5 (1 rating)
        *[other] { $average } / 5 ({ $count } ratings)
    }
views-extensions-installName = Install { $name }
views-extensions-updateName = Update { $name }
views-extensions-open = Open
views-extensions-consentListed = Version { $version }, by { $author }, from the NEXORA catalogue. It asks for:
views-project-copyLink = Copy the NEXORA link
views-project-linkCopied = Link copied
views-dependencies-check = Check the versions
views-dependencies-consentTitle = Look for newer versions and vulnerabilities?
views-dependencies-consentConfirm = Check
views-dependencies-consentSent = The names and versions of the dependencies are sent to deps.dev, a public service of Google. No account, no code, no project name.
views-dependencies-consentKept = Local packages, those of the project and those of a private registry it names are left out.
views-dependencies-consentBack = It only happens when you ask for it. Settings › Privacy takes this agreement back.
views-dependencies-notChecked = not checked
views-dependencies-unknown = not published
views-dependencies-upToDate = up to date
views-dependencies-latest = latest: { $version }
views-dependencies-newer = { $version } available
views-dependencies-vulnerable = { $count ->
        [one] { $count } vulnerability in { $version }
       *[other] { $count } vulnerabilities in { $version }
    }
views-dependencies-score = severity { $score }
views-dependencies-summary = { $outdated ->
        [0] No newer version
        [one] { $outdated } newer version
       *[other] { $outdated } newer versions
    }, { $vulnerable ->
        [0] no known vulnerability
        [one] { $vulnerable } vulnerable dependency
       *[other] { $vulnerable } vulnerable dependencies
    }
views-dependencies-allGood = Everything checked is up to date, without any known vulnerability.
views-dependencies-onlyLate = Only these
views-servers-title = Local servers
views-servers-none = No development server is running.
views-servers-every = Show every program that listens to a port
views-servers-network = listens to the network
views-servers-open = Open in the browser
views-servers-copy = Copy the address
views-servers-copied = Address copied
views-servers-stop = Stop the program
views-servers-stopTitle = Stop { $program }?
views-servers-stopPort = It ends at once, and port { $port } is free again.
views-servers-stopLost = What it had not saved is lost.
views-servers-stopped = The program was stopped
views-explain-diff = Sum up this commit
views-explain-output = Explain this output
views-explain-consent = This text will be sent to Gemini (Google) with your key. Nothing leaves until you press Send. The files that may hold credentials are left out and the known secrets are masked; read it all the same.
views-explain-sent = What will be sent
views-explain-send = Send
views-explain-waiting = Gemini is reading…
views-explain-copy = Copy the answer
views-explain-copied = Answer copied
views-explain-close = Close
views-explain-nothing = There is nothing to send: no text, or only files that may hold credentials.
views-project-tabs-requests = Requests
