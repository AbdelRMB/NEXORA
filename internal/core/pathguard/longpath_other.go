//go:build !windows

package pathguard

// LongPath returns p unchanged: only Windows needs a special form.
func LongPath(p string) string { return p }
