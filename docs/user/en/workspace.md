# Search, workspaces and dashboard

## The palette

`Ctrl+K` opens it from anywhere. Type a few letters to find a command, a project, a file, a task, a note, a branch or a setting. A prefix limits the search:

| Prefix | Finds |
|---|---|
| `>` | Commands (`Ctrl+Shift+P`) |
| `p:` | Projects |
| `f:` | Files |
| `b:`, `c:` | Branches and commits |
| `s:` | Snippets |

The *Search* page (`Ctrl+Shift+F`) shows every result, with filters by type, project and date.

## Workspaces

A workspace gathers projects, with its own dashboard, windows and terminals: one for work, one for your own projects, for instance. Switch with the button at the top left or `Ctrl+Alt+W`. *Settings › Workspaces* orders, copies, exports and deletes them. Deleting a workspace deletes no project.

## Dashboard

It is made of widgets: recent projects, Git, tasks, notes, GitHub, statistics… *Customize* adds, moves and resizes them, and offers ready-made layouts.

## Notifications

The bell at the top keeps the notifications of the last 30 days. *Settings › Notifications* chooses, for each kind, whether it shows in the window, in Windows, or not at all, and when not to disturb you. NEXORA also tells you when an update is ready, when a backup failed and when the disk is almost full.

## Statistics

They are off until you turn them on in *Statistics*: commits, time by project, languages. They are computed on your computer and stay there.

At the bottom of the page, *Local servers* shows the programs that listen to a port, with their project: open their address, copy it or stop them.

## GitLab and Bitbucket

Turn *GitLab and Bitbucket* on in the *Extensions* page to add a page to the sidebar. It shows the merge requests, the issues and the pipelines of your projects cloned from GitLab or Bitbucket. It changes nothing.

- Only the repositories of GitHub are found on their own: add the others with *Add a folder*, in *Projects*.
- Click a line to read its description and its comments. A pipeline opens in the browser.
- A public repository needs no account. For a private one, or a GitLab server of your company, open *Accounts* and follow the hints.
- GitLab gives the comments only to an account, even those of a public repository. Bitbucket no longer gives access to its issues.

## Docker

Turn *Docker* on in the *Extensions* page to add a page to the sidebar. It shows the containers, by Compose project, and the images of the Docker engine of this computer.

- Start, stop or restart a container, or all those of a Compose project.
- *Logs* shows the last 1,000 lines a container wrote.
- Removing a container asks for a confirmation and keeps its volumes.

Docker must be installed and started. NEXORA never connects to a remote Docker.

## Kubernetes

Turn *Kubernetes* on in the *Extensions* page to add a page to the sidebar. It shows the pods of your clusters, those that fail first. It changes nothing.

- Choose a context: NEXORA contacts no cluster before that. *Refresh* reads its pods again.
- *Logs* shows the last 2,000 lines of each container of a pod. If it restarted, *Logs before the last restart* helps to understand why.

`kubectl` must be installed. NEXORA uses its configuration, with your accounts.

## Databases

Turn *Databases* on in the *Extensions* page to add a page to the sidebar. It opens a SQLite file, or connects to a PostgreSQL, MySQL or MariaDB server.

- Click a table to see its first 100 rows, or write a query then press `Ctrl+Enter`. One query at a time, 1,000 rows at most.
- A connection only reads until you tick *Allow queries that change the data*. This guards against mistakes: for a database that matters, also use an account that may only read.
- The password is kept in the vault of Windows. The queries you wrote are forgotten when NEXORA closes.
- For a server outside your computer, tick *Encrypt the connection (TLS) and check the certificate of the server*.
