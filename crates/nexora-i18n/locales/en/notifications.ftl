# Notifications made from the events of the application.

notifications-actions-git = Open Git
notifications-actions-github = Open settings
notifications-actions-projects = See projects
notifications-actions-terminal = Show terminal
notifications-discovery-denied =
    { $count ->
        [one] The search could not open { $count } folder
       *[other] The search could not open { $count } folders
    }
notifications-discovery-failed = The search for projects failed
notifications-discovery-new =
    { $count ->
        [one] { $count } new project found
       *[other] { $count } new projects found
    }
notifications-git-committed = Commit recorded in { $project }
notifications-git-committedMany = { $count } commits recorded
notifications-git-conflicts =
    { $count ->
        [one] { $project }: { $count } file in conflict
       *[other] { $project }: { $count } files in conflict
    }
notifications-git-failed = { $operation } failed in { $project }
notifications-git-fetched = Fetch done in { $project }
notifications-git-fetchedMany = { $count } fetches done
notifications-git-pulled = Pull done in { $project }
notifications-git-pulledMany = { $count } pulls done
notifications-git-pushed = Push done in { $project }
notifications-git-pushedMany = { $count } pushes done
notifications-github-expired = GitHub connection expired
notifications-github-expiredDescription = Connect again to see your repositories and workflows.
notifications-github-quota = GitHub request quota almost used up
notifications-github-quotaDescription = Data is refreshed less often until the quota resets.
notifications-terminal-done = { $command } finished
notifications-terminal-failed = { $command } failed (code { $code })
notifications-actions-runs = See the runs
notifications-github-runPassed = { $workflow } passed in { $project }
notifications-github-runFailed = { $workflow } failed in { $project }
notifications-github-runWaits = { $workflow } waits for an approval in { $project }
notifications-github-runBranch = Branch { $branch }
notifications-actions-task = Open the task
notifications-actions-tasks = See the tasks
notifications-tasks-late = “{ $title }” is late
notifications-tasks-lateMany = { $count } tasks are late
notifications-tasks-today = “{ $title }” is due today
notifications-tasks-todayMany = { $count } tasks are due today
notifications-tasks-tomorrow = “{ $title }” is due tomorrow
notifications-tasks-tomorrowMany = { $count } tasks are due tomorrow
notifications-categories-discovery = Project search
notifications-categories-git = Git
notifications-categories-github = GitHub
notifications-categories-tasks = Tasks
notifications-categories-extensions = Extensions
notifications-extensions-said = { $text }
notifications-extensions-from = From the extension { $name }
notifications-categories-terminal = Terminals
notifications-center-all = All
notifications-center-delete = Remove
notifications-center-empty = No notifications
notifications-center-markRead = Mark as read
notifications-center-markUnread = Mark as unread
notifications-center-quiet = Do not disturb
notifications-center-quietOff = Notifications are shown again
notifications-center-quietOn = Do not disturb: notifications only go to the notification center
notifications-center-readAll = Mark all as read
notifications-center-settings = Notification settings
notifications-center-title = Notifications
notifications-center-today = Today
notifications-center-unread = Unread
notifications-center-yesterday = Yesterday
notifications-center-export = Export to a CSV file
notifications-center-exported =
    { $count ->
        [one] { $count } notification exported
       *[other] { $count } notifications exported
    }
notifications-export-date = Date
notifications-export-category = Category
notifications-export-title = Notification
notifications-export-details = Details
notifications-actions-pull = See the pull request
notifications-actions-pulls = See my pull requests
notifications-github-reviewAsked = Your review is requested on { $pull }
notifications-github-approved = { $name } approved { $pull }
notifications-github-changesAsked = { $name } requested changes on { $pull }
notifications-github-commented = { $name } commented on { $pull }
notifications-github-checksPassed = The checks of { $pull } passed
notifications-github-checksFailed = A check of { $pull } failed
notifications-github-pullTitle = { $title }
notifications-actions-storage = Open Storage
notifications-actions-updates = See the update
notifications-categories-system = NEXORA
notifications-system-backupFailed = The daily backup of NEXORA failed
notifications-system-diskLow = The disk is nearly full
notifications-system-diskLowDescription = Less than 1 GB is left on the disk where NEXORA keeps its data. Free some space so that nothing is lost.
notifications-system-update = NEXORA { $version } is ready to install
notifications-system-updateDescription = Install it from Settings › Updates when it suits you.
