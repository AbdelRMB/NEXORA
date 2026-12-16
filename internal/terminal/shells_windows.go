//go:build windows

package terminal

import (
	"encoding/binary"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"unicode/utf16"
	"unsafe"

	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

const isWindows = true

// gitInstallPath reads where Git for Windows is installed.
func gitInstallPath() string {
	for _, root := range []registry.Key{registry.LOCAL_MACHINE, registry.CURRENT_USER} {
		k, err := registry.OpenKey(root, `SOFTWARE\GitForWindows`, registry.QUERY_VALUE)
		if err != nil {
			continue
		}
		dir, _, err := k.GetStringValue("InstallPath")
		_ = k.Close()
		if err == nil && dir != "" {
			return dir
		}
	}
	return ""
}

// fileVersion reads the file version of an executable, such as "7.4.6".
// For a Microsoft Store alias, whose target cannot be read, the version
// comes from the package folder of the target.
func fileVersion(path string) string {
	if v := versionResource(path); v != "" {
		return v
	}
	return packageVersion(appExecLinkTarget(path))
}

func versionResource(path string) string {
	size, err := windows.GetFileVersionInfoSize(path, nil)
	if err != nil || size == 0 {
		return ""
	}
	buf := make([]byte, size)
	if err := windows.GetFileVersionInfo(path, 0, size, unsafe.Pointer(&buf[0])); err != nil { //nolint:gosec // documented Win32 buffer
		return ""
	}
	var info *windows.VS_FIXEDFILEINFO
	var length uint32
	//nolint:gosec // documented Win32 buffer and out pointer
	if err := windows.VerQueryValue(unsafe.Pointer(&buf[0]), `\`, unsafe.Pointer(&info), &length); err != nil || info == nil {
		return ""
	}
	return fmt.Sprintf("%d.%d.%d", info.FileVersionMS>>16, info.FileVersionMS&0xffff, info.FileVersionLS>>16)
}

// packageFolder matches the version in the folder of a Store package, such
// as ...\Microsoft.PowerShell_7.4.6.0_x64__8wekyb3d8bbwe\pwsh.exe.
var packageFolder = regexp.MustCompile(`\\[^\\_]+_(\d+\.\d+\.\d+)\.\d+_[^\\]*\\[^\\]+$`)

func packageVersion(target string) string {
	if m := packageFolder.FindStringSubmatch(target); m != nil {
		return m[1]
	}
	return ""
}

const (
	ioReparseTagAppExecLink = 0x8000001B
	fsctlGetReparsePoint    = 0x000900A8
)

// appExecLinkTarget reads the executable that an app execution alias
// starts ("" for other files).
func appExecLinkTarget(path string) string {
	name, err := windows.UTF16PtrFromString(path)
	if err != nil {
		return ""
	}
	h, err := windows.CreateFile(name, 0, windows.FILE_SHARE_READ|windows.FILE_SHARE_WRITE|windows.FILE_SHARE_DELETE, nil,
		windows.OPEN_EXISTING, windows.FILE_FLAG_OPEN_REPARSE_POINT|windows.FILE_FLAG_BACKUP_SEMANTICS, 0)
	if err != nil {
		return ""
	}
	defer windows.CloseHandle(h) //nolint:errcheck // read-only handle
	buf := make([]byte, windows.MAXIMUM_REPARSE_DATA_BUFFER_SIZE)
	var n uint32
	if err := windows.DeviceIoControl(h, fsctlGetReparsePoint, nil, 0, &buf[0], windows.MAXIMUM_REPARSE_DATA_BUFFER_SIZE, &n, nil); err != nil {
		return ""
	}
	return parseAppExecLink(buf[:n])
}

// parseAppExecLink reads the reparse data of an app execution alias: tag
// (4 bytes), data length (2), reserved (2), version (4), then
// NUL-terminated UTF-16 strings: package, application, target...
func parseAppExecLink(data []byte) string {
	if len(data) < 12 || binary.LittleEndian.Uint32(data) != ioReparseTagAppExecLink {
		return ""
	}
	body := data[12:]
	units := make([]uint16, 0, len(body)/2)
	for pair := range slices.Chunk(body[:len(body)&^1], 2) { //nolint:gosec // even length, within body
		units = append(units, binary.LittleEndian.Uint16(pair))
	}
	parts := strings.Split(string(utf16.Decode(units)), "\x00")
	if len(parts) < 3 {
		return ""
	}
	return parts[2]
}

// splitArgs splits a command line the way Windows programs do.
func splitArgs(line string) ([]string, error) {
	if line == "" {
		return nil, nil
	}
	return windows.DecomposeCommandLine(line)
}
