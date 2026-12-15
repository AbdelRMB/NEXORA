package platform

import (
	"unsafe"

	"golang.org/x/sys/windows"
)

var (
	kernel32                 = windows.NewLazySystemDLL("kernel32.dll")
	getUserDefaultLocaleName = kernel32.NewProc("GetUserDefaultLocaleName")
	user32                   = windows.NewLazySystemDLL("user32.dll")
	messageBoxW              = user32.NewProc("MessageBoxW")
)

const (
	localeNameMaxLength = 85
	mbOK                = 0x0
	mbIconError         = 0x10
	mbSetForeground     = 0x10000
)

// UserLocale returns the user's locale as a BCP 47 tag (e.g. "fr-FR"), or
// "" if it cannot be read.
func UserLocale() string {
	buf := make([]uint16, localeNameMaxLength)
	n, _, _ := getUserDefaultLocaleName.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf))) //nolint:gosec // Win32 call with a local buffer
	if n == 0 {
		return ""
	}
	return windows.UTF16ToString(buf)
}

// ShowFatalError shows a native error dialog. It is used when the
// application cannot start, before any window exists.
func ShowFatalError(title, message string) {
	t, err1 := windows.UTF16PtrFromString(title)
	m, err2 := windows.UTF16PtrFromString(message)
	if err1 != nil || err2 != nil {
		return
	}
	_, _, _ = messageBoxW.Call(0, uintptr(unsafe.Pointer(m)), uintptr(unsafe.Pointer(t)), mbOK|mbIconError|mbSetForeground) //nolint:gosec // Win32 call with UTF-16 strings kept alive by the caller
}
