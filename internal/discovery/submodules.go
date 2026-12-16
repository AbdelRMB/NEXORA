package discovery

import (
	"os"
	"path/filepath"
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core/pathguard"
	"github.com/AbdelRMB/NEXORA/internal/git/config"
)

// maxSubmodules bounds the submodules read from one .gitmodules.
const maxSubmodules = 256

// submodules reads the .gitmodules of the repository at dir and returns
// its checked-out submodules (a submodule never initialised has no .git
// and is skipped). Paths leaving the repository are ignored.
func submodules(dir string) []Candidate {
	data, err := readSmall(filepath.Join(dir, ".gitmodules"), config.MaxSize)
	if err != nil {
		return nil
	}
	cfg, err := config.Parse(data)
	if err != nil {
		return nil
	}
	var out []Candidate
	for _, name := range cfg.Subsections("submodule") {
		if len(out) >= maxSubmodules {
			break
		}
		rel, ok := cfg.Get("submodule", name, "path")
		if !ok || rel == "" || filepath.IsAbs(rel) || strings.Contains(filepath.ToSlash(rel), "..") {
			continue
		}
		path := filepath.Join(dir, filepath.FromSlash(rel))
		if clean, err := pathguard.Clean(path); err != nil || !pathguard.Within(dir, clean) {
			continue
		}
		entries, err := os.ReadDir(path)
		if err != nil {
			continue
		}
		for _, e := range entries {
			if e.Name() != ".git" {
				continue
			}
			info, kind, isRepo := detectRepository(path, e)
			if !isRepo {
				continue
			}
			c := Candidate{
				Path: path, Name: filepath.Base(path), Kind: kind, Git: info, LastActivity: lastActivity(info),
				Technologies: technologies(path, entries), Workspace: workspaceOf(path, entries),
			}
			out = append(out, c)
		}
	}
	return out
}
