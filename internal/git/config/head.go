package config

import (
	"strings"
)

// Head is the parsed content of a HEAD file.
type Head struct {
	Branch   string // short branch name, empty when detached
	Ref      string // full symbolic ref ("refs/heads/main"), empty when detached
	Commit   string // commit ID when detached
	Detached bool
}

// ParseHead parses the content of HEAD: "ref: refs/heads/<branch>" or a
// commit ID (SHA-1 or SHA-256). ok is false for anything else.
func ParseHead(data []byte) (Head, bool) {
	s := strings.TrimSpace(string(data))
	if ref, found := strings.CutPrefix(s, "ref:"); found {
		ref = strings.TrimSpace(ref)
		if ref == "" || strings.ContainsAny(ref, " \t\n\x00") {
			return Head{}, false
		}
		branch, _ := strings.CutPrefix(ref, "refs/heads/")
		if branch == ref {
			branch = "" // HEAD pointing outside refs/heads (rare)
		}
		return Head{Branch: branch, Ref: ref}, true
	}
	if IsObjectID(s) {
		return Head{Commit: strings.ToLower(s), Detached: true}, true
	}
	return Head{}, false
}

// IsObjectID reports whether s is a full SHA-1 (40) or SHA-256 (64) object ID.
func IsObjectID(s string) bool {
	if len(s) != 40 && len(s) != 64 {
		return false
	}
	for _, r := range s {
		isHex := r >= '0' && r <= '9' || r >= 'a' && r <= 'f' || r >= 'A' && r <= 'F'
		if !isHex {
			return false
		}
	}
	return true
}

// ParseGitFile parses a ".git" file ("gitdir: <path>") written in worktrees
// and submodules. The path may be relative to the folder of the file.
func ParseGitFile(data []byte) (string, bool) {
	s := strings.TrimSpace(string(data))
	dir, found := strings.CutPrefix(s, "gitdir:")
	dir = strings.TrimSpace(dir)
	if !found || dir == "" || strings.ContainsAny(dir, "\n\x00") {
		return "", false
	}
	return dir, true
}
