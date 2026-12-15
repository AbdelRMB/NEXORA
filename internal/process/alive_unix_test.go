//go:build !windows

package process

import "syscall"

func processAlive(pid int) bool {
	// Reap the child if it became a zombie of the init process: a zombie
	// still answers signal 0, so also check /proc state on Linux.
	if err := syscall.Kill(pid, 0); err != nil {
		return false
	}
	return !isZombie(pid)
}
