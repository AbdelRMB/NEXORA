files-label = Files
files-content = Content of the file
files-search = Search a file
files-options = Display
files-actions = Actions
files-width = Width of the tree
files-favorites = Favorites
files-favorite = Add to favorites
files-unfavorite = Remove from favorites
files-onlyChanged = Changed files only
files-showHidden = Hidden files
files-showIgnored = Files ignored by Git
files-collapse = Close all folders
files-reload = Refresh
files-truncated = This folder has too many files: the rest is not shown
files-noResult = No file found
files-noChange = No changed file
files-emptyFolder = This folder is empty
files-choose = Choose a file
files-chooseDescription = Its content is shown here.
files-back = Back to the files
files-find = Search in the file
files-findClose = Close the search
files-previous = Previous result
files-next = Next result
files-copy = Copy the content
files-copied = Content copied
files-display = Display
files-rendered = Preview
files-source = Source
files-openSystem = Open with the default application
files-reveal = Show in File Explorer
files-copyPath = Copy the path
files-copyRelative = Copy the relative path
files-pathCopied = Path copied
files-showChanges = Show changes
files-showHistory = Show history
files-lines =
    { $count ->
        [one] { $count } line
       *[other] { $count } lines
    }
files-partial = This file is long: only its first 2 MB are shown.
files-empty = This file is empty
files-binary = This file has no preview
files-imageTooLarge = This image is too large to be shown
files-gone = This file no longer exists
files-outside = This link leads outside the project
files-outsideDescription = NEXORA only reads the files of the project.
files-runTitle = Run “{ $name }”?
files-run = Run
files-runDescription = This file is a program or a script: opening it runs it on your computer. Continue only if you trust it.
files-noProject = Open a project to search its files.
files-unsaved = Unsaved changes
files-save = Save
files-indentTabs = Tabs: { $size }
files-indentSpaces = Spaces: { $size }
files-position = Ln { $line }, Col { $column }
files-cursors = { $count } cursors
files-readOnly = Read-only
files-changedOnDisk = This file changed on the disk while you were editing it.
files-takeDisk = Use the disk version
files-keepMine = Keep my changes
files-discardTitle = Discard the changes to { $name }?
files-discard = Discard
files-discardDescription = They are not saved. Cancel, then press Ctrl+S to keep them.
files-quitUnsaved = { $count ->
    [one] 1 file has unsaved changes
   *[other] { $count } files have unsaved changes
}
files-newFile = New file
files-newFolder = New folder
files-inProject = At the root of the project.
files-inFolder = In { $folder }.
files-newInProject = At the root of the project. Type the name with its extension, such as index.html; src/app.js also creates the folder.
files-newInFolder = In { $folder }. Type the name with its extension, such as index.html; ui/app.js also creates the folder.
files-pathInvalid = Windows does not accept this name: no : * ? " < > |, no final dot, no reserved name such as CON or NUL. A / separates a folder.
files-cut = Cut
files-copyItem = Copy
files-paste = Paste
files-move = Move
files-moveTitle = Move “{ $name }”?
files-openTerminal = Open in a terminal
files-searchIn = Search in this folder
files-name = Name
files-nameInvalid = Windows does not accept this name: no / \ : * ? " < > |, no final dot, no reserved name such as CON or NUL.
files-create = Create
files-rename = Rename
files-renameTitle = Rename “{ $name }”
files-renameConfirm = Rename
files-duplicate = Duplicate
files-trash = Move to the Recycle Bin
files-trashFileTitle = Move “{ $name }” to the Recycle Bin?
files-trashFolderTitle = Move the folder “{ $name }” and its content to the Recycle Bin?
files-trashDescription = You can restore it from the Windows Recycle Bin.
files-tabs = Open files
files-saveAll = Save all (Ctrl+Shift+S)
files-compare = Compare
files-diskVersion = On disk
files-myVersion = My changes
files-blockChanged = Lines { $from } to { $to } changed since the last commit; before:
files-blockAdded = Lines { $from } to { $to } added since the last commit
files-blockRemoved = { $count ->
    [one] One line removed here since the last commit:
   *[other] { $count } lines removed here since the last commit:
}
files-blockMore = … and { $count } more
files-blockRevert = Revert block
files-blockStage = Stage block
files-blockSaveFirst = Save to stage
files-blockClose = Close
files-blockStaged = Block staged
files-runMenu = Run
files-runFile = Run { $name }
files-runSaved = Saved commands
files-runFound = Found in the project
files-runNothing = Nothing to run in this project
files-content-toggle = Search in contents (Ctrl+Shift+F)
files-content-include = Files to include (*.rs, src/**)
files-content-exclude = Files to exclude
files-content-case = Match case
files-content-word = Whole word
files-content-regex = Regular expression
files-content-searching = Searching…
files-content-found = { $hits ->
    [one] One line
   *[other] { $hits } lines
} in { $files ->
    [one] one file
   *[other] { $files } files
}
files-content-truncated = More than { $hits } lines: only the first ones are shown
files-content-wrong = Cannot search
files-content-empty = Search in the files
files-content-emptyDescription = Type a text: files ignored by Git, binary or too large are left out.
files-content-replace = Replace (Ctrl+Shift+H)
files-content-with = Replace with
files-content-replaceAll = Replace all
files-content-replaceTitle = Replace in { $files ->
    [one] one file
   *[other] { $files } files
}?
files-content-replaceConfirm = Replace
files-content-replaceDescription = The { $lines } lines shown are changed and the files written now. Ctrl+Z does not undo it: Git keeps the previous version.
files-content-replaceUnsaved = { $count ->
    [one] One open file with unsaved changes is left out.
   *[other] { $count } open files with unsaved changes are left out.
} The others are written now.
files-content-replaceMore = … and { $count } more
files-content-replaced = { $count ->
    [one] One replacement
   *[other] { $count } replacements
} in { $files ->
    [one] one file
   *[other] { $files } files
}
files-content-replaceFailed = { $count ->
    [one] One file could not be written: { $path }
   *[other] { $count } files could not be written, including { $path }
}
files-clash-count = { $count ->
    [one] One merge conflict in this file
   *[other] { $count } merge conflicts in this file
}
files-clash-ours = Keep mine
files-clash-theirs = Keep theirs
files-clash-both = Keep both
files-clash-next = Next conflict
files-clash-none = No conflict left in this file.
files-clash-saveFirst = Save to mark resolved
files-clash-markResolved = Mark as resolved
files-clash-resolved = Conflict resolved: the file is staged
files-workflow-count =
    { $count ->
        [one] { $count } mistake
       *[other] { $count } mistakes
    }
files-workflow-at = Line { $line }: { $what }
files-workflow-next = Show
files-workflow-tab = the indentation has a tab: YAML only accepts spaces
files-workflow-noTrigger = nothing starts the workflow: “on” is missing or empty
files-workflow-unknownEvent = GitHub has no event called “{ $name }”
files-workflow-noJobs = the workflow has no job
files-workflow-noRunner = the job “{ $name }” does not say where it runs (runs-on)
files-workflow-noSteps = the job “{ $name }” has no step
files-workflow-unknownNeed = “{ $name }”, waited for by this job, does not exist
files-workflow-emptyStep = this step has neither “run” nor “uses”
files-workflow-doubleStep = this step has both “run” and “uses”
files-workflow-duplicate = “{ $name }” is written twice
files-workflow-openExpression = an expression is not closed
files-blame-title = Who changed each line (blame)
files-blame-uncommitted = Not committed yet
files-showBlame = Show who changed each line
files-outline-title = Outline
files-outline-toggle = Outline of the file
files-outline-empty = No symbol in this file.
files-outline-noFile = Open a file of a project to list its symbols.
files-split-right = Split: this file on the right (Ctrl+\)
files-split-down = Split: this file below
files-split-beside = Panes side by side
files-split-below = Panes one above the other
files-split-move = Move this file to the other pane (Ctrl+\)
files-split-size = Size of the first pane
files-blame-inline = { $author }, { $when } · { $title }
files-help-ask = { $server } can check this code while you write. It may run programs of the project, such as build scripts: only allow it for a project you trust.
files-help-yes = Allow for this project
files-help-no = No
files-help-starting = { $server }: starting
files-help-missing = { $server }: not installed
files-help-failed = { $server }: stopped
files-help-busy = { $server }: { $work }
files-help-off = { $server }: off
files-help-menu = Language server
files-help-install = Copy the command that installs it
files-help-copied = Copied: { $command }
files-help-restart = Start again
files-help-log = Messages of the server
files-help-noLog = It said nothing.
files-help-closeLog = Close the messages
files-help-stop = Turn off for this project
files-help-start = Allow for this project
files-problems-title = Problems of the project
files-problems-none = No problem found
files-places-close = Close the panel
files-problems-count =
    { $errors ->
        [one] 1 error
       *[other] { $errors } errors
    }, { $warnings ->
        [one] 1 warning
       *[other] { $warnings } warnings
    }
files-problems-error = Error: { $text }
files-problems-warning = Warning: { $text }
files-code-noAnswer = The language server did not answer.
files-code-refused = The language server refused: { $reason }
files-code-nothing = Nothing found for “{ $name }”.
files-code-noFix = No fix to offer here.
files-code-outside = “{ $name }” is defined outside the project: { $place }
files-code-definition = Go to the definition
files-code-uses = Find the references
files-code-about = Show what it is
files-code-rename = Rename…
files-code-fixes = Fixes and changes…
files-code-layout = Format the file
files-code-cut = Cut
files-code-copy = Copy
files-code-paste = Paste
files-code-usesOf = References of “{ $name }” ({ $count })
files-code-definitionsOf = Definitions of “{ $name }” ({ $count })
files-code-renameTitle = Rename “{ $name }”
files-code-renamePreview = See the changes
files-code-nameInvalid = A name without spaces.
files-code-renameAsk = Rename “{ $old }” to “{ $name }”?
files-code-renameWhat =
    { $places ->
        [one] 1 change
       *[other] { $places } changes
    } in { $files ->
        [one] 1 file
       *[other] { $files } files
    }. The files open in a tab are not saved.
files-code-renameFile = { $path } ({ $count })
files-code-renameMore =
    { $count ->
        [one] and 1 more file
       *[other] and { $count } more files
    }
files-code-incomplete = This change also moves files: NEXORA does not do it.
files-code-noChange = Nothing to change.
files-code-elsewhere = This change touches files outside the project: nothing was done.
files-code-written =
    { $count ->
        [one] 1 file changed
       *[other] { $count } files changed
    }
files-page-openFile = Open a file
files-page-openFolder = Open a folder
files-page-folders = Open folders
files-page-close = Close this folder
files-page-unsaved = Save your changes before closing this folder.
files-page-noGit = This folder is not a project: add it to your projects to see its commits.
files-page-empty = No file open
files-page-emptyHint = Open a file or a folder of your computer. It does not have to be a project.
