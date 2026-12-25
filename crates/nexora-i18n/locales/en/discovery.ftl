discovery-exclusions-add = Add
discovery-exclusions-added = Exclusion added
discovery-exclusions-builtIn =
    { $count ->
         [one] { $count } built-in exclusion
        *[other] { $count } built-in exclusions
    }
discovery-exclusions-everywhere = Applies everywhere.
discovery-exclusions-everywhereAction = Everywhere
discovery-exclusions-excludedBy = Skipped: { $kind } “{ $pattern }”.
discovery-exclusions-kind = Type
discovery-exclusions-kinds-buildOutput = Build output in a project
discovery-exclusions-kinds-glob = Pattern
discovery-exclusions-kinds-name = Folder name
discovery-exclusions-kinds-path = Folder
discovery-exclusions-kinds-suffix = End of path
discovery-exclusions-limit = Limit to a folder…
discovery-exclusions-noUserRules = You have not excluded anything yet.
discovery-exclusions-notExcluded = Not skipped.
discovery-exclusions-off =
    { $count ->
         [one] { $count } off
        *[other] { $count } off
    }
discovery-exclusions-onlyIn = Only in { $path }
discovery-exclusions-pathDialog = Choose the folder to exclude
discovery-exclusions-pattern = Folder or pattern
discovery-exclusions-placeholders-glob = **/old-*
discovery-exclusions-placeholders-name = backup
discovery-exclusions-placeholders-path = C:\Archives
discovery-exclusions-remove = Remove the exclusion { $pattern }
discovery-exclusions-scopeDialog = Choose the folder this rule applies to
discovery-exclusions-system = System
discovery-exclusions-systemConfirm = Search inside
discovery-exclusions-systemTitle = Search inside a system folder?
discovery-exclusions-systemWarning = System folders hold thousands of files and no projects: the search becomes much longer.
discovery-exclusions-test = Would this folder be skipped?
discovery-exclusions-testAction = Check
discovery-exclusions-testPlaceholder = C:\code\my-project
discovery-exclusions-toggle = Apply { $pattern }
discovery-hidden-forgotten = The folder no longer exists: it is no longer hidden
discovery-hidden-none = No hidden project.
discovery-hidden-restore = Show again
discovery-hidden-restored = The project is back in the list
discovery-settings-addRoot = Add a folder
discovery-settings-background = Background work
discovery-settings-backgroundDescription = Checks that keep the list up to date while NEXORA is open. 0 turns a check off.
discovery-settings-concurrency = Folders read at once per drive
discovery-settings-concurrencyDescription = 0 adapts to the drive (SSD or hard disk).
discovery-settings-exclusions = Exclusions
discovery-settings-exclusionsDescription = Folders the search skips. Projects already found in them stay in the list.
discovery-settings-followSymlinks = Follow links and junctions
discovery-settings-followSymlinksDescription = Loops are detected.
discovery-settings-hidden = Hidden projects
discovery-settings-hiddenDescription = Projects hidden with “Hide in NEXORA”: the search no longer adds them.
discovery-settings-includeBare = Bare repositories
discovery-settings-maxDepth = Maximum depth
discovery-settings-mode = Where to look
discovery-settings-modes-full_computer = Whole computer
discovery-settings-modes-selected_roots = Chosen folders
discovery-settings-nested = Repositories inside other repositories
discovery-settings-nestedDescription = Also look inside the repositories found (slower).
discovery-settings-noRoots = No folder chosen yet.
discovery-settings-options = Options
discovery-settings-pauseOnBattery = Pause a search on battery
discovery-settings-removeRoot = Remove { $path }
discovery-settings-rescanInterval = Search the whole computer again every (hours)
discovery-settings-rescanIntervalDescription = A search already runs at each launch of NEXORA.
discovery-settings-rescanOnPower = Only on mains power
discovery-settings-rescanWhenIdle = Only while I am away (5 minutes without input)
discovery-settings-reset = Reset the search settings
discovery-settings-resetDescription = Options and background work go back to their defaults. Exclusions, chosen folders and hidden projects are kept.
discovery-settings-resetTitle = Reset the search settings?
discovery-settings-scanNow = Search { $path } now
discovery-settings-search = Search for projects
discovery-settings-searchDescription = NEXORA looks for the GitHub repositories of the computer at each launch, without opening or changing any file.
discovery-settings-submodulesAsProjects = Submodules as separate projects
discovery-settings-submodulesAsProjectsDescription = By default, submodules are counted under their repository.
discovery-settings-throttleWhenBusy = Slow a search down while the computer is busy
discovery-settings-throttleWhenBusyDescription = When you are working and the processors are loaded.
discovery-settings-verifyInterval = Check the known projects every (minutes)
discovery-settings-verifyIntervalDescription = Finds moved or deleted folders and branch changes, without searching the drives.
discovery-settings-watchLimit = Repositories followed live
discovery-settings-watchLimitDescription = Favorite and recently opened repositories: their Git status updates as soon as they change.
discovery-tags-color = Color
discovery-tags-delete = Delete { $name }
discovery-tags-deleteConfirm = Delete
discovery-tags-deleteConsequence =
    { $count ->
         [0] No project has it.
         [one] It is removed from { $count } project.
        *[other] It is removed from { $count } projects.
    }
discovery-tags-deleteTitle = Delete the tag { $name }?
discovery-tags-description = Rename, recolour, merge or delete a tag for every project.
discovery-tags-edit = Edit { $name }
discovery-tags-editTitle = Edit the tag { $name }
discovery-tags-merge = Merge { $name } into another tag
discovery-tags-mergeConfirm = Merge
discovery-tags-mergeDescription = Its projects get the other tag, then it is deleted.
discovery-tags-mergeInto = Into
discovery-tags-mergeTitle = Merge { $name }
discovery-tags-name = Name
discovery-tags-none = No tag yet. Add tags from the menu of a project.
discovery-tags-projects =
    { $count ->
         [one] { $count } project
        *[other] { $count } projects
    }
discovery-tags-save = Save
discovery-tags-title = Tags
discovery-volumes-absent = Not connected
discovery-volumes-fixed = Internal
discovery-volumes-network = Network
discovery-volumes-optical = Optical
discovery-volumes-ram = RAM disk
discovery-volumes-removable = Removable
discovery-volumes-space = { $free } free of { $total }
discovery-volumes-unknown = Other
discovery-volumes-wsl = Linux: { $name }
discovery-volumes-wslBadge = WSL
discovery-volumes-wslDescription = Searches { $path } only. Reading Linux files from Windows is slow, and starts the distribution.
