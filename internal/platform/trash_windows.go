package platform

import (
	"fmt"
	"runtime"
	"unsafe"

	"golang.org/x/sys/windows"
)

var procSHFileOperationW = windows.NewLazySystemDLL("shell32.dll").NewProc("SHFileOperationW")

// shFileOpStruct is SHFILEOPSTRUCTW (natural alignment on 64-bit Windows).
type shFileOpStruct struct {
	hwnd                  uintptr
	wFunc                 uint32
	pFrom                 *uint16
	pTo                   *uint16
	fFlags                uint16
	fAnyOperationsAborted int32
	hNameMappings         uintptr
	lpszProgressTitle     *uint16
}

const (
	foDelete           = 0x0003
	fofSilent          = 0x0004
	fofNoConfirmation  = 0x0010
	fofAllowUndo       = 0x0040
	fofNoErrorUI       = 0x0400
	fofWantNukeWarning = 0x4000
)

// MoveToTrash moves a file or folder to the recycle bin. When the item
// cannot be recycled (too large, network drive), Windows asks the user
// before destroying it; declining returns ErrTrashAborted.
func MoveToTrash(path string) error {
	from, err := windows.UTF16FromString(path)
	if err != nil {
		return fmt.Errorf("move to recycle bin: %w", err)
	}
	from = append(from, 0) // the list ends with two NUL characters
	op := shFileOpStruct{
		wFunc:  foDelete,
		pFrom:  &from[0],
		fFlags: fofAllowUndo | fofNoConfirmation | fofSilent | fofNoErrorUI | fofWantNukeWarning,
	}
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	r, _, _ := procSHFileOperationW.Call(uintptr(unsafe.Pointer(&op))) //nolint:gosec // Win32 call with a local structure kept alive below
	runtime.KeepAlive(from)
	runtime.KeepAlive(&op)
	if op.fAnyOperationsAborted != 0 {
		return ErrTrashAborted
	}
	if r != 0 {
		return fmt.Errorf("move to recycle bin: shell error 0x%x", r)
	}
	return nil
}
