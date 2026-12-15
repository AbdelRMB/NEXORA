//go:build !windows

package discovery

import "os"

func makeDirLink(target, link string) error { return os.Symlink(target, link) }
