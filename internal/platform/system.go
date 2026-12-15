package platform

import (
	"errors"
	"io/fs"
	"runtime"

	"github.com/AbdelRMB/NEXORA/internal/core"
)

// MinConPTYBuild is the first Windows build with the pseudo console API
// (Windows 10 1809) needed by the terminal.
const MinConPTYBuild = 17763

// OSInfo describes the running operating system.
type OSInfo struct {
	OS      string // runtime.GOOS
	Arch    string // runtime.GOARCH
	Version string // e.g. "10.0" on Windows, kernel release on Linux
	Build   int    // Windows build number, 0 elsewhere
}

// SupportsConPTY reports whether the Windows pseudo console is available.
// It is always true on other systems, which use a Unix PTY.
func (i OSInfo) SupportsConPTY() bool {
	return i.OS != "windows" || i.Build >= MinConPTYBuild
}

// CurrentOS returns information about the running system.
func CurrentOS() OSInfo {
	info := OSInfo{OS: runtime.GOOS, Arch: runtime.GOARCH}
	info.Version, info.Build = osVersion()
	return info
}

// VolumeKind is the type of a storage volume.
type VolumeKind string

// Volume kinds. Only fixed volumes are scanned by default.
const (
	VolumeFixed     VolumeKind = "fixed"
	VolumeRemovable VolumeKind = "removable"
	VolumeNetwork   VolumeKind = "network"
	VolumeRAM       VolumeKind = "ram"
	VolumeOptical   VolumeKind = "optical"
	VolumeUnknown   VolumeKind = "unknown"
)

// Volume is a mounted storage volume.
type Volume struct {
	Root       string // "C:\" on Windows, the mount point elsewhere
	Kind       VolumeKind
	FileSystem string
	Label      string
	Serial     uint32 // Windows volume serial number, 0 elsewhere
	Total      uint64 // bytes
	Free       uint64 // bytes available to the user
	Ready      bool   // false for an empty card reader or optical drive
}

// FileAttributes are the file flags read without opening the file (which
// would download a cloud placeholder).
type FileAttributes struct {
	Hidden             bool
	System             bool
	ReparsePoint       bool // symlink, junction, cloud placeholder…
	Offline            bool
	RecallOnOpen       bool // opening the file downloads it (OneDrive, …)
	RecallOnDataAccess bool // reading the file downloads it
}

// IsPlaceholder reports whether reading the file content could trigger a
// download from a cloud provider.
func (a FileAttributes) IsPlaceholder() bool {
	return a.Offline || a.RecallOnOpen || a.RecallOnDataAccess
}

// FileID uniquely identifies a file or folder on this machine (volume and
// file index, or device and inode). Two paths with the same FileID are the
// same object: it is used to detect link loops.
type FileID struct {
	Volume uint64
	Index  uint64
}

func pathError(err error, path string) error {
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return core.E(core.CodePathNotFound, err, "path", path)
	case errors.Is(err, fs.ErrPermission):
		return core.E(core.CodePathAccessDenied, err, "path", path)
	default:
		return core.E(core.CodeInternal, err)
	}
}
