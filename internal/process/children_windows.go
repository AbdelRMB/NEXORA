package process

import (
	"errors"
	"unsafe"

	"golang.org/x/sys/windows"
)

// snapshot lists the running processes (Toolhelp32).
func snapshot() ([]ProcInfo, error) {
	h, err := windows.CreateToolhelp32Snapshot(windows.TH32CS_SNAPPROCESS, 0)
	if err != nil {
		return nil, err
	}
	defer windows.CloseHandle(h) //nolint:errcheck // read-only snapshot
	var entry windows.ProcessEntry32
	entry.Size = uint32(unsafe.Sizeof(entry))
	var out []ProcInfo
	for err = windows.Process32First(h, &entry); err == nil; err = windows.Process32Next(h, &entry) {
		out = append(out, ProcInfo{
			PID: int(entry.ProcessID), Parent: int(entry.ParentProcessID), Name: windows.UTF16ToString(entry.ExeFile[:]),
		})
	}
	if errors.Is(err, windows.ERROR_NO_MORE_FILES) {
		return out, nil
	}
	return out, err
}
