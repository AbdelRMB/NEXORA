tasks-label = Tasks
tasks-count =
    { $count ->
        [one] { $count } task
       *[other] { $count } tasks
    }
tasks-new = New task
tasks-create = Create
tasks-created = Task created
tasks-quickPlaceholder = New task: !high #tag @project tomorrow
tasks-quickHelp = Add a priority with !, a tag with #, a project with @, and end with a day.
tasks-quickNoProject = No project “{ $name }”
tasks-title = Title
tasks-description = Description
tasks-descriptionHint = Markdown is supported
tasks-edit = Edit
tasks-add = Add
tasks-save = Save
tasks-undo = Undo
tasks-open = Open
tasks-actions = Actions
tasks-cell = { $name }: { $value }
tasks-finish = Mark as done
tasks-finishNamed = Mark “{ $title }” as done
tasks-reopen = Reopen
tasks-reopenNamed = Reopen “{ $title }”
tasks-changeStatus = Change status…
tasks-changePriority = Change priority…
tasks-changeDue = Change due date…
tasks-delete = Delete
tasks-deleted =
    { $count ->
        [one] Task moved to the trash
       *[other] { $count } tasks moved to the trash
    }
tasks-closeDetail = Close the task
tasks-start = Start date
tasks-noProject = No project
tasks-unknownProject = a removed project

tasks-columns-done = Done
tasks-columns-status = Status
tasks-columns-priority = Priority
tasks-columns-due = Due date
tasks-columns-project = Project
tasks-columns-tags = Tags

tasks-status-backlog = Backlog
tasks-status-todo = To do
tasks-status-in_progress = In progress
tasks-status-review = Review
tasks-status-done = Done

tasks-priority-none = None
tasks-priority-low = Low
tasks-priority-medium = Medium
tasks-priority-high = High
tasks-priority-urgent = Urgent

tasks-day-yesterday = Yesterday
tasks-day-today = Today
tasks-day-tomorrow = Tomorrow

tasks-repeat = Repeat
tasks-repeatUntil = Until
tasks-repeatHelp = Finishing this task creates the next one.
tasks-repeat-never = Never
tasks-repeat-daily = Every day
tasks-repeat-weekdays = Monday to Friday
tasks-repeat-weekly = Every week
tasks-repeat-biweekly = Every 2 weeks
tasks-repeat-monthly = Every month
tasks-repeat-quarterly = Every 3 months
tasks-repeat-yearly = Every year
tasks-repeat-custom = Custom

tasks-addTag = Add a tag
tasks-newTag = New tag
tasks-tagName = Name of the tag
tasks-subtasks = Subtasks
tasks-newSubtask = Add a subtask

tasks-history = History
tasks-historyAll = Show all
tasks-event-created = Created
tasks-event-status = Status: { $new }
tasks-event-priority = Priority: { $new }
tasks-event-due = Due date: { $new }
tasks-event-title = Renamed, was “{ $old }”
tasks-event-project = Project: { $new }

tasks-search = Search tasks
tasks-views = Views
tasks-saveView = Save this view
tasks-saveViewDescription = Keeps the filters, the order and the grouping under a name.
tasks-viewName = Name of the view
tasks-deleteView = Delete a view
tasks-filters = Filters
tasks-clearFilters = Clear filters
tasks-showDone = Show done
tasks-hideDone = Hide done
tasks-selected =
    { $count ->
        [one] { $count } task selected
       *[other] { $count } tasks selected
    }
tasks-clearSelection = Clear selection

tasks-due-any = All tasks
tasks-due-late = Late
tasks-due-today = Today and late
tasks-due-week = Next 7 days
tasks-due-never = No due date

tasks-pick-today = Today
tasks-pick-tomorrow = Tomorrow
tasks-pick-inThreeDays = In 3 days
tasks-pick-nextWeek = In a week
tasks-pick-other = Another day…
tasks-pick-none = No due date

tasks-sort = Order
tasks-sort-manual = Manual order
tasks-sort-priority = Priority
tasks-sort-due = Due date
tasks-sort-title = Title
tasks-sort-created = Newest first

tasks-group = Grouping
tasks-group-none = No grouping
tasks-group-status = By status
tasks-group-project = By project
tasks-group-priority = By priority
tasks-group-due = By due date

tasks-bucket-late = Late
tasks-bucket-today = Today
tasks-bucket-week = Next 7 days
tasks-bucket-later = Later
tasks-bucket-never = No due date

tasks-empty = No tasks yet
tasks-emptyDescription = Type a title above and press Enter.
tasks-noResult = No matching task
tasks-allDone = Everything is done
tasks-allDoneDescription = Finished tasks are hidden.

tasks-trash = Trash
tasks-trashBack = Back to tasks
tasks-trashHelp = Tasks are deleted for good after { $days } days.
tasks-trashEmpty = The trash is empty
tasks-restore = Restore
tasks-emptyTrash = Empty trash
tasks-emptyTrashTitle = Empty the trash?
tasks-emptyTrashDescription =
    { $count ->
        [one] { $count } task is deleted for good.
       *[other] { $count } tasks are deleted for good.
    }

tasks-mode = Display
tasks-mode-list = List
tasks-mode-board = Board
tasks-mode-calendar = Calendar
tasks-more = { $count } more
tasks-limit = Tasks in this column
tasks-limitOf = Limit of “{ $name }”
tasks-limit-none = No limit
tasks-limit-count = At most { $count }
tasks-previous = Previous
tasks-next = Next
tasks-span = Period
tasks-span-month = Month
tasks-span-week = Week
tasks-links = Links
tasks-linkAdd = Link…
tasks-linkTitle = Link the task
tasks-linkSearch = Search notes, issues, pull requests and commits
tasks-linkNone = Nothing found
tasks-linkRemove = Remove the link to { $title }
tasks-linkNoProject = The project of this commit is no longer in NEXORA
tasks-fromThis = Create a task
tasks-alreadyLinked = A task is already linked to it
tasks-showTask = Show the task
