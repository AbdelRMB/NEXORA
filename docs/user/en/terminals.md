# Terminals

`Ctrl+J` shows the terminals at the bottom of the window; the *Terminals* page and the *Terminals* tab of a project show them in full. `Ctrl+Shift+T` opens a new one, in the folder of the current project.

## Shells and profiles

NEXORA finds PowerShell, Windows PowerShell, the Command Prompt, Git Bash and the WSL distributions. *Settings › Terminal* chooses the default one, the font, and the memory kept for the output. A profile keeps a shell, a folder, variables and a command to run at the start.

## Tabs and panes

| Action | Keys |
|---|---|
| New terminal | `Ctrl+Shift+T` |
| Close the terminal | `Ctrl+Shift+W` |
| Next, previous tab | `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Enlarge the pane | `Ctrl+Shift+Enter` |
| Go to another pane | `Alt+arrows` |
| Previous, next command | `Ctrl+Shift+Up`, `Ctrl+Shift+Down` |

The menu of a tab renames it, moves it to its own window, or exports its output as text or as a web page. At the next start, NEXORA offers the terminals back with their output; the programs do not start again on their own.

## Saved commands

Save the commands of a project (build, tests, server…) in its *Terminals* tab, then run them from there or from the palette. NEXORA shows the exact command and asks for your approval the first time, and again if it changes.

## Explain an output

With your Gemini key (*Settings › Git*), the ✨ button of the bar explains the selection or the last command. The text is shown to you, and leaves only if you press *Send*.

## Shell integration (experimental)

Turned on in *Settings › Terminal*, it shows whether each command succeeded, follows the current folder and tells you when a long command ends. It is automatic for PowerShell and Git Bash only.

> [!NOTE]
> Closing a terminal ends the programs it started. NEXORA asks first when one is still running, and always before closing the window with terminals open.
