package platform

import (
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

var (
	powerKernel32            = windows.NewLazySystemDLL("kernel32.dll")
	procGetSystemPowerStatus = powerKernel32.NewProc("GetSystemPowerStatus")
	procGetTickCount64       = powerKernel32.NewProc("GetTickCount64")
	procGetLastInputInfo     = windows.NewLazySystemDLL("user32.dll").NewProc("GetLastInputInfo")
)

// systemPowerStatus is SYSTEM_POWER_STATUS.
type systemPowerStatus struct {
	acLineStatus        byte
	batteryFlag         byte
	batteryLifePercent  byte
	systemStatusFlag    byte
	batteryLifeTime     uint32
	batteryFullLifeTime uint32
}

// lastInputInfo is LASTINPUTINFO.
type lastInputInfo struct {
	size uint32
	time uint32
}

// CurrentActivity reads the power source and the time since the last
// input of the user (session-wide, any application).
func CurrentActivity() Activity {
	a := Activity{Power: PowerUnknown}
	var ps systemPowerStatus
	if r, _, _ := procGetSystemPowerStatus.Call(uintptr(unsafe.Pointer(&ps))); r != 0 { //nolint:gosec // Win32 call with a local structure
		switch ps.acLineStatus {
		case 0:
			a.Power = PowerBattery
		case 1:
			a.Power = PowerAC
		}
	}
	info := lastInputInfo{size: uint32(unsafe.Sizeof(lastInputInfo{}))}               //nolint:gosec // size of a fixed struct
	if r, _, _ := procGetLastInputInfo.Call(uintptr(unsafe.Pointer(&info))); r != 0 { //nolint:gosec // Win32 call with a local structure
		now, _, _ := procGetTickCount64.Call()
		// The input time is a 32-bit tick count: compare in 32 bits, which
		// also handles the wrap every 49.7 days.
		a.Idle = time.Duration(uint32(now)-info.time) * time.Millisecond //nolint:gosec // 32-bit tick arithmetic on purpose
	}
	return a
}

var procGetSystemTimes = powerKernel32.NewProc("GetSystemTimes")

// systemTimes returns the idle time and the total time of all processors
// (kernel time includes idle time), in 100 ns units.
func systemTimes() (idle, total uint64, ok bool) {
	var idleFT, kernelFT, userFT windows.Filetime
	r, _, _ := procGetSystemTimes.Call(
		uintptr(unsafe.Pointer(&idleFT)), uintptr(unsafe.Pointer(&kernelFT)), uintptr(unsafe.Pointer(&userFT))) //nolint:gosec // Win32 call with local structures
	if r == 0 {
		return 0, 0, false
	}
	toU := func(ft windows.Filetime) uint64 { return uint64(ft.HighDateTime)<<32 | uint64(ft.LowDateTime) }
	return toU(idleFT), toU(kernelFT) + toU(userFT), true
}
