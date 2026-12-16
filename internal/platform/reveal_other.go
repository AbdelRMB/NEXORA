//go:build !windows

package platform

// Reveal is only available on Windows for now.
func Reveal(string) error { return ErrRevealUnsupported }
