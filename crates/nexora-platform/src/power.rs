//! What background work depends on: the power source, the time since the
//! last input of the user, and the load of the processors.

use std::time::Duration;

/// Where the computer takes its power from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerSource {
    /// Mains, or a desktop without battery.
    Ac,
    /// Running on battery.
    Battery,
    /// Not known.
    Unknown,
}

/// The state used to plan background work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Activity {
    /// Power source.
    pub power: PowerSource,
    /// Time since the last keyboard or mouse input; zero when unknown.
    pub idle: Duration,
}

impl Activity {
    /// Whether the computer is known to run on battery.
    #[must_use]
    pub fn on_battery(&self) -> bool {
        self.power == PowerSource::Battery
    }
}

/// The power source and the time since the last input of the user
/// (session-wide, any application).
#[cfg(windows)]
#[must_use]
pub fn current_activity() -> Activity {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut activity = Activity {
        power: PowerSource::Unknown,
        idle: Duration::ZERO,
    };
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a local structure written by the call.
    if unsafe { GetSystemPowerStatus(&raw mut status) }.is_ok() {
        activity.power = match status.ACLineStatus {
            0 => PowerSource::Battery,
            1 => PowerSource::Ac,
            _ => PowerSource::Unknown,
        };
    }
    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).unwrap_or(8),
        dwTime: 0,
    };
    // SAFETY: a local structure with its size set, written by the call.
    if unsafe { GetLastInputInfo(&raw mut info) }.as_bool() {
        // SAFETY: no argument.
        let now = unsafe { GetTickCount64() };
        // The input time is a 32-bit tick count: compared in 32 bits, which
        // also handles the wrap every 49.7 days.
        #[allow(
            clippy::cast_possible_truncation,
            reason = "32-bit tick arithmetic on purpose"
        )]
        let elapsed = (now as u32).wrapping_sub(info.dwTime);
        activity.idle = Duration::from_millis(u64::from(elapsed));
    }
    activity
}

/// Unknown outside Windows.
#[cfg(not(windows))]
#[must_use]
pub fn current_activity() -> Activity {
    Activity {
        power: PowerSource::Unknown,
        idle: Duration::ZERO,
    }
}

/// Measures the load of the whole system between two calls of
/// [`CpuSampler::sample`].
#[derive(Debug, Default)]
pub struct CpuSampler {
    idle: u64,
    total: u64,
}

impl CpuSampler {
    /// The share of time the processors were busy since the previous call
    /// (0 to 1); the first call, or an unknown load, returns 0.
    #[allow(clippy::cast_precision_loss, reason = "a ratio")]
    pub fn sample(&mut self) -> f64 {
        let Some((idle, total)) = system_times() else {
            return 0.0;
        };
        let (previous_idle, previous_total) = (self.idle, self.total);
        self.idle = idle;
        self.total = total;
        if previous_total == 0 || total <= previous_total {
            return 0.0;
        }
        let busy = 1.0 - idle.saturating_sub(previous_idle) as f64 / (total - previous_total) as f64;
        busy.clamp(0.0, 1.0)
    }
}

/// The idle time and the total time of all processors (kernel time
/// includes idle time), in 100 ns units.
#[cfg(windows)]
fn system_times() -> Option<(u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;

    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: three local structures written by the call.
    unsafe { GetSystemTimes(Some(&raw mut idle), Some(&raw mut kernel), Some(&raw mut user)) }.ok()?;
    let value = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Some((value(idle), value(kernel) + value(user)))
}

#[cfg(not(windows))]
fn system_times() -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_activity_and_the_load_are_read() {
        let activity = current_activity();
        if cfg!(windows) {
            assert_ne!(activity.power, PowerSource::Unknown);
        }
        let mut cpu = CpuSampler::default();
        assert!(cpu.sample().abs() < f64::EPSILON);
        std::thread::sleep(Duration::from_millis(50));
        let load = cpu.sample();
        assert!((0.0..=1.0).contains(&load));
    }
}
