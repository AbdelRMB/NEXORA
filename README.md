<div align="center">

<img src="./crates/nexora-app/resources/appicon.svg" width="136" alt="NEXORA logo: an N made of a folded ribbon, crossed by four coloured lines">

# NEXORA

**All your development projects in a single Windows app.**

Git, GitHub, terminals, editor, tasks and notes, gathered around each project.

[![Windows 10 and 11](https://img.shields.io/badge/Windows-10_and_11-7472f0?style=flat-square&labelColor=0e0f11)](#install)
[![Written in Rust](https://img.shields.io/badge/Rust-native_interface-7472f0?style=flat-square&labelColor=0e0f11)](#under-the-hood)
[![PolyForm Strict 1.0.0 licence](https://img.shields.io/badge/licence-PolyForm_Strict-7472f0?style=flat-square&labelColor=0e0f11)](#licence)

**English** · [Français](./README.fr.md)

**[Download](https://nexora.abdelrahimriche.com)** · [User guide](./docs/user/en/README.md) · [What's new (French)](./CHANGELOG.md) · [Report a bug](https://github.com/AbdelRMB/NEXORA/issues/new/choose)

<br>

<img src="./docs/screenshots/git-en.png" alt="The Git page of a project: changed files, diff and commit">

</div>

## Why NEXORA

A project is a Git repository, a GitHub page, two or three terminals, an editor, a to-do list and some notes. Usually each one lives in its own window, and none of them knows about the others.

NEXORA brings them together. It finds the repositories already on your drives, then gives each project its own space: open it, and everything is there. Switch to another one, and the terminals of the first keep running.

It answers three questions:

- **Where do my projects stand?** Forgotten changes, commits never pushed, branches that are behind.
- **What do I have to do?** Today's tasks, the pull requests to review.
- **Where did I stop?** Projects, terminals and layout come back as you left them.

NEXORA does not replace your IDE. Its editor is enough for a quick change; for everything else, it opens yours in the right place.

## What it can do

### Find all your projects

NEXORA scans your drives, read-only, and lists your repositories: language, branch, Git status, GitHub link. You can limit the search to some folders.

![The list of projects](./docs/screenshots/projects-en.png)

### Work with Git and GitHub

- **Git**: coloured diff, commit, push and pull, branches, stashes, history as a graph, conflict resolution. Merge, rebase and reset show what they will change before they do it.
- **GitHub**: pull requests and reviews, issues, Actions with their logs, releases, repository administration.

### Keep your terminals at hand

PowerShell, Command Prompt, Git Bash and WSL, in tabs or side by side, opened in the right folder. Saved commands run in one click, once you agree.

![A terminal in a project](./docs/screenshots/terminals-en.png)

### Edit a file without changing windows

Syntax highlighting, multiple cursors, two panes and a Git gutter. With a language server installed, you also get completion, errors and renaming.

![The editor](./docs/screenshots/files-en.png)

### Keep track of your work

See your tasks as a list, a Kanban board or a calendar. Write your notes in Markdown. Link either to a project or a commit.

![The tasks](./docs/screenshots/tasks-en.png)

### And also

| | |
|---|---|
| **`Ctrl+K` palette** | Projects, files, commands, tasks, notes and commits, from the keyboard |
| **Workspaces** | A set of projects and terminals for each context: work, personal, client |
| **Snippets** | Your pieces of code, with variables |
| **Environments** | The versions of Node, Python, Rust, Go or Java you have, and those the project expects |
| **Optional modules** | Docker, Kubernetes, databases, GitLab and Bitbucket |
| **HTTP requests** | An API client for each project, with OpenAPI import |
| **Extensions** | A signed catalogue, or [your own](https://nexora.abdelrahimriche.com/developers/) |
| **Synchronization** | Between your computers or within a team, through an encrypted folder |
| **Appearance** | Dark or light theme, accent colour, English and French |

## Your data stays with you

- **No telemetry**, and no account to create. Connecting to GitHub is optional.
- **Everything is local**: an SQLite database on your computer, backed up every day.
- **Your credentials are in the Windows vault**, never in the database or the logs.
- **Nothing runs behind your back**: a saved command or an extension asks for your agreement first.
- **Updates are signed**: a tampered update is refused.

The details are on the [Privacy](./docs/user/en/privacy.md) page of the guide.

## Install

1. Download NEXORA from **[nexora.abdelrahimriche.com](https://nexora.abdelrahimriche.com)**.
2. Install [Git for Windows](https://git-scm.com/download/win) if you do not have it.
3. Open NEXORA: it starts looking for your projects by itself.

You need Windows 10 (version 1809 or later) or Windows 11, 64-bit.

> [!NOTE]
> NEXORA is a **pre-release**, tested mostly on Windows 11. The installer is not signed yet, so Windows may show a warning. A Microsoft Store version is in preparation; Linux and macOS will come later.

## Under the hood

NEXORA is written in **Rust**. Its interface is drawn by the graphics card with [GPUI](https://www.gpui.rs), with no embedded browser.

| Part | Technology |
|---|---|
| Interface | GPUI |
| Data | SQLite |
| Git | The Git installed on your computer |
| Terminals | ConPTY and `alacritty_terminal` |
| Syntax highlighting | `tree-sitter` |
| Extensions | WebAssembly, isolated, with permissions |
| Translations | Fluent |

Each domain has its own crate in [`crates/`](./crates). The architecture and every command are described in [Documentation.md](./Documentation.md) (in French).

### Build

You need [Rust](https://rustup.rs), the Visual Studio Build Tools (C++ and Windows SDK) and Git 2.40 or later.

```powershell
git clone https://github.com/AbdelRMB/NEXORA.git
cd NEXORA
cargo xtask doctor    # checks the tools
cargo xtask dev       # starts the development version
cargo xtask build     # creates target/release/nexora.exe
```

Before you propose a change: `cargo xtask lint` and `cargo xtask test`.

## Take part

- **A bug or an idea?** [Open an issue](https://github.com/AbdelRMB/NEXORA/issues/new/choose).
- **A change?** Read [CONTRIBUTING.md](./CONTRIBUTING.md) first (in French).
- **A security flaw?** [Report it privately](./SECURITY.md).

## Licence

NEXORA is free for **non-commercial** use, under the [PolyForm Strict 1.0.0](./LICENSE) licence. You can read the code and propose pull requests, but you cannot redistribute the software or publish a modified version. It is therefore not an open source licence as defined by the OSI.

Third-party components and their licences are listed in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).
