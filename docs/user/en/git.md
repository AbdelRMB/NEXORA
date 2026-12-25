# Git

NEXORA uses the Git installed on your computer, with your configuration, your hooks and your credentials (Git Credential Manager or SSH agent).

## Commit

1. Open the *Git* tab of a project. The files changed are on the left; select one to see its differences.
2. Stage a file with its box, or only some of its lines from the differences.
3. Write a title, then select the commit button. *Amend the last commit* changes it instead of adding one. The draft of the message is kept until you commit.

NEXORA warns you about a file that is very large or that looks like it holds credentials, and about a commit on a protected branch. With your own Gemini key (*Settings › Git*), the ✨ button writes the message from the staged changes, which are then sent to Google. Nothing is sent without that button. In the history, the ✨ button of a commit sums it up; it first shows what will be sent.

The view follows the repository: a commit or a push made in a terminal, or in another program, shows at once.

## Fetch, pull and push

The three buttons are at the top of the tab. A pull that would need a merge tells you so first. *Projects › Git* shows every repository, and fetches several at once.

## Branches and history

- `Ctrl+Shift+B` opens the branches: create, switch, rename, delete, compare, merge, rebase.
- A merge, a rebase or a reset shows what it will do before it starts: commits, files and conflicts expected.
- The history can be searched, shows the graph of the branches (all or those you choose; a commit you select brings out the lines related to it), and offers cherry-pick, revert, tags and reset on each commit.
- *Worktrees and submodules* opens a branch in another folder, without leaving yours, and downloads the repositories this one needs.
- Stashes keep your changes aside; *Discard* keeps a copy, so that you can get back a change discarded by mistake.

## Conflicts

When a merge or a rebase stops, the files in conflict come first. For each one, keep your version, the other one, or both, or edit the result. Then go on with the operation, or abort it to return to where you were.

## Repositories you do not trust

The configuration of a repository can name programs that Git runs. NEXORA turns them off when it only reads a repository or fetches in the background. The commands you ask for (commit, checkout, merge…) run the hooks of the repository, as in a terminal: look at a repository from someone you do not know before you use them.
