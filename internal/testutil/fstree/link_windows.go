package fstree

import (
	"encoding/binary"
	"os"
	"unicode/utf16"

	"golang.org/x/sys/windows"
)

// dirLink creates a junction (mount point), which needs no privilege,
// without running mklink.
func dirLink(target, link string) error {
	if err := os.Mkdir(link, 0o750); err != nil {
		return err
	}
	name, err := windows.UTF16PtrFromString(link)
	if err != nil {
		return err
	}
	h, err := windows.CreateFile(name, windows.GENERIC_WRITE, 0, nil, windows.OPEN_EXISTING,
		windows.FILE_FLAG_OPEN_REPARSE_POINT|windows.FILE_FLAG_BACKUP_SEMANTICS, 0)
	if err != nil {
		return err
	}
	defer func() { _ = windows.CloseHandle(h) }()
	buf := mountPointBuffer(`\??\`+target, target)
	var returned uint32
	return windows.DeviceIoControl(h, windows.FSCTL_SET_REPARSE_POINT, &buf[0], uint32(len(buf)), nil, 0, &returned, nil) //nolint:gosec // buffer of a few hundred bytes
}

// mountPointBuffer is a REPARSE_DATA_BUFFER for a mount point: header,
// then the substitute and print names, each followed by a NUL.
func mountPointBuffer(substitute, print string) []byte {
	sub := utf16.Encode([]rune(substitute))
	prn := utf16.Encode([]rune(print))
	subLen, prnLen := len(sub)*2, len(prn)*2
	pathBuffer := subLen + 2 + prnLen + 2
	data := 8 + pathBuffer // four uint16 offsets and lengths, then the names
	buf := make([]byte, 8+data)
	le := binary.LittleEndian
	le.PutUint32(buf[0:], windows.IO_REPARSE_TAG_MOUNT_POINT)
	le.PutUint16(buf[4:], uint16(data))      //nolint:gosec // bounded by the path length
	le.PutUint16(buf[8:], 0)                 // substitute name offset
	le.PutUint16(buf[10:], uint16(subLen))   //nolint:gosec // bounded by the path length
	le.PutUint16(buf[12:], uint16(subLen+2)) //nolint:gosec // print name offset
	le.PutUint16(buf[14:], uint16(prnLen))   //nolint:gosec // bounded by the path length
	for i, c := range sub {
		le.PutUint16(buf[16+i*2:], c)
	}
	for i, c := range prn {
		le.PutUint16(buf[16+subLen+2+i*2:], c)
	}
	return buf
}

// deny replaces the access list of the folder by an empty, protected one:
// nobody can list it. The owner keeps the right to change the access list,
// which restore uses.
func deny(path string) (func() error, error) {
	// "D:P": a protected access list without any entry (not a null one,
	// which would allow everything).
	if err := setDACL(path, "D:P", windows.PROTECTED_DACL_SECURITY_INFORMATION); err != nil {
		return nil, err
	}
	// Inherit again the access list of the temporary folder.
	return func() error { return setDACL(path, "D:", windows.UNPROTECTED_DACL_SECURITY_INFORMATION) }, nil
}

func setDACL(path, sddl string, flag windows.SECURITY_INFORMATION) error {
	sd, err := windows.SecurityDescriptorFromString(sddl)
	if err != nil {
		return err
	}
	dacl, _, err := sd.DACL()
	if err != nil {
		return err
	}
	return windows.SetNamedSecurityInfo(path, windows.SE_FILE_OBJECT, windows.DACL_SECURITY_INFORMATION|flag, nil, nil, dacl, nil)
}
