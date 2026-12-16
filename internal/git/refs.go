package git

import (
	"strings"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// ValidateRef checks a reference or branch name with the rules of
// "git check-ref-format", without running git, and refuses any value that
// git could read as an option. Every name received from the user goes
// through it before reaching the command line.
func ValidateRef(name string) error {
	if !validRef(name) {
		return core.E(core.CodeGitRefInvalid, nil, "ref", name)
	}
	return nil
}

func validRef(name string) bool {
	if name == "" || name == "@" || len(name) > 1024 {
		return false
	}
	if strings.HasPrefix(name, "-") || strings.HasPrefix(name, "/") || strings.HasSuffix(name, "/") ||
		strings.HasSuffix(name, ".") {
		return false
	}
	if strings.Contains(name, "..") || strings.Contains(name, "//") || strings.Contains(name, "@{") {
		return false
	}
	for _, r := range name {
		if r < 0x20 || r == 0x7f {
			return false
		}
		switch r {
		case ' ', '~', '^', ':', '?', '*', '[', '\\':
			return false
		}
	}
	for component := range strings.SplitSeq(name, "/") {
		if strings.HasPrefix(component, ".") || strings.HasSuffix(component, ".lock") {
			return false
		}
	}
	return true
}
