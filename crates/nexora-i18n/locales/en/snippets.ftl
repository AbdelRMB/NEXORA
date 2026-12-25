snippets-label = Snippets
snippets-count =
    { $count ->
        [one] { $count } snippet
       *[other] { $count } snippets
    }
snippets-search = Search
snippets-new = New snippet
snippets-edit = Edit
snippets-save = Save
snippets-saved = Snippet saved
snippets-create = Create
snippets-add = Add
snippets-back = Back to the list
snippets-actions = Actions
snippets-copy = Copy
snippets-copied = “{ $title }” copied
snippets-copyTitle = { $title } (copy)
snippets-duplicate = Duplicate
snippets-favorite = Add to favorites
snippets-unfavorite = Remove from favorites
snippets-file = File in…
snippets-uses =
    { $count ->
        [one] Copied once
       *[other] Copied { $count } times
    }
snippets-moreLines =
    { $count ->
        [one] One more line, copied with the rest.
       *[other] { $count } more lines, copied with the rest.
    }
snippets-all = All snippets
snippets-favorites = Favorites
snippets-categories = Categories
snippets-category = Category
snippets-noCategory = No category
snippets-categoryActions = Category actions
snippets-newCategory = New category
snippets-categoryName = Category name
snippets-categoryTaken = A category already has this name.
snippets-rename = Rename…
snippets-renameCategory = Rename category
snippets-renameConfirm = Rename
snippets-moveUp = Move up
snippets-moveDown = Move down
snippets-deleteCategory = Delete category
snippets-deleteCategoryTitle = Delete the category “{ $name }”?
snippets-deleteCategoryDescription =
    { $count ->
        [one] Its snippet is kept, without a category.
       *[other] Its { $count } snippets are kept, without a category.
    }
snippets-title = Title
snippets-titlePlaceholder = Undo the last commit
snippets-titleNeeded = Give it a title.
snippets-titleLong = The title is too long.
snippets-description = Description
snippets-descriptionPlaceholder = What it is for
snippets-descriptionLong = The description is too long.
snippets-code = Code
snippets-codePlaceholder = Type or paste the code
snippets-codeNeeded = There is no code to save.
snippets-codeLong = The code is too long.
snippets-language = Language
snippets-automatic = Automatic
snippets-automaticFound = Automatic ({ $language })
snippets-plainText = Plain text
snippets-project = Project
snippets-noProject = No project
snippets-addTag = Tag
snippets-newTag = New tag
snippets-tagName = Tag name
snippets-filterLanguage = Filter by language
snippets-filterTag = Filter by tag
snippets-filterProject = Filter by project
snippets-anyLanguage = All languages
snippets-anyTag = All tags
snippets-anyProject = All projects
snippets-clearFilters = Clear filters
snippets-noResult = No snippet found
snippets-noFavorite = No favorite snippet
snippets-empty = No snippet yet
snippets-choose = Choose a snippet
snippets-chooseDescription = Its code is shown here, ready to copy.
snippets-sort-recent = Most recent first
snippets-sort-used = Most copied first
snippets-sort-name = By name
snippets-delete = Delete
snippets-deleteTitle = Delete “{ $title }”?
snippets-deleteDescription = It cannot be undone.
snippets-giveUpTitle = Discard your changes?
snippets-giveUp = Discard
snippets-giveUpDescription = What you typed in this snippet is not saved.
snippets-import = Import…
snippets-importChoose = Choose
snippets-importTitle = Import snippets
snippets-importRun = Import
snippets-importNew =
    { $count ->
        [0] No new snippet.
        [one] One new snippet.
       *[other] { $count } new snippets.
    }
snippets-importThere =
    { $count ->
        [one] One snippet is already there, with the same title and language:
       *[other] { $count } snippets are already there, with the same title and language:
    }
snippets-duplicates-skip = Keep mine
snippets-duplicates-replace = Replace mine with those of the file
snippets-duplicates-both = Keep both
snippets-imported =
    { $count ->
        [0] Nothing to import
        [one] One snippet imported
       *[other] { $count } snippets imported
    }
snippets-importEmpty = This file has no snippet.
snippets-importFormat = This file is not a snippet export.
snippets-importVersion = This file was made by a newer version of NEXORA.
snippets-importSize = This file is too large.
snippets-importEntry = Snippet { $index } of the file is not valid. Nothing was imported.
snippets-export = Export…
snippets-exported = Snippets exported
snippets-fillTitle = Fill in “{ $title }”
snippets-fillDescription = A field left empty keeps its name in the code.
snippets-fillPreview = What will be copied
snippets-noSelection = Select some text in a file or a terminal first.
snippets-importGists = Import from GitHub Gists…
snippets-gistsReading = Reading your gists…
snippets-gistsFrom = Your GitHub Gists
snippets-gistsEmpty = Your gists have no file to import.
snippets-gistsLeftOut =
    { $count ->
        [one] One file cannot be imported: it is empty or too big.
       *[other] { $count } files cannot be imported: they are empty or too big.
    }
