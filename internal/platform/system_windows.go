package platform

import (
	"fmt"
	"io/fs"
	"runtime"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

func osVersion() (string, int) {
	v := windows.RtlGetVersion()
	return fmt.Sprintf("%d.%d", v.MajorVersion, v.MinorVersion), int(v.BuildNumber)
}

// Volumes lists the drive letters and their properties.
func Volumes() ([]Volume, error) {
	mask, err := windows.GetLogicalDrives()
	if err != nil {
		return nil, fmt.Errorf("list drives: %w", err)
	}
	var volumes []Volume
	for i := range 26 {
		if mask&(1<<i) == 0 {
			continue
		}
		root := string(rune('A'+i)) + `:\`
		volumes = append(volumes, describeVolume(root))
	}
	return volumes, nil
}

func describeVolume(root string) Volume {
	v := Volume{Root: root, Kind: VolumeUnknown}
	rootPtr, err := windows.UTF16PtrFromString(root)
	if err != nil {
		return v
	}
	switch windows.GetDriveType(rootPtr) {
	case windows.DRIVE_FIXED:
		v.Kind = VolumeFixed
	case windows.DRIVE_REMOVABLE:
		v.Kind = VolumeRemovable
	case windows.DRIVE_REMOTE:
		v.Kind = VolumeNetwork
	case windows.DRIVE_RAMDISK:
		v.Kind = VolumeRAM
	case windows.DRIVE_CDROM:
		v.Kind = VolumeOptical
	}
	label := make([]uint16, windows.MAX_PATH+1)
	fsName := make([]uint16, windows.MAX_PATH+1)
	var serial, maxComponent, flags uint32
	//nolint:gosec // fixed-size buffers of MAX_PATH+1 characters
	if err := windows.GetVolumeInformation(rootPtr, &label[0], uint32(len(label)), &serial, &maxComponent, &flags, &fsName[0], uint32(len(fsName))); err != nil {
		return v // no media
	}
	v.Ready = true
	v.Label = windows.UTF16ToString(label)
	v.FileSystem = windows.UTF16ToString(fsName)
	v.Serial = serial
	var free, total, totalFree uint64
	if err := windows.GetDiskFreeSpaceEx(rootPtr, &free, &total, &totalFree); err == nil {
		v.Free, v.Total = free, total
	}
	return v
}

var setThreadPriority = windows.NewLazySystemDLL("kernel32.dll").NewProc("SetThreadPriority")

const (
	threadModeBackgroundBegin = 0x00010000
	threadModeBackgroundEnd   = 0x00020000
)

// RunInBackground runs fn on a dedicated OS thread whose CPU and I/O
// priority are lowered, so that long scans do not slow down the machine.
func RunInBackground(fn func()) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	thread := windows.CurrentThread()
	if r, _, _ := setThreadPriority.Call(uintptr(thread), threadModeBackgroundBegin); r != 0 {
		defer setThreadPriority.Call(uintptr(thread), threadModeBackgroundEnd) //nolint:errcheck // best effort
	}
	fn()
}

// Attributes reads the attributes of path without opening it.
func Attributes(path string) (FileAttributes, error) {
	p, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return FileAttributes{}, pathError(err, path)
	}
	attrs, err := windows.GetFileAttributes(p)
	if err != nil {
		return FileAttributes{}, pathError(err, path)
	}
	return fromAttributes(attrs), nil
}

// IdentifyFile returns the unique identifier of the file or folder at path,
// following links. It only asks for attribute access, which does not
// download cloud placeholders.
func IdentifyFile(path string) (FileID, error) {
	p, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return FileID{}, pathError(err, path)
	}
	h, err := windows.CreateFile(p, windows.FILE_READ_ATTRIBUTES,
		windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE|windows.FILE_SHARE_DELETE,
		nil, windows.OPEN_EXISTING, windows.FILE_FLAG_BACKUP_SEMANTICS, 0)
	if err != nil {
		return FileID{}, pathError(err, path)
	}
	defer windows.CloseHandle(h) //nolint:errcheck // read-only handle
	var info windows.ByHandleFileInformation
	if err := windows.GetFileInformationByHandle(h, &info); err != nil {
		return FileID{}, pathError(err, path)
	}
	return FileID{
		Volume: uint64(info.VolumeSerialNumber),
		Index:  uint64(info.FileIndexHigh)<<32 | uint64(info.FileIndexLow),
	}, nil
}

// EntryAttributes returns the attributes of a directory entry read by
// os.ReadDir. They come with the directory listing: no system call is made
// and the file is never opened.
func EntryAttributes(e fs.DirEntry) FileAttributes {
	info, err := e.Info()
	if err != nil {
		return FileAttributes{}
	}
	data, ok := info.Sys().(*syscall.Win32FileAttributeData)
	if !ok {
		return FileAttributes{}
	}
	return fromAttributes(data.FileAttributes)
}

func fromAttributes(attrs uint32) FileAttributes {
	return FileAttributes{
		Hidden:             attrs&windows.FILE_ATTRIBUTE_HIDDEN != 0,
		System:             attrs&windows.FILE_ATTRIBUTE_SYSTEM != 0,
		ReparsePoint:       attrs&windows.FILE_ATTRIBUTE_REPARSE_POINT != 0,
		Offline:            attrs&windows.FILE_ATTRIBUTE_OFFLINE != 0,
		RecallOnOpen:       attrs&windows.FILE_ATTRIBUTE_RECALL_ON_OPEN != 0,
		RecallOnDataAccess: attrs&windows.FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0,
	}
}

const (
	ioctlStorageQueryProperty    = 0x002D1400
	storageDeviceSeekPenaltyProp = 7
	propertyStandardQuery        = 0
)

type storagePropertyQuery struct {
	PropertyID uint32
	QueryType  uint32
	Additional [1]byte
}

type seekPenaltyDescriptor struct {
	Version           uint32
	Size              uint32
	IncursSeekPenalty byte
}

// IsSSD reports whether the volume at root ("C:\") is a solid-state drive,
// from the seek penalty reported by the storage driver. The volume is
// opened without any access right, which needs no elevation. known is
// false when the driver does not answer (network, virtual drives).
func IsSSD(root string) (ssd, known bool) {
	if len(root) < 2 || root[1] != ':' {
		return false, false
	}
	p, err := windows.UTF16PtrFromString(`\\.\` + root[:2])
	if err != nil {
		return false, false
	}
	h, err := windows.CreateFile(p, 0, windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE, nil, windows.OPEN_EXISTING, 0, 0)
	if err != nil {
		return false, false
	}
	defer windows.CloseHandle(h) //nolint:errcheck // query-only handle
	query := storagePropertyQuery{PropertyID: storageDeviceSeekPenaltyProp, QueryType: propertyStandardQuery}
	var desc seekPenaltyDescriptor
	var returned uint32
	//nolint:gosec // pointers to local structures of the declared sizes
	err = windows.DeviceIoControl(h, ioctlStorageQueryProperty,
		(*byte)(unsafe.Pointer(&query)), uint32(unsafe.Sizeof(query)),
		(*byte)(unsafe.Pointer(&desc)), uint32(unsafe.Sizeof(desc)), &returned, nil)
	if err != nil || returned < uint32(unsafe.Sizeof(desc)) {
		return false, false
	}
	return desc.IncursSeekPenalty == 0, true
}
