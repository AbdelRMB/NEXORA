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
