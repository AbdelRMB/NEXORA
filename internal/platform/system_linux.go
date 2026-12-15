package platform

import (
	"bufio"
	"bytes"
	"fmt"
	"os"
	"runtime"
	"strings"

	"golang.org/x/sys/unix"
)

func osVersion() (string, int) {
	var u unix.Utsname
	if err := unix.Uname(&u); err != nil {
		return "", 0
	}
	return unix.ByteSliceToString(u.Release[:]), 0
}

// Pseudo filesystems that never contain projects.
var ignoredFS = map[string]bool{
	"proc": true, "sysfs": true, "devtmpfs": true, "devpts": true, "cgroup": true, "cgroup2": true,
	"securityfs": true, "pstore": true, "debugfs": true, "tracefs": true, "configfs": true,
	"fusectl": true, "mqueue": true, "hugetlbfs": true, "bpf": true, "autofs": true, "binfmt_misc": true,
	"overlay": true, "squashfs": true, "nsfs": true, "efivarfs": true, "rpc_pipefs": true,
}

// Volumes lists the mounted filesystems from /proc/mounts.
func Volumes() ([]Volume, error) {
	data, err := os.ReadFile("/proc/mounts")
	if err != nil {
		return nil, fmt.Errorf("read mounts: %w", err)
	}
	return parseMounts(data), nil
}

func parseMounts(data []byte) []Volume {
	var volumes []Volume
	seen := map[string]bool{}
	scanner := bufio.NewScanner(bytes.NewReader(data))
	for scanner.Scan() {
		fields := strings.Fields(scanner.Text())
		if len(fields) < 3 || ignoredFS[fields[2]] {
			continue
		}
		root := unescapeMount(fields[1])
		if seen[root] {
			continue
		}
		seen[root] = true
		v := Volume{Root: root, Kind: volumeKind(fields[2]), FileSystem: fields[2]}
		fillSpace(&v)
		volumes = append(volumes, v)
	}
	return volumes
}

// unescapeMount decodes the octal escapes of /proc/mounts (\040 = space).
func unescapeMount(s string) string {
	r := strings.NewReplacer(`\040`, " ", `\011`, "\t", `\012`, "\n", `\134`, `\`)
	return r.Replace(s)
}

const (
	ioprioClassIdle = 3
	ioprioClassBE   = 2
	ioprioWhoThread = 1
	ioprioShift     = 13
)

// RunInBackground runs fn on a dedicated OS thread with the lowest CPU
// priority and the idle I/O class.
func RunInBackground(fn func()) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	tid := unix.Gettid()
	if prev, err := unix.Getpriority(unix.PRIO_PROCESS, tid); err == nil {
		if unix.Setpriority(unix.PRIO_PROCESS, tid, 19) == nil {
			// Getpriority returns 20 - nice on Linux.
			defer unix.Setpriority(unix.PRIO_PROCESS, tid, 20-prev) //nolint:errcheck // best effort
		}
	}
	if _, _, errno := unix.Syscall(unix.SYS_IOPRIO_SET, ioprioWhoThread, uintptr(tid), ioprioClassIdle<<ioprioShift); errno == 0 {
		defer unix.Syscall(unix.SYS_IOPRIO_SET, ioprioWhoThread, uintptr(tid), ioprioClassBE<<ioprioShift|4) //nolint:errcheck // best effort
	}
	fn()
}
