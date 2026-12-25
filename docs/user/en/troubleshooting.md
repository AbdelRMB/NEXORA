# Troubleshooting and questions

## A project is missing from the list

- It needs a GitHub remote to be found on its own. Otherwise, use *Add a folder*.
- *Settings › Projects › Would this folder be skipped?* tells whether an exclusion applies.
- Network and removable drives are not searched by default.
- You may have removed it from NEXORA: *Settings › Projects › Hidden projects*.

## Git was not found

Install [Git for Windows](https://git-scm.com), then restart NEXORA.

## Push or pull fails with an authentication error

Git uses its own credentials, not the GitHub connection of NEXORA. Run `git fetch` in a terminal: Git Credential Manager opens the browser if needed. With SSH, check that your key is in the SSH agent.

## “Git refuses this repository because the folder belongs to another user”

This is a protection of Git. If you trust the folder, run `git config --global --add safe.directory <folder>` in a terminal.

## The application does not start

If the database is damaged or was made by a newer version, a message says so. Install the latest version. The daily backups are in `%APPDATA%\NEXORA\backups`.

## Restore a backup

*Settings › Storage › Backups* lists them. Restoring replaces the current data, after a backup of it, and restarts NEXORA.

## Report a problem

*Settings › Advanced › Diagnostic file* writes a text file: versions, changed settings and the end of the log, with secrets and the name of your folder hidden. Nothing is sent. Read it, then attach it to your issue on GitHub if you agree with what it holds.

## Questions

**Does NEXORA change my files when it searches for projects?** No. It only reads the names of the folders and a few small files.

**Can I use it at work?** The licence allows noncommercial use. Any other use needs a written agreement of the owner; see the [licence](../../../LICENSE).

**Does it work with GitLab or Bitbucket?** Git works with any remote for a project you added. The *GitLab and Bitbucket* extension also shows their merge requests, issues and pipelines, without changing anything. The other online features exist for GitHub only.

**Does it run on Linux or macOS?** Not yet.
