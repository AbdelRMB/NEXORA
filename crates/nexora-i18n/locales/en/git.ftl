git-all-columns-branch = Branch
git-all-columns-changes = Changes
git-all-columns-lastCommit = Last commit
git-all-columns-name = Repository
git-all-columns-sync = Sync
git-all-description =
    { $count ->
         [0] No repository
         [one] { $count } repository
        *[other] { $count } repositories
    } on this computer
git-all-fetchSelection =
    { $count ->
         [0] Fetch
        *[other] Fetch { $count } repositories
    }
git-all-fetchStarted =
    { $count ->
         [one] Fetching { $count } repository
        *[other] Fetching { $count } repositories
    }
git-all-filter-behind = Behind
git-all-filter-conflicts = Conflicts
git-all-filter-detached = Detached HEAD
git-all-filter-modified = Modified
git-all-filter-unpushed = Not pushed
git-all-filters = Filters
git-all-label = Repositories
git-all-noMatch = No repository matches the filters.
git-all-noUpstream = No upstream
git-all-none = No Git repository yet.
git-all-search = Search repositories
git-all-title = Git repositories
git-branches-actions = Actions of { $branch }
git-branches-aheadBehind = ↑{ $ahead } ↓{ $behind }
git-branches-bring = Bring them along
git-branches-changesDescription = What happens to your changes on { $branch }?
git-branches-changesHelp = Left changes are kept in a stash attached to this branch and offered back when you return to it.
git-branches-changesTitle = You have local changes
git-branches-checkout = Checkout
git-branches-compareWith = Compare with { $branch }
git-branches-create = Create
git-branches-created = Branch { $branch } created
git-branches-current = Current
git-branches-deleteAction = Delete…
git-branches-deleteAnyway = Delete anyway
git-branches-deleteOnRemote = Delete on the remote
git-branches-deleteRemoteAction = Delete on the remote…
git-branches-deleted = Branch { $branch } deleted
git-branches-deleteCurrent = The repository switches to { $branch }, then the branch is deleted on this computer.
git-branches-dirtyDescription = Your changes would be overwritten by this branch. Stash them, then switch? You will find them in the Stashes tab.
git-branches-dirtyTitle = Local changes are in the way
git-branches-fromBranch = From { $branch }
git-branches-fromHead = The current commit (HEAD)
git-branches-gone = Upstream deleted
git-branches-invalidName = Not a valid branch name.
git-branches-leave = Leave them on { $branch }
git-branches-local = Local
git-branches-merge = Merge
git-branches-mergeInto = Merge { $branch } into { $current }
git-branches-merged = { $branch } merged
git-branches-name = Name
git-branches-new = New branch
git-branches-newFrom = New branch from { $branch }…
git-branches-newName = New name
git-branches-newTitle = New branch
git-branches-none = No branch
git-branches-publishRenamed = Publish it under the new name
git-branches-rebase = Rebase
git-branches-rebaseOnto = Rebase { $current } on { $branch }
git-branches-rebased = Rebased on { $branch }
git-branches-recent = Recent
git-branches-remote = Remote
git-branches-remoteDeleteEveryone = The branch disappears for everyone who uses this remote.
git-branches-remoteDeleteTitle = Delete { $branch } on the remote?
git-branches-rename = Rename
git-branches-renameAction = Rename…
git-branches-renameTitle = Rename { $branch }
git-branches-renamed = Branch renamed to { $branch }
git-branches-search = Search branches
git-branches-squash = Squash and merge
git-branches-squashInto = Squash and merge { $branch } into { $current }
git-branches-squashWhat = All the changes of the branch are staged on the current one; you then write a single commit.
git-branches-squashed = Changes of { $branch } staged: write the commit
git-branches-startPoint = Starting from
git-branches-stashAndSwitch = Stash and switch
git-branches-switchToIt = Switch to the new branch
git-branches-switched = Switched to { $branch }
git-branches-unmergedLost =
    { $count ->
         [one] { $count } commit of this branch exists nowhere else: it will be lost.
        *[other] { $count } commits of this branch exist nowhere else: they will be lost.
    }
git-branches-unmergedTitle = Delete { $branch }?
git-changes-asList = Show as a list
git-changes-asTree = Show as a tree
git-changes-clean = No changes: the working tree is clean.
git-changes-discard =
    { $count ->
         [one] Discard the changes…
        *[other] Discard the changes of { $count } files…
    }
git-changes-dropHere = Drag files here
git-changes-actions = Actions of { $path }
git-changes-filter = Filter files
git-changes-history = History of this file
git-changes-ignoreExtension = Ignore every { $pattern } file
git-changes-ignoreFile = Ignore this file
git-changes-ignored = { $pattern } added to .gitignore
git-changes-label = Changed files
git-changes-openInEditor = Open in the editor
git-changes-openInNexora = Open in NEXORA
git-changes-root = Root folder
git-changes-sections-changes = Changes
git-changes-sections-conflicts = Conflicts
git-changes-sections-staged = Staged
git-changes-sections-untracked = Untracked
git-changes-stage = Stage
git-changes-stageEverything = Stage every change
git-changes-stageFile = Stage { $path }
git-changes-discardFile = Discard changes to { $path }…
git-changes-stageSection = Stage every file of “{ $section }”
git-changes-unstage = Unstage
git-changes-unstageAll = Unstage everything
git-changes-unstageFile = Unstage { $path }
git-commit-amend = Amend the last commit
git-commit-amendButton = Amend the commit on { $branch }
git-commit-author = As { $name } <{ $email }>
git-commit-button = Commit to { $branch }
git-commit-change = Change
git-commit-confirm = Commit
git-commit-confirmTitle = Commit anyway?
git-commit-conflicts = You can commit again once every conflict is resolved. Pick a file to start.
git-commit-counter = Keep the title under { $soft } characters, { $max } at most.
git-commit-description = Commit description
git-commit-descriptionPlaceholder = Description
git-commit-failedOutput = What git printed:
git-commit-label = Commit
git-commit-lastUnpushed = Last commit, not pushed: { $subject }
git-commit-noIdentity = Git does not know your name and e-mail address yet.
git-commit-protected = { $branch } is a protected branch: commits usually go through a pull request.
git-commit-setIdentity = Set them
git-commit-suggest = Write the message from the staged changes
git-commit-title = Commit title
git-commit-titlePlaceholder = Summary (required)
git-commit-undo = Undo
git-commit-undoTitle = Undo the last commit?
git-commit-undoWhat = “{ $subject }” is removed; its changes stay staged.
git-commit-undone = Commit undone: its changes are staged
git-commit-warnLarge = { $path } is large ({ $size })
git-commit-warnSecret = { $path } may contain credentials
git-compare-commits = Commits
git-compare-noCommit = No commit.
git-compare-summary =
    { $head } has { $ahead ->
         [0] no commit
         [one] { $ahead } commit
        *[other] { $ahead } commits
    } { $base } has not, and lacks { $behind ->
         [0] none of its commits
         [one] { $behind } of its commits
        *[other] { $behind } of its commits
    }.
git-compare-title = { $head } compared with { $base }
git-conflicts-ours = Keep my whole file
git-conflicts-theirs = Keep their whole file
git-conflicts-oursDeleted = Keep my deletion
git-conflicts-theirsDeleted = Keep their deletion
git-conflicts-bothModified = Modified on both sides
git-conflicts-bothAdded = Added on both sides, with different contents
git-conflicts-bothDeleted = Deleted or renamed on both sides
git-conflicts-deletedByUs = Deleted on my side, modified on theirs
git-conflicts-deletedByThem = Modified on my side, deleted on theirs
git-conflicts-addedByUs = Added on my side only
git-conflicts-addedByThem = Added on their side only
git-conflicts-rebaseSides = During a rebase the sides are swapped: “my version” is the branch you rebase onto, “their version” is your commit being replayed.
git-conflicts-position = Conflict { $number } of { $count }
git-conflicts-previous = Previous conflict
git-conflicts-next = Next conflict
git-conflicts-nextOpen = Next to resolve
git-conflicts-takeOurs = Take mine
git-conflicts-takeTheirs = Take theirs
git-conflicts-takeBoth = Take both
git-conflicts-base = Original version
git-conflicts-noBase = The original version is not available for these lines.
git-conflicts-noLines = No lines in this version.
git-conflicts-result = Result
git-conflicts-resultHint = Take a version above, or write the result here
git-conflicts-stateOpen = To resolve
git-conflicts-stateOurs = My version
git-conflicts-stateTheirs = Their version
git-conflicts-stateBoth = Mine, then theirs
git-conflicts-stateEdited = Edited by hand
git-conflicts-stateRemoved = These lines will be removed
git-conflicts-progress = Resolved: { $done }/{ $count }
git-conflicts-markResolved = Mark as resolved
git-conflicts-noneLeft = No conflict left in this file
git-conflicts-noneLeftWhat = It was resolved outside the assistant. Mark it as resolved to continue.
git-conflicts-broken = The conflict markers do not match
git-conflicts-brokenWhat = Open the file in your editor to fix them, or keep one version of the whole file.
git-conflicts-whole = One version has to be chosen
git-conflicts-wholeWhat = This file cannot be merged line by line. Keep one side with the buttons above.
git-diff-added = Added
git-diff-after = After
git-diff-before = Before
git-diff-binary = Binary file: no text to compare.
git-diff-copied = Copied from { $from } to { $to } ({ $similarity }% similar)
git-diff-deleted = Deleted
git-diff-empty = No difference to show.
git-diff-ignoreWhitespace = Ignore whitespace
git-diff-label = Changes of { $path }
git-diff-layout = Diff layout
git-diff-mode = Mode changed from { $from } to { $to }
git-diff-modified = Modified
git-diff-noImage = Not present
git-diff-noNewline = No newline at end of file
git-diff-renamed = Renamed from { $from } to { $to } ({ $similarity }% similar)
git-diff-showAnyway = Show it anyway
git-diff-split = Side by side
git-diff-tooLarge = Large diff ({ $size }): not loaded automatically.
git-diff-unified = Unified
git-discard-confirm = Discard
git-discard-description = Changes of tracked files are lost for Git; NEXORA keeps a copy in its data folder (discarded). Untracked files go to the recycle bin.
git-discard-more =
    { $count ->
         [one] and { $count } more file
        *[other] and { $count } more files
    }
git-discard-title =
    { $count ->
         [one] Discard the changes of this file?
        *[other] Discard the changes of { $count } files?
    }
git-discard-tracked = { $path }: changes lost
git-discard-untracked = { $path }: moved to the recycle bin
git-header-aheadTitle =
    { $count ->
         [0] Nothing to push
         [one] { $count } commit to push
        *[other] { $count } commits to push
    }
git-header-behindTitle =
    { $count ->
         [0] Nothing to pull
         [one] { $count } commit to pull
        *[other] { $count } commits to pull
    }
git-header-detached = Detached HEAD
git-header-fetch = Fetch
git-header-fetchedAt = Fetched { $when }
git-header-forcePush = Force push…
git-header-lastCommit = Last commit by { $author }
git-header-neverFetched = Never fetched
git-header-noBranch = No branch
git-header-noRemote = No remote
git-header-notPublished = Not published
git-header-publish = Publish
git-header-pull = Pull
git-header-push = Push
git-header-pushOptions = Push options
git-header-pushTags = Push with tags
git-header-switchBranch = Switch branch (Ctrl+Shift+B)
git-header-tracking = Tracking { $upstream }
git-history-actions = Actions of { $hash }
git-history-allBranches = All branches
git-history-branchHere = New branch from this commit…
git-history-branchTitle = New branch from { $hash }
git-history-cherryPick = Cherry-pick on the current branch
git-history-cherryPicked = { $hash } applied
git-history-cherryTitle = Cherry-pick { $hash }?
git-history-cherryWhat = The changes of “{ $subject }” are applied on the current branch as a new commit.
git-history-clearFile = Show every file
git-history-copyHash = Copy the hash
git-history-createTag = Create the tag
git-history-currentBranch = This branch
git-history-empty = No commit yet.
git-history-fileFilter = File: { $path }
git-history-files = Changed files
git-history-hashCopied = Hash copied
git-history-label = Commits
git-history-merge = Merge
git-history-more = Load more commits
git-history-noResult = No commit found.
git-history-revert = Revert this commit
git-history-revertTitle = Revert { $hash }?
git-history-revertWhat = A new commit undoes the changes of “{ $subject }”.
git-history-reverted = { $hash } reverted
git-history-scope = History of
git-history-search = Search messages, authors, hashes
git-history-tagHere = Tag this commit…
git-history-tagMessage = Message
git-history-tagMessageHelp = With a message, the tag is annotated.
git-history-tagTitle = Tag { $hash }
git-history-tagged = Tag { $tag } created
git-history-truncated = This commit is too large: its files are listed without their changes.
git-identity-description = Recorded as the author of your commits.
git-identity-email = E-mail address
git-identity-global = Every repository (global configuration)
git-identity-name = Name
git-identity-repository = This repository only
git-identity-save = Save
git-identity-scope = Applies to
git-identity-title = Git identity
git-left-discard = Discard
git-left-discardTitle = Discard the left changes?
git-left-discardWhat = The changes left on { $branch } are lost.
git-left-message = You left changes on { $branch }.
git-left-restore = Restore them
git-left-restored = Changes restored
git-letters-A = Added
git-letters-C = Copied
git-letters-D = Deleted
git-letters-M = Modified
git-letters-R = Renamed
git-letters-T = Type changed
git-letters-U = Conflict
git-letters-untracked = Untracked
git-operation-abort = Abort
git-operation-abortTitle = Abort the operation?
git-operation-abortWhat = The repository goes back to its state before the operation; resolutions in progress are lost.
git-operation-aborted = Operation aborted
git-operation-conflictsLeft =
    { $count ->
         [one] { $count } file still in conflict.
        *[other] { $count } files still in conflict.
    }
git-operation-continue = Continue
git-operation-continued = Operation continued
git-operation-skip = Skip this commit
git-operation-skipTitle = Skip this commit?
git-operation-skipWhat = The commit being replayed is left out of the branch, with its changes and the resolutions in progress. The rebase goes on with the next one.
git-operation-skipped = Commit skipped
git-picker-create = Create a branch with this name…
git-picker-empty = No branch found.
git-picker-label = Switch branch
git-picker-noProject = Open a project to switch its branch.
git-picker-placeholder = Branch name
git-pull-autostash = Stash, pull and restore
git-pull-dirtyDescription = Put them aside during the pull and restore them afterwards (automatic stash)?
git-pull-dirtyTitle = You have local changes
git-push-forceConfirm = Force push
git-push-forceLease = The commits of { $upstream } are replaced by yours, only if nobody pushed since your last fetch (--force-with-lease).
git-push-forceLost = Commits that exist only on the remote are lost for everyone.
git-push-forceTitle = Force push { $branch }?
git-push-publish = Publish
git-push-publishDescription = The branch is sent to { $remote } under the name { $branch } and follows it from now on.
git-push-publishTitle = Publish { $branch }?
git-push-pullThenPush = Pull, then push
git-push-rejectedDescription = { $upstream } has commits you do not have yet. Pull them first, then push again.
git-push-rejectedTitle = Push rejected
git-stash-applied = Stash applied
git-stash-apply = Apply
git-stash-description = Your changes are put aside and the working tree becomes clean. Restore them later from this tab.
git-stash-drop = Drop
git-stash-dropConfirm = Drop
git-stash-dropLost = The changes of “{ $message }” are lost.
git-stash-dropTitle = Drop this stash?
git-stash-empty = No stash
git-stash-emptyDescription = Stashing puts your changes aside to switch branches or pull.
git-stash-label = Stashes
git-stash-message = Message
git-stash-new = Stash changes
git-stash-pop = Pop
git-stash-popped = Stash restored and removed
git-stash-save = Stash
git-stash-saved = Changes stashed
git-stash-stagedOnly = Only the staged changes
git-stash-title = Stash the changes
git-stash-untracked = Include untracked files
git-view-actions = Actions
git-view-branches = Branches
git-view-changes =
    { $count ->
         [0] Changes
        *[other] Changes ({ $count })
    }
git-view-history = History
git-view-installGit = Install Git for Windows, then restart NEXORA, or choose git.exe in Settings › Git.
git-view-large = Large repository: { $files } tracked files, { $size }. Some reads may take a while.
git-view-notARepo = This project is not a Git repository
git-view-notARepoDescription = NEXORA finds no Git repository in its folder. You can create one to follow its changes.
git-view-operation-bisect = A bisect is in progress (git bisect reset ends it).
git-view-operation-cherry-pick = A cherry-pick is in progress. Resolve the conflicts, then continue; or abort it.
git-view-operation-merge = A merge is in progress. Resolve the conflicts, then continue; or abort it.
git-view-operation-rebase = A rebase is in progress. Resolve the conflicts then continue, skip this commit, or abort.
git-view-operation-revert = A revert is in progress. Resolve the conflicts, then continue; or abort it.
git-view-pickFile = Select a file to see its changes.
git-view-sections = Git sections
git-view-stashes = Stashes
git-view-truncated = Only the first { $count } changed files are listed.
git-desktop-changes = Changes
git-desktop-history = History
git-desktop-stashed = Stashed changes
git-desktop-noChanges = No local changes
git-desktop-noChangesDescription = There are no uncommitted changes in this repository. Here are some suggestions for what to do next.
git-desktop-publishTitle = Publish your branch
git-desktop-publishDescription = The current branch is not on GitHub yet. Publish it to share your commits.
git-desktop-publishButton = Publish branch
git-desktop-pullTitle = Pull the commits from origin
git-desktop-pullDescription =
    { $count ->
         [one] The remote branch has { $count } commit that is not on your computer yet.
        *[other] The remote branch has { $count } commits that are not on your computer yet.
    }
git-desktop-pullButton = Pull origin
git-desktop-pushTitle = Push your commits to origin
git-desktop-pushDescription =
    { $count ->
         [one] You have { $count } local commit waiting to be pushed to GitHub.
        *[other] You have { $count } local commits waiting to be pushed to GitHub.
    }
git-desktop-pushButton = Push origin
git-desktop-fetchTitle = Look for changes on GitHub
git-desktop-fetchDescription = Your branch is up to date with what was last fetched. Fetch origin to check for new commits.
git-desktop-fetchButton = Fetch origin
git-desktop-pullRequests = PR
git-desktop-issues = Issues
git-desktop-actions = Actions
git-desktop-releases = Releases
git-desktop-code = Code
git-desktop-tabs = Parts of the repository
git-lines-added = Added line { $line }
git-lines-clear = Clear the selection
git-lines-count =
    { $count ->
        [one] { $count } line selected
       *[other] { $count } lines selected
    }
git-lines-deleted = Deleted line { $line }
git-lines-discard = Discard…
git-lines-discardDescription = The rest of { $path } does not change. A copy of the file is kept in the NEXORA data folder.
git-lines-discardHunk = Discard…
git-lines-discardTitle =
    { $count ->
        [one] Discard { $count } changed line?
       *[other] Discard { $count } changed lines?
    }
git-lines-refused = These lines cannot be taken without their neighbours, or the file changed in the meantime. Nothing was changed.
git-lines-stage = Stage the lines
git-lines-stageHunk = Stage this block
git-lines-unstage = Unstage the lines
git-lines-unstageHunk = Unstage this block
git-history-checkoutMenu = Check out this commit
git-history-checkout = Check out
git-history-checkoutTitle = Check out { $hash }?
git-history-checkoutWhat = You will be on no branch (detached HEAD): a commit made there belongs to no branch until you create one.
git-history-checkedOut = { $hash } checked out
git-history-reset = Reset to this commit…
git-history-resetTitle = Reset { $branch } to { $hash }?
git-history-resetConfirm = Reset
git-history-resetPushed = { $count ->
    [one] One of them is already pushed: the next push of the branch will have to force it.
   *[other] { $count } of them are already pushed: the next push of the branch will have to force it.
}
git-history-resetDone = { $branch } reset to { $hash }
git-history-resetNone = This commit is already the last one of the branch.
git-history-viewOnGithub = View on GitHub
git-commit-amendPushed = Already pushed to { $upstream }: amending rewrites this commit, and the next push will have to force it.
git-tags-push = Push the tag { $tag }
git-tags-pushed = Tag { $tag } pushed
git-tags-delete = Delete the tag { $tag }…
git-tags-deleteTitle = Delete the tag { $tag }?
git-tags-deleteConfirm = Delete
git-tags-deleteWhat = The commit stays; only the tag is removed from this repository.
git-tags-deleteRemote = Also delete it on the remote
git-tags-deleted = Tag { $tag } deleted
git-rewrite-moveUp = Move up (after the next commit)
git-rewrite-moveDown = Move down (before the previous commit)
git-rewrite-squash = Squash into the previous commit
git-rewrite-reword = Edit the message…
git-rewrite-drop = Remove this commit…
git-rewrite-rewordTitle = Message of { $hash }
git-rewrite-rewordWhat = The summary changes; the description of the commit is kept.
git-rewrite-subject = Summary
git-rewrite-rewordConfirm = Save
git-rewrite-title = Rewrite the history of { $branch }?
git-rewrite-confirm = Rewrite
git-rewrite-dropTitle = Remove this commit?
git-rewrite-dropConfirm = Remove
git-rewrite-dropWhat = Its changes leave the branch. The commits after it are replayed without them.
git-rewrite-commits = { $count ->
    [one] One commit of { $branch } is rewritten.
   *[other] { $count } commits of { $branch } are rewritten.
}
git-rewrite-moved = Commit moved
git-rewrite-squashed = Commits squashed
git-rewrite-reworded = Message changed
git-rewrite-dropped = Commit removed
git-changes-reveal = Show in Explorer
git-changes-copyPath = Copy the full path
git-changes-copyRelativePath = Copy the relative path
git-changes-pathCopied = Path copied
git-view-tags = Tags
git-tags-title = Tags
git-tags-description = Names given to commits, often for versions. A tag not on the remote yet is marked.
git-tags-filter = Filter tags
git-tags-new = New tag
git-tags-pushAll = Push all tags
git-tags-allPushed = Tags pushed
git-tags-annotated = annotated
git-tags-localOnly = not pushed
git-tags-empty = No tag
git-tags-emptyDescription = Tag the current commit with “New tag”, or any commit from its menu in the history.
git-tags-noMatch = No tag matches.
git-compare-onlyOn = Only on { $branch } ({ $count })
git-compare-stats = { $files ->
    [0] No file changed
    [one] 1 file changed
   *[other] { $files } files changed
  }, +{ $additions } −{ $deletions } (since they diverged)
git-compare-noDifference = The two branches have the same files.
git-init-open = Create a Git repository…
git-init-title = Create a Git repository
git-init-what = Git starts following the files of this folder. Nothing is committed: your files appear in Changes, ready for a first commit.
git-init-branch = First branch
git-init-branchHint = Usually main.
git-init-branchInvalid = Not a valid branch name.
git-init-gitignore = .gitignore
git-init-addGitignore = Add a .gitignore
git-init-gitignoreFrom = Proposed for the technologies detected: { $technologies }. Edit it as you like.
git-init-gitignoreCommon = No technology detected: only the usual local files are proposed.
git-init-gitignoreKept = The project already has a .gitignore: it is kept.
git-init-confirm = Create the repository
git-init-done = Git repository created

git-merge-title = Merge into { $current }
git-merge-branch = Branch to merge
git-merge-method = Method
git-merge-commit = Merge commit
git-merge-confirm = Merge { $branch } into { $current }
git-merge-upToDate = { $current } already has every commit of { $branch }: there is nothing to merge.
git-merge-clean =
    { $count ->
        [one] No conflict: the commit of { $branch } joins { $current }.
       *[other] No conflict: the { $count } commits of { $branch } join { $current }.
    }
git-merge-fastForward = No conflict: { $current } moves forward to { $branch } (fast-forward), without a merge commit.
git-merge-conflicts =
    { $count ->
        [one] 1 file will be in conflict. You will resolve it before the merge is finished, or abort it.
       *[other] { $count } files will be in conflict. You will resolve them before the merge is finished, or abort it.
    }
git-merge-unknown = { $count } commits of { $branch } join { $current }. Conflicts cannot be foreseen with this version of Git (2.38 or later is needed).
git-merge-commits = Incoming commits ({ $count })
git-merge-files = Files changed ({ $count })
git-merge-filesMore = Files changed (more than { $count })
git-merge-moreFiles = And other files…
git-merge-conflict = conflict
git-merge-noFf = Create a merge commit anyway (--no-ff)
git-merge-noBranch = There is no other branch to merge.

git-rebase-title = Rebase { $current }
git-rebase-branch = Rebase onto
git-rebase-confirm = Rebase onto { $branch }
git-rebase-upToDate = { $current } already has every commit of { $branch }: there is nothing to rebase.
git-rebase-forward = { $current } has no commit of its own to replay: it moves forward to { $branch }.
git-rebase-clean =
    { $count ->
        [one] No conflict: the commit of { $current } is replayed after those of { $branch }.
       *[other] No conflict: the { $count } commits of { $current } are replayed after those of { $branch }.
    }
git-rebase-stops = The rebase will stop on commit { $hash }, which is in conflict. You will resolve it and continue, skip the commit, or abort. The commits after it may also be in conflict.
git-rebase-unknown =
    { $count ->
        [one] The commit of { $current } is replayed after those of { $branch }. Conflicts could not be foreseen (this needs Git 2.40 or later).
       *[other] The { $count } commits of { $current } are replayed after those of { $branch }. Conflicts could not be foreseen (this needs Git 2.40 or later, and 50 commits at most).
    }
git-rebase-commits = Commits replayed ({ $count })
git-rebase-incoming = New commits of { $branch } ({ $count })
git-rebase-files = Files in conflict ({ $count })
git-rebase-hashes = The commits replayed get new hashes. None of them is pushed yet.
git-rebase-pushed =
    { $count ->
        [one] The commits replayed get new hashes. One is already pushed: the next push will have to force it.
       *[other] The commits replayed get new hashes. { $count } are already pushed: the next push will have to force it.
    }
git-rebase-merges =
    { $count ->
        [one] The merge commit of the branch is not kept: only its commits are.
       *[other] The { $count } merge commits of the branch are not kept: only their commits are.
    }
git-rebase-localChanges = Your uncommitted changes are put aside during the rebase, then put back.
git-rebase-noBranch = There is no other branch to rebase onto.

git-reset-mode = What happens to the changes
git-reset-soft = Keep staged (soft)
git-reset-mixed = Keep unstaged (mixed)
git-reset-hard = Discard (hard)
git-reset-softWhat = The changes of the commits removed stay, staged and ready to be committed again. Your files do not change.
git-reset-mixedWhat = The changes of the commits removed stay in your files, not staged. Nothing is staged any more.
git-reset-hardWhat = The changes of the commits removed are discarded: your files go back to this commit.
git-reset-hardLocal = The changes of the commits removed and your uncommitted changes are discarded. A copy of the files with uncommitted changes is kept.
git-reset-commits = Commits removed ({ $count })
git-reset-filesSoft = Files staged again ({ $count })
git-reset-filesMixed = Files left modified ({ $count })
git-reset-filesHard = Files put back ({ $count })
git-reset-uncommitted = uncommitted
git-desktop-commits = Commits
git-desktop-discussions = Discussions
git-commit-signedGpg = Signed commits (GPG)
git-commit-signedSsh = Signed commits (SSH)
git-commit-signedX509 = Signed commits (X.509)
git-commit-signedNoKey = Signing is on without a key: set user.signingkey, or the commits will fail.
git-view-worktrees = Worktrees and submodules
git-worktrees-title = Worktrees
git-worktrees-description = Other folders of the same repository, each on its own branch: work on two branches without leaving one.
git-worktrees-new = New worktree
git-worktrees-current = this project
git-worktrees-main = main folder
git-worktrees-locked = locked
git-worktrees-missing = folder not found
git-worktrees-open = Open
git-worktrees-remove = Remove the worktree { $name }…
git-worktrees-removeTitle = Remove the worktree { $name }?
git-worktrees-removeConfirm = Remove
git-worktrees-removeWhat = Its folder goes to the recycle bin, with the files Git ignores.
git-worktrees-branchKept = The branch { $branch } and its commits stay in the repository.
git-worktrees-commitLost = It is on no branch: the commits made there after { $hash } may be lost.
git-worktrees-forgetWhat = Its folder is already gone: the repository only forgets it.
git-worktrees-removed = Worktree removed
git-worktrees-added = Worktree made on { $branch }
git-worktrees-branch = Branch
git-worktrees-branchHint = An existing branch, or the name of a new one.
git-worktrees-branchExists = This branch exists: it is checked out as it is.
git-worktrees-branchNew = New branch, made from the current commit.
git-worktrees-folder = Name of the folder
git-worktrees-add = Create
git-submodules-title = Submodules
git-submodules-description = Other repositories this one uses, each at a precise commit.
git-submodules-missing = not downloaded
git-submodules-upToDate = up to date
git-submodules-moved = on another commit
git-submodules-download = Download
git-submodules-back = Put back
git-submodules-all = Update all
git-submodules-updated = Submodules up to date
git-submodules-backTitle = Leave the current commit?
git-submodules-backConfirm = Put back
git-submodules-backWhat = A submodule is on another commit than the one this repository asks for. It goes back to it; commits made there on no branch may be lost.
git-desktop-wiki = Wiki
git-history-chosenBranches = Choose…
git-history-firstParent = Main line only, without the merged commits
git-graph-title = Branches of the graph
git-graph-search = Search a branch
git-graph-change = Change
git-graph-show = { $count ->
        [one] Show { $count } branch
       *[other] Show { $count } branches
    }
git-graph-tooMany = { $count } branches at most.
git-history-explain = Sum up with Gemini
