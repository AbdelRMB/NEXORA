common-errors-CANCELLED = The operation was cancelled.
common-errors-CONFLICT = The operation conflicts with the current state. Refresh and try again.
common-errors-DB_BACKUP_FAILED = The database backup failed.
common-errors-DB_BUSY = The database is busy. Try again in a moment.
common-errors-DB_CORRUPTED = The database is damaged. Restore a backup in Settings › Storage.
common-errors-DB_MIGRATION_FAILED = The database could not be updated. A backup was kept in the backups folder.
common-errors-DB_NEWER_THAN_APP = The database was created by a newer version of NEXORA (schema { $version }, this version supports { $supported }). Install the latest version. Your data was not modified.
common-errors-DB_UNAVAILABLE = The database cannot be opened. Check that the disk is available and not full.
common-errors-DISCOVERY_ALREADY_RUNNING = A scan is already running.
common-errors-DISCOVERY_NO_ROOTS = Nothing to scan: choose at least one drive or folder.
common-errors-DISK_FULL = The disk is full: nothing was written. Free some space, then try again.
common-errors-GITHUB_AUTH_EXPIRED = Your GitHub connection expired or was revoked. Connect again.
common-errors-GITHUB_DEVICE_DENIED = The authorisation was refused on GitHub.
common-errors-GITHUB_DEVICE_EXPIRED = The code expired before it was approved. Start again.
common-errors-GITHUB_DEVICE_FLOW_UNAVAILABLE = This build cannot sign in through the browser: use a personal access token.
common-errors-GITHUB_FORBIDDEN = GitHub refused: your connection or your account lacks the permission needed for this action.
common-errors-GITHUB_NOT_CONNECTED = Connect your GitHub account first (Settings › GitHub).
common-errors-GITHUB_NOT_FOUND = GitHub does not find it: it was deleted, or it is private and your account has no access.
common-errors-GITHUB_OFFLINE = GitHub cannot be reached. The last known information is shown.
common-errors-GITHUB_ORG_RESTRICTED = The organisation { $org } restricts third-party applications. Ask its owners to approve NEXORA, or use a personal access token.
common-errors-GITHUB_RATE_LIMITED = The GitHub API quota is used up. Try again in a few minutes.
common-errors-GITHUB_TOKEN_INVALID = GitHub refused this token. Check that it is complete and not expired.
common-errors-GITHUB_UNAVAILABLE = GitHub answered with an error. Try again later.
common-errors-GITHUB_VALIDATION = GitHub refused the request: { $message }
common-errors-GIT_AUTH_REQUIRED = Git could not authenticate with the remote. Check that Git Credential Manager is set up (HTTPS), that your SSH key is loaded in the SSH agent, and that your account can access this repository.
common-errors-GIT_BRANCH_EXISTS = A branch named “{ $branch }” already exists.
common-errors-GIT_BRANCH_NOT_MERGED =
    { $commits ->
         [one] { $commits } commit of { $branch } exists nowhere else.
        *[other] { $commits } commits of { $branch } exist nowhere else.
    }
common-errors-GIT_COMMIT_PUSHED = This commit is already on GitHub: undoing it would rewrite the shared history.
common-errors-GIT_CONFLICT = The repository has conflicts to resolve first.
common-errors-GIT_DIRTY = Local changes would be overwritten. Commit or stash them first.
common-errors-GIT_DIVERGED = The branch and its upstream both have new commits: a fast-forward pull is not possible.
common-errors-GIT_DUBIOUS_OWNERSHIP = Git refuses this repository because the folder belongs to another user. Add it to safe.directory in your Git configuration to trust it.
common-errors-GIT_FAILED = Git could not complete the operation.
common-errors-GIT_IDENTITY_MISSING = Git does not know who you are: set your name and e-mail address.
common-errors-GIT_LOCKED = Another application is using this repository. Try again once it has finished.
common-errors-GIT_NETWORK = Git could not reach the remote. Check your connection.
common-errors-GIT_REMOTE_NOT_FOUND = The remote repository was not found. It may have been deleted or renamed, or your account cannot see it.
common-errors-GIT_NON_FAST_FORWARD = The remote has commits that you do not have locally. Pull them first.
common-errors-GIT_NOTHING_TO_COMMIT = There is nothing to commit.
common-errors-GIT_NOT_A_REPO = This folder is not a Git repository.
common-errors-GIT_NOT_INSTALLED = Git was not found on this computer. Install Git { $minimum } or later from git-scm.com, then restart NEXORA.
common-errors-GIT_NO_UPSTREAM = This branch is not published yet: it has no upstream branch.
common-errors-GIT_REF_INVALID = “{ $ref }” is not a valid branch or reference name.
common-errors-GIT_UNSAFE_CONFIG = NEXORA does not read this repository: its Git configuration names programs in a way that cannot be turned off. Look at its .git/config file.
common-errors-GIT_VERSION_UNSUPPORTED = Git { $version } is too old. NEXORA needs Git { $minimum } or later.
common-errors-INTERNAL = An unexpected error occurred. Details were written to the log file.
common-errors-INVALID_ARGUMENT = The request contains an invalid value.
common-errors-JOB_ALREADY_RUNNING = This task is already running.
common-errors-NOT_FOUND = The requested item no longer exists.
common-errors-PATH_ACCESS_DENIED = Access to this file or folder was denied.
common-errors-PATH_INVALID = This path is not valid.
common-errors-PATH_NOT_FOUND = This file or folder does not exist.
common-errors-PATH_OUTSIDE_ROOT = This path is outside the allowed folder.
common-errors-PATH_TOO_LONG = This path is too long.
common-errors-PATH_EXISTS = A file or folder with this name already exists here.
common-errors-PERMISSION_DENIED = You do not have permission to do this.
common-errors-PROCESS_FAILED = The program { $program } failed.
common-errors-PROCESS_NOT_FOUND = The program { $program } was not found. Check that it is installed and in the PATH.
common-errors-PROCESS_OUTPUT_TOO_LARGE = The program { $program } produced too much output and was stopped.
common-errors-PROCESS_TIMEOUT = The program { $program } took too long and was stopped.
common-errors-PROJECT_DELETE_REFUSED =
    This folder cannot be deleted from NEXORA { $reason ->
         [volumeRoot] : it is a whole drive.
         [protectedFolder] : it is your user folder or a folder of NEXORA.
         [notRepository] : it is not a Git repository.
         [link] : it is a link to another folder.
        *[other] .
    }
common-errors-PROJECT_IN_USE = { $path } is used by another program. Close the terminals, editors and programs that use it, then try again.
common-errors-PROJECT_MOVE_REFUSED =
    This folder cannot be moved { $reason ->
         [volumeRoot] : it is a whole drive.
         [protectedFolder] : it is your user folder or a folder of NEXORA.
         [link] : it is a link to another folder.
         [linked] : it is a worktree or a submodule of another repository.
         [targetInside] : it contains the repositories folder.
        *[other] .
    }
common-errors-SECRET_NOT_FOUND = The credential was not found. Sign in again.
common-errors-SECRET_STORE_UNAVAILABLE = The system credential store is not available. Secrets cannot be saved.
common-errors-SECRET_TOO_LARGE = This value is too large for the system credential store.
common-errors-TAG_NAME_TAKEN = A tag named “{ $name }” already exists. Merge the two tags instead.
common-errors-TERMINAL_CONSENT_REQUIRED = This command runs only after you approved it.
common-errors-TERMINAL_LIMIT_REACHED = { $limit } terminals are already open. Close one to open another.
common-errors-UPDATE_UNAVAILABLE = The update server cannot be reached. Try again later.
common-errors-UPDATE_INVALID = The update failed its security checks and was not installed.
common-errors-UPDATE_INSTALL_FAILED = The update to version { $version } did not install. The previous version is still in place.
common-errors-AI_KEY_INVALID = Google refuses this Gemini key. Check it in Settings › Git. A new key may need a minute before it works.
common-errors-AI_KEY_MISSING = Add your Gemini key in Settings › Git to use this.
common-errors-AI_QUOTA = The quota of your Gemini key is used up. Try again later.
common-errors-AI_UNAVAILABLE = Gemini could not be reached or gave no answer. Try again later.
common-errors-TIMEOUT = The operation took too long and was stopped.
common-errors-TRASH_FAILED = Windows could not move the folder to the Recycle Bin. A file may be open in another application.
common-errors-UNKNOWN = An unexpected error occurred.
common-errors-UNSUPPORTED_PLATFORM = This feature is not available on this system.
common-startup-failed = NEXORA could not start
common-errors-PLUGIN_INCOMPATIBLE = This extension was written for another version of NEXORA.
common-errors-PLUGIN_PERMISSION_DENIED = This extension does not have the permission it needs ({ $permission }).
common-errors-PLUGIN_FAILED = The extension stopped because of an error.
common-errors-PLUGIN_INVALID = This file is not an extension NEXORA accepts.
common-errors-REGISTRY_UNAVAILABLE = deps.dev could not be reached. Try again later.
common-errors-REQUEST_VARIABLE_MISSING = The variable { $name } has no value in this profile.
common-errors-REQUEST_SECRET = Not saved: { $header } holds a secret in clear. Put it in a secret variable of the project, then write { "{{TOKEN}}" } here, with the name of the variable.
common-errors-DATABASE_UNAVAILABLE = This database cannot be reached. Check its address and that it is started.
common-errors-DATABASE_PASSWORD = The database refuses this user or this password.
common-errors-DATABASE_READ_ONLY = This connection only reads. Allow changes in its settings to run this query.
common-errors-DATABASE_REFUSED = The database answered: { $message }
common-errors-DOCKER_UNAVAILABLE = Docker does not answer. Is it installed and started?
common-errors-DOCKER_FORBIDDEN = Docker refuses access to this Windows account.
common-errors-DOCKER_REFUSED = Docker refused: { $message }
common-errors-KUBERNETES_MISSING = kubectl was not found on this computer. Install it, then try again.
common-errors-KUBERNETES_UNAVAILABLE = The cluster does not answer.
common-errors-KUBERNETES_FORBIDDEN = The cluster refuses access to your account.
common-errors-KUBERNETES_REFUSED = kubectl refused: { $message }
common-errors-FORGE_UNAVAILABLE = The server does not answer.
common-errors-FORGE_NOT_FOUND = This repository does not exist, or your account does not see it.
common-errors-FORGE_FORBIDDEN = Your account may not read this.
common-errors-SYNC_FOLDER = The shared folder cannot be reached or written. Is its drive connected?
common-errors-SYNC_KEY = This key does not open the files of this folder.
common-errors-SYNC_TOO_LARGE = There is too much to synchronize in one file.
common-errors-FORGE_ACCOUNT_NEEDED = Connect an account to read this.
common-errors-FORGE_EXPIRED = The connection has expired. Connect the account again.
common-errors-FORGE_LIMITED = Too many questions were asked. Try again in a few minutes.
common-errors-FORGE_APP_REFUSED = The server does not know this application, or does not let it connect this way.
common-errors-FORGE_CODE_EXPIRED = The code has expired. Start again.
common-errors-FORGE_DENIED = The connection was refused in the browser.
common-errors-REQUEST_UNREACHABLE = The server could not be reached.
common-errors-REQUEST_CERTIFICATE = The secure connection failed: the certificate of the server is not trusted.
common-errors-REQUEST_TIMEOUT = The server did not answer in time.
common-errors-REQUEST_DESCRIPTION_INVALID = This file is not an OpenAPI description NEXORA can read.
