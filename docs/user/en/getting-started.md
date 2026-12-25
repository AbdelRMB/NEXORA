# Install and start

## What you need

- Windows 10 (version 1809 or later) or Windows 11, 64-bit (x64).
- [Git for Windows](https://git-scm.com), version 2.30 or later, for everything about Git. NEXORA starts without it, and tells you what is missing.

## Install

There are two installers. They hold the same application:

| Installer | Where it installs | Administrator rights |
|---|---|---|
| `nexora-…-x64-user-setup.exe` | Your account only (`%LOCALAPPDATA%\Programs\NEXORA`) | No |
| `nexora-…-x64-setup.exe` | Every account of the computer (`Program Files`) | Yes |

The installer lets you choose a desktop shortcut and the *Links to NEXORA*: a `nexora://` link then opens a project or a page. A link only shows a page; it never runs anything.

### Portable version

The archive `nexora-…-x64-portable.zip` needs no installation: extract it, on a USB stick for instance, and start `nexora.exe`. Your data stays in the folder `nexora-data`, beside the program. Your connections stay in the vault of each computer: you connect again elsewhere. This version does not update itself: replace `nexora.exe` with the new one.

### If Windows warns you

Windows SmartScreen warns about applications it does not know yet: *Windows protected your PC*. Only go on if you downloaded the installer from the official address of the project: select *More info*, then *Run anyway*.

## First start

1. NEXORA searches the fixed drives of the computer for repositories linked to GitHub. The search only reads: it never opens, changes or sends your files. Limit it to chosen folders in *Settings › Projects*.
2. The projects found appear in *Projects* as the search goes on. You can already work.
3. Connect your GitHub account in *Settings › GitHub* if you want its features. This is optional.

## Updates

NEXORA looks for updates 30 seconds after it starts, then once a day, and downloads them in the background. *Settings › Updates* shows what is new; *Install and restart* backs up your data, installs, and opens NEXORA again. Each update is signed: one that was tampered with is refused. The *Beta* channel gives earlier, less tested versions.

## Uninstall

Remove NEXORA from the *Installed apps* page of Windows. The uninstaller keeps your data unless you check *Also delete my data*. This box deletes the list of projects, tasks, notes, snippets, settings, backups and connections, for good. The folders of your projects are never deleted.
