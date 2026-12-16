package process

import (
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// PTYCmd describes a program started in a pseudo terminal.
type PTYCmd struct {
	// Program is the absolute path of the executable. It is never looked up
	// in the PATH: the caller resolves it.
	Program string
	// Args are the arguments, without the program name, passed separately
	// (never through a shell command line built from strings).
	Args []string
	// Dir is the absolute working directory.
	Dir string
	// Env is added to the inherited environment and replaces variables of
	// the same name (case-insensitive on Windows).
	Env map[string]string
	// Cols and Rows are the initial size of the terminal.
	Cols, Rows int
}

const isWindows = runtime.GOOS == "windows"

// MaxPTYSize bounds the columns and rows of a pseudo terminal.
const MaxPTYSize = 1000

func validSize(cols, rows int) bool {
	return cols > 0 && rows > 0 && cols <= MaxPTYSize && rows <= MaxPTYSize
}

func (c PTYCmd) validate() error {
	if !filepath.IsAbs(c.Program) || !filepath.IsAbs(c.Dir) {
		return core.E(core.CodeInvalidArgument, nil, "field", "program")
	}
	if !validSize(c.Cols, c.Rows) {
		return core.E(core.CodeInvalidArgument, nil, "field", "size")
	}
	// Lstat: app execution aliases (Microsoft Store) are reparse points that
	// Stat cannot follow but CreateProcess starts.
	if info, err := os.Lstat(c.Program); err != nil || info.IsDir() {
		return core.E(core.CodeProcessNotFound, err, "program", filepath.Base(c.Program))
	}
	return nil
}

// mergeEnv returns the inherited environment with extra applied, sorted as
// Windows expects for an environment block.
func mergeEnv(base []string, extra map[string]string) []string {
	same := func(a, b string) bool { return a == b }
	if isWindows {
		same = strings.EqualFold
	}
	out := make([]string, 0, len(base)+len(extra))
	for _, kv := range base {
		name, _, _ := strings.Cut(kv, "=")
		replaced := false
		for k := range extra {
			if same(name, k) {
				replaced = true
				break
			}
		}
		if !replaced && name != "" {
			out = append(out, kv)
		}
	}
	for k, v := range extra {
		out = append(out, k+"="+v)
	}
	slices.SortFunc(out, func(a, b string) int {
		return strings.Compare(strings.ToUpper(a), strings.ToUpper(b))
	})
	return out
}
