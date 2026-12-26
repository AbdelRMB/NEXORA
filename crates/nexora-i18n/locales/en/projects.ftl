projects-actions = Actions for { $name }
projects-add-action = Add a folder
projects-add-dialogTitle = Choose a project folder
projects-add-done = Folder added to your projects
projects-bulk-actions = Actions
projects-bulk-clear = Clear the selection
projects-bulk-label = Selected projects
projects-bulk-selected =
    { $count ->
         [one] { $count } project selected
        *[other] { $count } projects selected
    }
projects-clones =
    { $count ->
         [one] { $count } clone
        *[other] { $count } clones
    }
projects-columns-actions = Actions
projects-columns-branch = Branch
projects-columns-favorite = Favorite
projects-columns-git = Git
projects-columns-github = GitHub
projects-columns-language = Language
projects-columns-name = Name
projects-columns-opened = Opened
projects-columns-path = Location
projects-columns-tags = Tags
projects-count =
    { $count ->
         [one] { $count } project
        *[other] { $count } projects
    }
projects-countFiltered =
    { $count ->
         [one] { $count } project found
        *[other] { $count } projects found
    }
projects-delete-action = Delete from this computer…
projects-delete-confirm = Delete
projects-delete-done = { $name } moved to the Recycle Bin
projects-delete-github = The repository on GitHub and the other clones are not touched.
projects-delete-localWork = Commits not pushed, uncommitted changes and ignored files (.env…) of this copy are deleted with it.
projects-delete-recycleBin = The folder is moved to the Recycle Bin: you can restore it until you empty the bin. If it is too large for the bin, Windows asks before deleting it for good.
projects-delete-title = Delete { $name } from this computer?
projects-description = GitHub repositories of this computer, searched at each launch, and the folders you add
projects-empty = No GitHub project found
projects-emptyDescription = NEXORA looks for the GitHub repositories of this computer at each launch. Use Refresh to search again, or add a folder by hand.
projects-emptyScanning = Looking for your GitHub projects…
projects-emptyView-archived = No archived project
projects-emptyView-hidden = No hidden project
projects-emptyView-missing = No missing project
projects-exclude-action = Exclude this folder from scans
projects-exclude-done = Folder excluded from the next scans
projects-favorite-add = Pin { $name } to the sidebar
projects-favorite-remove = Unpin { $name } from the sidebar
projects-favoriteAction-add = Add to favorites
projects-favoriteAction-remove = Remove from favorites
projects-favorites-title = Favorites
projects-filters-clear = Clear the filters
projects-filters-favorites = Favorites
projects-filters-git = Git state
projects-filters-github = GitHub
projects-filters-github_no = Not on GitHub
projects-filters-github_yes = On GitHub
projects-filters-label = Filters
projects-filters-languages = Languages
projects-filters-recent = Opened in the last 7 days
projects-filters-tags = Tags
projects-filters-technologies = Technologies
projects-filters-view = Projects to show
projects-filters-volumes = Drives
projects-git-clean = Clean
projects-git-detached = Detached HEAD
projects-git-noUpstream = No upstream branch.
projects-git-summary =
    { $conflicts ->
         [0] {""}
         [one] { $conflicts } conflict,{" "}
        *[other] { $conflicts } conflicts,{" "}
    }{ $staged ->
         [one] { $staged } staged
        *[other] { $staged } staged
    }, { $modified ->
         [one] { $modified } modified
        *[other] { $modified } modified
    }, { $untracked ->
         [one] { $untracked } untracked
        *[other] { $untracked } untracked
    }.
projects-git-sync =
    { $ahead ->
         [one] { $ahead } commit ahead
        *[other] { $ahead } commits ahead
    }, { $behind ->
         [one] { $behind } behind
        *[other] { $behind } behind
    }.
projects-git-unavailable = Unavailable
projects-git-unknown = Not read yet
projects-gitFilter-ahead = Ahead
projects-gitFilter-behind = Behind
projects-gitFilter-clean = Clean
projects-gitFilter-conflicts = Conflicts
projects-gitFilter-modified = Modified
projects-gitOverview = Git repositories
projects-goTo-label = Go to a project
projects-goTo-placeholder = Project name or folder
projects-group-header = { $name } · { $count }
projects-group-label = Group by
projects-group-language = Language
projects-group-none = No grouping
projects-group-none_value = None
projects-group-owner = GitHub owner
projects-group-parent = Parent folder
projects-group-status = Status
projects-group-tag = Tag
projects-group-volume = Drive
projects-label = GitHub projects
projects-layout-grid = Cards
projects-layout-label = Layout
projects-layout-list = List
projects-locate-action = Locate the folder…
projects-locate-dialog = Where is { $name } now?
projects-locate-done = Project found
projects-manual = Added manually
projects-moved-no = No, another project
projects-moved-paths = The same repository is now in { $new }, and { $old } is gone. Its tasks, notes and terminals will follow it.
projects-moved-title = Was { $name } moved?
projects-moved-yes = Yes, link it
projects-noResult = No project matches
projects-noResultDescription = Change the search or the filters.
projects-notOnGitHub = Not on GitHub
projects-move-action = Move to the repositories folder…
projects-move-close = Close the terminals and programs that use it first: Windows refuses to move a folder in use.
projects-move-confirm = Move
projects-move-copied = { $done } of { $total } · { $percent }%
projects-move-finishing = Copy complete, finishing the move…
projects-move-preparing = Preparing the move…
projects-move-running = Moving { $name }
projects-move-runningMany = Moving { $name } ({ $index } of { $count })
projects-move-done = { $count ->
    [one] Project moved
   *[other] { $count } projects moved
}
projects-move-left = { $count ->
    [one] The copy is complete, but the original could not go to the Recycle Bin: delete it yourself.
   *[other] The copies are complete, but { $count } originals could not go to the Recycle Bin: delete them yourself.
}
projects-move-links = Tags, notes and history in NEXORA stay with the project. Shortcuts to the old folder stop working.
projects-move-otherDrive = From another drive, the folder is copied, then the original goes to the Recycle Bin.
projects-move-titleMany = Move { $count } projects?
projects-move-titleOne = Move { $name }?
projects-move-to = To { $folder }
projects-open-explorer = Show in the file explorer
projects-refresh = Refresh
projects-refreshing = Searching…
projects-remove-action =
    { $count ->
         [one] Remove from NEXORA…
        *[other] Remove { $count } projects from NEXORA…
    }
projects-remove-confirm = Remove
projects-remove-content =
    { $count ->
         [one] Also put its tasks and notes in the trash
        *[other] Also put their tasks and notes in the trash
    }
projects-remove-description =
    { $count ->
         [one] NEXORA forgets it, with its tags and its state.
        *[other] NEXORA forgets them, with their tags and their state.
    }
projects-remove-done =
    { $count ->
         [one] Project removed from NEXORA
        *[other] { $count } projects removed from NEXORA
    }
projects-remove-files = The files on the disk are not touched.
projects-remove-forget =
    { $count ->
         [one] Do not detect it again
        *[other] Do not detect them again
    }
projects-remove-later = What is still detected comes back with the next search. Settings › Projects shows hidden folders again.
projects-remove-titleMany = Remove { $count } projects from NEXORA?
projects-remove-titleOne = Remove { $name } from NEXORA?
projects-scanning = Looking for GitHub projects… { $folders } folders read
projects-sort-ascending = Ascending order
projects-sort-descending = Descending order
projects-sort-discovered = Date found
projects-sort-git = Git state
projects-sort-label = Sort by
projects-sort-language = Language
projects-sort-modified = Last change
projects-sort-name = Name
projects-sort-opened = Last opened
projects-status-active = Active
projects-status-archived = Archived
projects-status-hidden = Hidden
projects-status-missing = Missing
projects-status-volume_unavailable = Drive unplugged
projects-statusAction-active = Restore
projects-statusAction-archived = Archive
projects-statusAction-hidden = Hide
projects-statusBar-idle = Projects up to date
projects-statusBar-open = Open projects
projects-statusBar-running =
    Looking for GitHub projects… { $found ->
         [one] { $found } found
        *[other] { $found } found
    }
projects-statusDone-active =
    { $count ->
         [one] Project restored
        *[other] { $count } projects restored
    }
projects-statusDone-archived =
    { $count ->
         [one] Project archived
        *[other] { $count } projects archived
    }
projects-statusDone-hidden =
    { $count ->
         [one] Project hidden
        *[other] { $count } projects hidden
    }
projects-submodules =
    { $count ->
         [one] { $count } submodule
        *[other] { $count } submodules
    }
projects-tags-create = Create
projects-tags-menu = Tags
projects-tags-name = Name
projects-tags-new = New tag…
projects-tags-newTitle = New tag
projects-terminal-action = Open in terminal
projects-toolbar-search = Search projects
projects-views-archived = Archived
projects-views-default = Projects
projects-views-delete = Delete a view
projects-views-hidden = Hidden
projects-views-label = Views
projects-views-missing = Missing
projects-views-name = Name
projects-views-save = Save this view…
projects-views-saveConfirm = Save
projects-views-saveDescription = Keeps the filters, the sort and the grouping under a name.
projects-views-saveTitle = Save the view
projects-workspace =
    { $kind } monorepo · { $count ->
         [one] { $count } module
        *[other] { $count } modules
    }
projects-workspaces-menu = Workspaces
projects-workspaces-showAll = Show all
projects-workspaces-onlyWorkspace = Only this workspace
projects-window-action = Open in a new window
