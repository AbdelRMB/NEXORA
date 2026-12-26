# Settings and keyboard shortcuts

`Settings` has a search field that looks in every section. A setting you changed has a button that gives its default value back.

| Section | What is in it |
|---|---|
| General | Language, start with Windows, first page, options of the editor |
| Appearance | Theme, accent colour, size of the interface and of the text, sidebar |
| Projects | Where to search, exclusions, tags |
| Workspaces | Create, order, copy, export |
| Git, GitHub | Behaviour of Git, Gemini key, accounts and permissions |
| Terminal | Default shell, font, profiles |
| Notifications | What to show, and where |
| Keyboard shortcuts | Every shortcut, to change, export and import |
| Privacy | What is kept, and how to erase it |
| Storage | Space used, backups, reset |
| Synchronization | Your other computers, the teams |
| Updates | Version, channel, what is new |
| Advanced | Export and import of the settings, logs, diagnostic file |

The *Extensions* page installs and uninstalls the parts of NEXORA, like Docker. Their data is kept.

## Installing an extension

In the *Extensions* page, select an extension under *Available*, then *Install*. *Install from a file…* opens a `.dwx` file. NEXORA shows its author and what it asks for before installing it. It runs apart and only gets what you accepted. The rating comes from the accounts of the NEXORA site, where you can give yours.

- NEXORA does not check who the author of a file is: only install files that come from a place you trust. "Sensitive" marks a permission to look at closely.
- Its pages and commands are in its details and in the palette (`Ctrl+K`).
- Its details let you take a permission back. *Uninstall* deletes the extension and its data.
- *Update* appears when the catalogue has a newer version. For a file, install the new one: it must come from the same author.

## Main shortcuts

| Keys | Action |
|---|---|
| `Ctrl+K` | Palette |
| `Ctrl+Shift+P` | Commands |
| `Ctrl+P` | Go to a project; inside a project, to a file |
| `Ctrl+Shift+F` | Search page |
| `Ctrl+/` | List of the shortcuts |
| `Ctrl+B`, `Ctrl+J`, `Ctrl+Alt+B` | Sidebar, bottom panel, details panel |
| `Alt+Left`, `Alt+Right` | Back, forward |
| `Ctrl+Shift+T` | New terminal |
| `Ctrl+Shift+B` | Branches |
| `Ctrl+Shift+N`, `Ctrl+Alt+N`, `Ctrl+Alt+S` | New task, note, snippet |
| `Ctrl+Alt+W` | Switch workspace |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | Size of the interface |

## Several computers

*Settings › Synchronization* keeps the same tasks, notes, snippets and settings on your computers. It needs a folder they already share, on OneDrive or a network drive.

1. On the first one, *Synchronize this computer*, choose the folder and leave the key empty.
2. *Copy the key*, and keep it in a password manager: without it, the folder cannot be read.
3. On the others, choose the same folder and paste the key.

NEXORA synchronizes every two minutes. If the same thing changed in two places, the most recent change stays. Paths, commands and secrets are never sent.

## Share with a team

*Add a team* does the same with a common folder, its key and a name. Nothing goes there on its own: share a note, a snippet or a workspace from its menu (right-click). Each member can change it. If you stop sharing, everyone keeps their copy.

Whoever has the key and the folder can read everything. To leave someone out, make a new folder with a new key.

## Move to another computer

*Settings › Advanced* exports the settings to a file. Paths, commands and secrets are left out: set them again on the other computer. Tasks and notes are not in that file: export the notes from their page. *Settings › Storage* makes a backup of the whole database.
