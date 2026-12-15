//go:build !windows

package platform

// MoveToTrash is only available on Windows for now.
func MoveToTrash(string) error { return ErrTrashUnsupported }
