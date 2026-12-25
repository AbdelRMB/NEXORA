# Files and code editor

## The tree

The *Files* tab shows the folders of the project, with the Git state of each file. Create, rename, move, copy or delete from the right-click menu. A deleted file goes to the Recycle Bin. `Ctrl+P` goes to a file by its name.

## The editor

A text file opens in the editor. An image or a Markdown file has a preview.

- Several cursors (`Alt+click`, `Ctrl+D`), find and replace, foldable blocks, two panes side by side.
- The margin shows the lines changed since the last commit, and who changed a line.
- `.editorconfig` is followed. *Settings › General* chooses the size of the text, the line wrapping and the automatic saving.
- A file changed by another program is read again; if you had changed it too, NEXORA asks which version to keep.
- Closing NEXORA with unsaved files asks you first.

## Problems, completion and navigation

If a language server is installed on the computer (rust-analyzer, for instance), NEXORA uses it: problems, completion, documentation, definition, references, renaming and formatting. It installs none itself. `Ctrl+Shift+O` goes to a symbol of the file, `Ctrl+T` to a symbol of the project.

## Limits

A file of more than 20 MB opens read-only, and beyond 200 MB it does not open. Language servers are not used for projects inside WSL.
