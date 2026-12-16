package terminal

import (
	"context"
	"os"
	"path/filepath"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/editors"
	"github.com/AbdelRMB/NEXORA/internal/process"
)

// opener opens the file paths clicked in a terminal.
type opener struct {
	// editor returns the editor chosen in the settings; ok is false when
	// none is installed.
	editor func() (editors.Editor, bool)
	// launch starts an editor (process.Runner.Launch).
	launch func(process.LaunchCmd) error
	// reveal shows an item in the file explorer (platform.Reveal).
	reveal func(string) error
}

// SetEditor gives the editor used to open the files clicked in terminals.
func (m *Manager) SetEditor(editor func() (editors.Editor, bool)) {
	m.opener.editor = editor
}

// OpenPath opens a path printed in a terminal: a file in the editor of
// the settings at the given line and column (when one is installed),
// otherwise the item is shown in the file explorer. A relative path is resolved against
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
	if !info.IsDir() && m.opener.editor != nil {
		if e, ok := m.opener.editor(); ok {
			return editors.Open(m.opener.launch, e, editors.Target{Folder: s.Dir, File: clean, Line: line, Column: column})
		}
	}
	if err := m.opener.reveal(clean); err != nil {
		return core.E(core.CodeUnsupportedPlatform, err)
	}
	return nil
}
