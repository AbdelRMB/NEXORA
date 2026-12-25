# Privacy and security

## What stays on your computer

Everything: the list of projects, tasks, notes, snippets, settings and statistics are in a local database. NEXORA has no account, no server that receives your data and no telemetry.

| What | Where |
|---|---|
| Database, settings, backups | `%APPDATA%\NEXORA` |
| Logs and temporary files | `%LOCALAPPDATA%\NEXORA` |
| GitHub connection, Gemini key, secret variables | Windows Credential Manager |

## What goes on the network

- GitHub, when you use its features or once you are connected.
- The update server, to look for a new version. Turn it off in *Settings › Updates*.
- deps.dev (Google), only if you agreed and press *Check the versions*: the names and versions of the public dependencies of the project.
- Google Gemini, only if you added a key and press ✨: the staged changes to write a message, or a commit or a terminal output shown to you before it is sent.
- The same server, for the catalogue, when you open the *Extensions* page.
- The domains asked for by an extension you installed, if you accepted it.
- GitLab, Bitbucket or the GitLab server of your projects, if you turned this module on.
- The synchronization folder, if you chose one: your data there are encrypted with a key that only your computers or your team have.
- The Kubernetes clusters whose context you choose, through your `kubectl`.
- The databases you added, when you open their page.
- The servers of your HTTP requests, when you press *Send*.
- The remotes of your repositories, by Git: fetch, pull and push.
- What the programs you start in a terminal, and the language servers, do on their own.

## Erase

- *Settings › Privacy* erases the search history, the notifications, the statistics, or every connection and key.
- *Settings › Storage* resets NEXORA.
- The uninstaller can delete everything.

## Links

A `nexora://` link can come from any page or document. It can only show a page of NEXORA: it cannot run a command, change data or open a file.

## Report a vulnerability

Follow the [security policy](../../../SECURITY.md) of the project. Do not open a public issue.
