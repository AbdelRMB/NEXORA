package pathguard

import "strings"

// LongPath returns p in the \\?\ form that lifts the 260-character limit of
// Win32 functions. Use it only for direct system calls: the os package
// already handles long paths. p must be a cleaned absolute path.
func LongPath(p string) string {
	switch {
	case strings.HasPrefix(p, `\\?\`):
		return p
	case strings.HasPrefix(p, `\\`):
		return `\\?\UNC\` + p[2:]
	default:
		return `\\?\` + p
	}
}
