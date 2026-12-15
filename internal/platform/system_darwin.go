package platform

import (
	"fmt"
	"runtime"

	"golang.org/x/sys/unix"
)

func osVersion() (string, int) {
	release, err := unix.Sysctl("kern.osproductversion")
	if err != nil {
		return "", 0
	}
	return release, 0
}

// Volumes lists the mounted filesystems.
func Volumes() ([]Volume, error) {
	n, err := unix.Getfsstat(nil, unix.MNT_NOWAIT)
	if err != nil {
		return nil, fmt.Errorf("list mounts: %w", err)
	}
	buf := make([]unix.Statfs_t, n)
	if _, err := unix.Getfsstat(buf, unix.MNT_NOWAIT); err != nil {
		return nil, fmt.Errorf("list mounts: %w", err)
	}
	var volumes []Volume
	for _, st := range buf {
		fsType := unix.ByteSliceToString(st.Fstypename[:])
		if fsType == "devfs" || fsType == "autofs" {
			continue
		}
		v := Volume{
			Root:       unix.ByteSliceToString(st.Mntonname[:]),
			Kind:       volumeKind(fsType),
			FileSystem: fsType,
			Ready:      true,
			Total:      st.Blocks * uint64(st.Bsize),
			Free:       st.Bavail * uint64(st.Bsize),
		}
		volumes = append(volumes, v)
	}
	return volumes, nil
}

const (
	prioDarwinThread = 3
	prioDarwinBG     = 0x1000
)

// RunInBackground runs fn on a dedicated OS thread in the background band
// (lower CPU and I/O priority).
func RunInBackground(fn func()) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if unix.Setpriority(prioDarwinThread, 0, prioDarwinBG) == nil {
		defer unix.Setpriority(prioDarwinThread, 0, 0) //nolint:errcheck // best effort
	}
	fn()
}
