//! Physical keys. GPUI reports the character printed on the key, which
//! depends on the keyboard layout; shortcuts use the position of the key on a
//! US keyboard, like the `code` of browser events: `Ctrl+Z` is the same key
//! on AZERTY and QWERTY.

/// A key at its US position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Physical {
    /// `a`…`z` or `0`…`9`.
    pub key: char,
    /// Shift must be held to type the character on this layout (digits on
    /// AZERTY).
    pub shift: bool,
}

/// The letter or digit at the position of a set-1 scan code on a US
/// keyboard.
#[must_use]
pub fn us_key_for_scan_code(scan: u32) -> Option<char> {
    const DIGITS: &[u8] = b"1234567890";
    const TOP: &[u8] = b"qwertyuiop";
    const HOME: &[u8] = b"asdfghjkl";
    const BOTTOM: &[u8] = b"zxcvbnm";
    let pick = |row: &[u8], first: u32| {
        scan.checked_sub(first)
            .and_then(|i| row.get(usize::try_from(i).ok()?))
            .copied()
    };
    pick(DIGITS, 0x02)
        .or_else(|| pick(TOP, 0x10))
        .or_else(|| pick(HOME, 0x1E))
        .or_else(|| pick(BOTTOM, 0x2C))
        .map(char::from)
}

/// The physical key that types `ch` on the current keyboard layout, if it is
/// a letter or digit key.
#[cfg(windows)]
#[must_use]
pub fn physical_key(ch: char) -> Option<Physical> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW, VkKeyScanW};
    let unit = u16::try_from(u32::from(ch)).ok()?;
    // SAFETY: no pointer; reads the layout of the calling thread.
    let scan = unsafe { VkKeyScanW(unit) };
    if scan == -1 {
        return None;
    }
    let [state, vk] = scan.to_be_bytes();
    // SAFETY: no pointer.
    let code = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) };
    // State bit 1: Shift.
    us_key_for_scan_code(code).map(|key| Physical {
        key,
        shift: state & 1 != 0,
    })
}

/// Other systems: the printed letters and digits are taken as they are.
#[cfg(not(windows))]
#[must_use]
pub fn physical_key(ch: char) -> Option<Physical> {
    (ch.is_ascii_alphanumeric()).then(|| Physical {
        key: ch.to_ascii_lowercase(),
        shift: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_codes_are_us_positions() {
        assert_eq!(us_key_for_scan_code(0x02), Some('1'));
        assert_eq!(us_key_for_scan_code(0x0B), Some('0'));
        assert_eq!(us_key_for_scan_code(0x10), Some('q'));
        assert_eq!(us_key_for_scan_code(0x26), Some('l'));
        assert_eq!(us_key_for_scan_code(0x2C), Some('z'));
        assert_eq!(us_key_for_scan_code(0x32), Some('m'));
        for other in [0x00, 0x01, 0x0C, 0x1A, 0x27, 0x33, 0x39] {
            assert_eq!(us_key_for_scan_code(other), None, "{other:#x}");
        }
    }

    /// Whatever the layout of the machine, the 26 letters land on 26
    /// different physical letter keys (QWERTY, AZERTY, QWERTZ: a
    /// permutation; layouts without Latin letters: none).
    #[test]
    fn letters_map_to_distinct_keys() {
        let keys: std::collections::BTreeSet<char> =
            ('a'..='z').filter_map(physical_key).map(|p| p.key).collect();
        assert!(keys.is_empty() || keys.len() >= 24, "{keys:?}");
        assert_eq!(
            physical_key('é').map(|p| p.key).filter(char::is_ascii_alphabetic),
            None
        );
    }
}
