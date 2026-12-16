package platform

import (
	"fmt"
	"runtime"
	"unsafe"

	"golang.org/x/sys/windows"
)

var (
	shell32                        = windows.NewLazySystemDLL("shell32.dll")
	procILCreateFromPathW          = shell32.NewProc("ILCreateFromPathW")
	procILFree                     = shell32.NewProc("ILFree")
	procSHOpenFolderAndSelectItems = shell32.NewProc("SHOpenFolderAndSelectItems")
	ole32                          = windows.NewLazySystemDLL("ole32.dll")
	procCoInitializeEx             = ole32.NewProc("CoInitializeEx")
	procCoUninitialize             = ole32.NewProc("CoUninitialize")
)

const coinitApartmentThreaded = 0x2

// Reveal opens the folder that contains path in the file explorer, with
// path selected. Nothing is opened or run: the item is only shown.
func Reveal(path string) error {
	p, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return fmt.Errorf("reveal: %w", err)
	}
	// The shell needs COM on the calling thread.
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if hr, _, _ := procCoInitializeEx.Call(0, coinitApartmentThreaded); int32(hr) >= 0 { //nolint:gosec // HRESULT
		defer func() { _, _, _ = procCoUninitialize.Call() }()
	}
	pidl, _, _ := procILCreateFromPathW.Call(uintptr(unsafe.Pointer(p))) //nolint:gosec // Win32 call with a string kept alive below
	runtime.KeepAlive(p)
	if pidl == 0 {
		return fmt.Errorf("reveal: cannot resolve %q", path)
	}
	defer func() { _, _, _ = procILFree.Call(pidl) }()
	if hr, _, _ := procSHOpenFolderAndSelectItems.Call(pidl, 0, 0, 0); int32(hr) < 0 { //nolint:gosec // HRESULT
		return fmt.Errorf("reveal: shell error 0x%x", uint32(hr)) //nolint:gosec // HRESULT
	}
	return nil
}
