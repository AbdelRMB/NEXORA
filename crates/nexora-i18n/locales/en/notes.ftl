notes-label = Notes
notes-count =
    { $count ->
        [one] { $count } note
       *[other] { $count } notes
    }
notes-search = Search
notes-new = New note
notes-untitled = New note
notes-create = Create
notes-add = Add
notes-undo = Undo
notes-back = Back to the list
notes-actions = Actions
notes-all = All notes
notes-favorites = Favorites
notes-trash = Trash
notes-folders = Folders
notes-folder = Folder
notes-folderActions = Folder actions
notes-newFolder = New folder
notes-newSubfolder = New subfolder
notes-folderName = Folder name
notes-rename = Rename…
notes-renameFolder = Rename the folder
notes-renameConfirm = Rename
notes-folderTaken = A folder with this name is already there.
notes-move = Move to…
notes-noFolder = No folder
notes-deleteFolder = Delete the folder
notes-deleteFolderTitle = Delete the folder “{ $name }”?
notes-deleteFolderDescription =
    { $count ->
        [one] Its note is kept, without a folder.
       *[other] Its { $count } notes are kept, without a folder.
    }
notes-deleteFolderNotes = Also put its notes in the trash
notes-favorite = Add to favorites
notes-unfavorite = Remove from favorites
notes-pin = Pin to the top
notes-unpin = Unpin
notes-copyLink = Copy the link
notes-linkCopied = Link copied: paste it in another note.
notes-delete = Delete
notes-deleted = Note moved to the trash
notes-restore = Restore
notes-trashHelp = Deleted notes stay here for { $days } days.
notes-trashEmpty = The trash is empty
notes-emptyTrash = Empty the trash
notes-emptyTrashTitle = Empty the trash?
notes-emptyTrashDescription =
    { $count ->
        [one] The note is deleted for good, with its history.
       *[other] The { $count } notes are deleted for good, with their history.
    }
notes-title = Title
notes-text = Text of the note
notes-textHint = Write in Markdown. [[Title]] links to another note.
notes-noText = No text
notes-project = Project
notes-noProject = No project
notes-addTag = Add a tag
notes-newTag = New tag…
notes-tagName = Tag name
notes-filterTag = Filter by tag
notes-anyTag = All tags
notes-clearFilters = Clear the filters
notes-noResult = No note found
notes-noFavorite = No favorite note
notes-empty = No note here
notes-choose = No note open
notes-chooseDescription = Choose one in the list, or create one.
notes-mode = View
notes-mode-edit = Edit
notes-mode-split = Side by side
notes-mode-preview = Preview
notes-saved = Saved
notes-saving = Saving…
notes-notSaved = Not saved
notes-conflict = This note was changed in another window. Your text is not saved yet.
notes-takeOther = Use the other version
notes-keepMine = Keep mine
notes-imageRefused = Images are not kept in notes yet. Paste a link instead.
notes-backlinks = Linked from
notes-missingLinks = Notes to create
notes-linksToOldTitle =
    { $count ->
        [one] One note still links to the old title.
       *[other] { $count } notes still link to the old title.
    }
notes-updateLinks = Update the links
notes-history = History
notes-historySince = What changed since this version
notes-historyRestore = Restore this version
notes-historyClose = Close the history
notes-historySame = Same text as now.
notes-historyMore =
    { $count ->
        [one] One more line.
       *[other] { $count } more lines.
    }
notes-historyEmpty = No earlier version
notes-historyEmptyDescription = A version is kept at most every 5 minutes while you write.
notes-export = Export…
notes-exportAll = Export all notes…
notes-exportHere = Export here
notes-exported =
    { $count ->
        [one] One note exported
       *[other] { $count } notes exported
    }
notes-importFiles = Import Markdown files…
notes-importFolder = Import a folder of files…
notes-importChoose = Import
notes-imported =
    { $count ->
        [one] One note imported
       *[other] { $count } notes imported
    }
notes-importEmpty = No Markdown file to import
notes-importSkipped =
    { $count ->
        [one] One file could not be read as text or is too large.
       *[other] { $count } files could not be read as text or are too large.
    }
notes-linkedTasks = Linked tasks
notes-linkNotFound = What this link leads to was not found
