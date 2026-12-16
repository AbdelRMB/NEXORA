//go:build !windows

package fstree

import "os"

func dirLink(target, link string) error { return os.Symlink(target, link) }

// deny removes every permission of the folder.
func deny(path string) (func() error, error) {
	if err := os.Chmod(path, 0); err != nil {
		return nil, err
	}
	return func() error { return os.Chmod(path, 0o750) }, nil //nolint:gosec // test folder
}
