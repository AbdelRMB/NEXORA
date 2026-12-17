//! Regional settings of the user: language of Windows and local time zone.

/// The locale of the user, such as `fr-FR`; `en-US` if Windows does not say.
#[cfg(windows)]
#[must_use]
pub fn user_locale() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    // LOCALE_NAME_MAX_LENGTH.
    let mut buffer = [0u16; 85];
    // SAFETY: the buffer is valid and writable for its whole length.
    let written = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    let len = usize::try_from(written).unwrap_or(0).saturating_sub(1);
    if len == 0 {
        return "en-US".into();
    }
    String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
}

/// Other systems: the `LANG` variable (`fr_FR.UTF-8`), `en-US` otherwise.
#[cfg(not(windows))]
#[must_use]
pub fn user_locale() -> String {
    std::env::var("LANG")
        .ok()
        .and_then(|l| l.split('.').next().map(|s| s.replace('_', "-")))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "en-US".into())
}

/// Minutes east of UTC of the local time zone, now (summer time included).
#[cfg(windows)]
#[must_use]
pub fn utc_offset_minutes() -> i32 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // TIME_ZONE_ID_DAYLIGHT.
    const DAYLIGHT: u32 = 2;
    let mut info = TIME_ZONE_INFORMATION::default();
    // SAFETY: `info` is a valid, writable structure.
    let id = unsafe { GetTimeZoneInformation(&raw mut info) };
    if id == u32::MAX {
        return 0;
    }
    let extra = if id == DAYLIGHT {
        info.DaylightBias
    } else {
        info.StandardBias
    };
    -(info.Bias + extra)
}

/// Other systems: UTC.
#[cfg(not(windows))]
#[must_use]
pub fn utc_offset_minutes() -> i32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locale_and_the_offset_are_plausible() {
        let locale = user_locale();
        assert!(locale.len() >= 2 && locale.is_ascii(), "{locale}");
        assert!((-14 * 60..=14 * 60).contains(&utc_offset_minutes()));
    }
}
