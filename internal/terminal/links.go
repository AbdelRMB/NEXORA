package terminal

import (
	"context"
	"os"
	"path/filepath"
	"strconv"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// opener opens the file paths clicked in a terminal.
type opener struct {
	getenv func(string) string
	isFile func(string) bool
	// launch starts an editor (process.Runner.Launch).
	launch func(process.LaunchCmd) error
	// reveal shows an item in the file explorer (platform.Reveal).
	reveal func(string) error
}

// vscode returns the path of Visual Studio Code (Code.exe), or "". The
// command "code" is a batch file: it is never run, because cmd.exe would
// interpret the path given to it.
func (o opener) vscode() string {
	if !isWindows {
		return ""
	}
	for _, dir := range []string{
		filepath.Join(o.getenv("LOCALAPPDATA"), "Programs", "Microsoft VS Code"),
		filepath.Join(o.getenv("ProgramFiles"), "Microsoft VS Code"),
	} {
		if exe := filepath.Join(dir, "Code.exe"); filepath.IsAbs(exe) && o.isFile(exe) {
			return exe
		}
	}
	return ""
}

// OpenPath opens a path printed in a terminal: a file in Visual Studio
// Code at the given line and column (when it is installed), otherwise the
// item is shown in the file explorer. A relative path is resolved against
// the folder where the terminal started. Nothing is ever run: the path
// must exist, and is never passed to a shell.
func (m *Manager) OpenPath(_ context.Context, id core.ID, path string, line, column int) error {
	s, err := m.Get(id)
	if err != nil {
		return err
	}
	if path == "" || len(path) > 32767 {
		return core.E(core.CodeInvalidArgument, nil, "field", "path")
	}
	if !filepath.IsAbs(path) {
		path = filepath.Join(s.Dir, path)
	}
	clean, err := pathguard.Clean(path)
	if err != nil {
		return err
	}
	info, err := os.Stat(clean)
	if err != nil {
		return core.E(core.CodePathNotFound, err, "path", clean)
	}
	if !info.IsDir() {
		if code := m.opener.vscode(); code != "" {
			target := clean
			if line > 0 {
				target += ":" + strconv.Itoa(line)
				if column > 0 {
					target += ":" + strconv.Itoa(column)
				}
			}
			// The cleaned path is absolute: it never starts with "-" and
			// cannot be read as an option.
			return m.opener.launch(process.LaunchCmd{Program: code, Args: []string{"--goto", target}})
		}
	}
	if err := m.opener.reveal(clean); err != nil {
		return core.E(core.CodeUnsupportedPlatform, err)
	}
	return nil
}
