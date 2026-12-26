# Projects

## How projects are found

At each start, NEXORA searches your fixed drives for Git repositories that have a GitHub remote. It skips the folders of Windows, package caches, and heavy folders such as `node_modules` or `target`.

- Another folder: *Add a folder*, or *Search a folder for projects…* in the palette (`Ctrl+K`).
- Where to look, what to skip and how often: *Settings › Projects*. *Would this folder be skipped?* tells which rule applies to a folder.
- A project whose folder disappeared is shown as missing. It is never removed on its own: if you moved it, NEXORA offers to link it to its new folder, with its tasks and notes.

## Find your way

The *Projects* page can be searched, filtered, sorted and grouped, as a list or as cards. Save a set of filters as a view. Star a project to pin it in the sidebar. Tags have a name and a colour, and can be merged in *Settings › Projects*.

Right-click a project, or press *…*, to show it in the Explorer, archive it, remove it from NEXORA, move it to your repositories folder or open it in its own window. During a move to another drive, a bar at the bottom right shows the progress.

> [!WARNING]
> *Delete from this computer…* sends the folder of the project to the Recycle Bin, after you type its name. Removing it from NEXORA does not touch the folder; check *Do not detect it again* to keep it out of the list. Its tasks and notes stay, without a project, unless you check *Also put its tasks and notes in the trash*.

## The page of a project

When you open a project, the sidebar becomes its own. At the top of the window, the name of the project lets you change to another one, and *Global view* goes back to every page. The terminals go on running.

| Tab | What is in it |
|---|---|
| Overview | Description, saved commands, recent activity |
| Editor | The tree of the project, and the editor ([Files](./files.md)) |
| Git | Changes, history, branches ([Git](./git.md)) |
| Terminals | The terminals and saved commands of the project ([Terminals](./terminals.md)) |
| Tasks, Notes | Those of this project |
| Dependencies | The direct dependencies its manifests declare. Nothing is installed. *Check the versions* looks, with your agreement, for newer versions and known vulnerabilities |
| Requests | The HTTP requests of the project (see below) |
| Settings | Name, description, environment variables, and more |

The two buttons beside the path copy it, and copy a `nexora://` link to the project, to paste in a note or a document on this computer.

## Send HTTP requests

The *Requests* tab of a project keeps requests to send to an API. Choose the method, the address, the headers (one a line) and the body, then *Send*. What you write is saved as you go; the answer is not.

- `{{NAME}}` is replaced by the variable of that name in the chosen *Profile*. Variables are set in the *Settings* tab of the project.
- A token or a password goes in a secret variable: NEXORA refuses to save a header such as `Authorization` written in clear.
- *Import from OpenAPI* adds the requests of an OpenAPI or Swagger description, in JSON or YAML.
- A redirection is shown, not followed.
