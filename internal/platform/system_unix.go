//go:build linux || darwin

package platform

import (
	"io/fs"
	"os"

	"golang.org/x/sys/unix"
)

// Attributes reads the attributes of path without following links. Only
// ReparsePoint (symlink) and Hidden (dot file) are meaningful here.
func Attributes(path string) (FileAttributes, error) {
	info, err := os.Lstat(path)
	if err != nil {
		return FileAttributes{}, pathError(err, path)
	}
	name := info.Name()
	return FileAttributes{
		Hidden:       len(name) > 1 && name[0] == '.',
		ReparsePoint: info.Mode()&os.ModeSymlink != 0,
	}, nil
}

// IdentifyFile returns the device and inode of path, following links.
func IdentifyFile(path string) (FileID, error) {
	var st unix.Stat_t
	if err := unix.Stat(path, &st); err != nil {
		return FileID{}, pathError(&os.PathError{Op: "stat", Path: path, Err: err}, path)
	}
	return FileID{Volume: uint64(st.Dev), Index: st.Ino}, nil //nolint:gosec,unconvert // Dev is int32 on darwin
}

func volumeKind(fsType string) VolumeKind {
	switch fsType {
	case "nfs", "nfs4", "cifs", "smb", "smbfs", "smb3", "afpfs", "webdav", "sshfs", "fuse.sshfs", "9p":
		return VolumeNetwork
	case "tmpfs", "ramfs":
		return VolumeRAM
	case "iso9660", "udf", "cd9660":
		return VolumeOptical
	case "vfat", "exfat", "msdos":
		return VolumeRemovable
	default:
		return VolumeFixed
	}
}

func fillSpace(v *Volume) {
	var st unix.Statfs_t
	if err := unix.Statfs(v.Root, &st); err != nil {
		return
	}
	v.Ready = true
	v.Total = st.Blocks * uint64(st.Bsize) //nolint:gosec,unconvert // block size is positive
	v.Free = st.Bavail * uint64(st.Bsize)  //nolint:gosec,unconvert // block size is positive
}

// EntryAttributes returns the attributes of a directory entry without any
// system call. Unix has no cloud placeholder flags.
func EntryAttributes(e fs.DirEntry) FileAttributes {
	name := e.Name()
	return FileAttributes{
		Hidden:       len(name) > 1 && name[0] == '.',
		ReparsePoint: e.Type()&fs.ModeSymlink != 0,
	}
}

// IsSSD reports whether the volume mounted at root is a solid-state drive.
// known is false when it cannot be determined.
func IsSSD(string) (ssd, known bool) { return false, false }
