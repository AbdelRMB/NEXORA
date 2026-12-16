package process

import (
	"context"
	"log/slog"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
)

// LaunchCmd is a program started by Launch.
type LaunchCmd struct {
	Program string   // absolute path of an executable
	Args    []string // passed as separate arguments
	Dir     string   // working directory; empty: the current one
}

// Launch starts a program that keeps running on its own, such as an
// editor or the file explorer: it is not waited for, not placed in a Job
// Object (closing NEXORA does not close it) and gets no console.
//
// Program must be the absolute path of an existing executable. Batch files
// (.bat, .cmd) are refused: Windows runs them through cmd.exe, which would
// interpret their arguments.
func (r *Runner) Launch(c LaunchCmd) error {
	if !filepath.IsAbs(c.Program) {
		return core.E(core.CodeInvalidArgument, nil, "field", "program")
	}
	if isWindows && !strings.EqualFold(filepath.Ext(c.Program), ".exe") {
		return core.E(core.CodeInvalidArgument, nil, "field", "program")
	}
	if info, err := os.Stat(c.Program); err != nil || info.IsDir() {
		return core.E(core.CodeProcessNotFound, err, "program", filepath.Base(c.Program))
	}
	dir := c.Dir
	if dir != "" {
		var err error
		if dir, err = pathguard.Clean(dir); err != nil {
			return err
		}
	}
	// A context that is never cancelled: the program outlives the request
	// that started it.
	cmd := exec.CommandContext(context.Background(), c.Program, c.Args...) //nolint:gosec // absolute executable checked above, no shell
	cmd.Dir = dir
	cmd.Env = launchEnv()
	detach(cmd)
	logger := r.logger.With(slog.String("program", filepath.Base(c.Program)), slog.Int("args", len(c.Args)))
	if err := cmd.Start(); err != nil {
		logger.Warn("launch failed", slog.String("error", err.Error()))
		return core.E(core.CodeProcessFailed, err, "program", filepath.Base(c.Program))
	}
	logger.Debug("program launched")
	go func() { _ = cmd.Wait() }() // releases the process handle (reaps it on Unix)
	return nil
}

// launchEnv is the inherited environment without the variables that change
// how a launched program behaves (ELECTRON_RUN_AS_NODE makes VS Code run
// as a plain Node.js).
func launchEnv() []string {
	env := os.Environ()
	out := env[:0]
	for _, kv := range env {
		if !strings.HasPrefix(strings.ToUpper(kv), "ELECTRON_RUN_AS_NODE=") {
			out = append(out, kv)
		}
	}
	return out
}
