package platform

import "time"

// WaitProcessExit waits until the process pid has ended, at most timeout.
// It reports whether the process is gone (or was never there).
func WaitProcessExit(pid int, timeout time.Duration) bool {
	return waitProcessExit(pid, timeout)
}
