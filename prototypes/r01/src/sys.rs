//! Windows measures of the prototype: memory, processor time, process age and
//! the refresh rate of the screen.

use std::time::Duration;

use windows::Win32::{
    Foundation::FILETIME,
    Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW},
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
        SystemInformation::GetSystemTimeAsFileTime,
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

/// Private bytes and working set of the process.
pub fn memory() -> (usize, usize) {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    };
    if ok.is_ok() {
        (counters.PrivateUsage, counters.WorkingSetSize)
    } else {
        (0, 0)
    }
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// Processor time used by the process (user + kernel), and its age.
pub fn cpu_and_age() -> (Duration, Duration) {
    let (mut creation, mut exit, mut kernel, mut user) = Default::default();
    if unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .is_err()
    {
        return (Duration::ZERO, Duration::ZERO);
    }
    let now = unsafe { GetSystemTimeAsFileTime() };
    let cpu = Duration::from_nanos((ticks(kernel) + ticks(user)) * 100);
    let age = Duration::from_nanos(ticks(now).saturating_sub(ticks(creation)) * 100);
    (cpu, age)
}

/// Refresh rate of the main screen (Hz).
pub fn refresh_hz() -> f64 {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool()
        && mode.dmDisplayFrequency > 1
    {
        f64::from(mode.dmDisplayFrequency)
    } else {
        60.0
    }
}
