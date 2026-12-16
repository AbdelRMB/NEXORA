package platform

import (
	"time"

	"golang.org/x/sys/windows"
)

func waitProcessExit(pid int, timeout time.Duration) bool {
	if pid <= 0 || pid > 1<<30 {
		return true
	}
	h, err := windows.OpenProcess(windows.SYNCHRONIZE, false, uint32(pid)) //nolint:gosec // bounded above
	if err != nil {
		return true // already gone
	}
	defer func() { _ = windows.CloseHandle(h) }()
	ev, err := windows.WaitForSingleObject(h, uint32(timeout.Milliseconds())) //nolint:gosec // a few seconds
	return err == nil && ev == windows.WAIT_OBJECT_0
}
