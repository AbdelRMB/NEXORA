//! The bytes a key sends to the program of a terminal (xterm sequences).

use gpui::Keystroke;
use nexora_terminal::alacritty_terminal::term::TermMode;

/// Shift+Enter: a new line in what is being typed, without running it. A
/// program with its own editor (bracketed paste: Claude Code, zsh…) takes
/// Alt+Enter; the others get the key itself, as the Windows console
/// describes it (`PSReadLine` adds a line).
#[must_use]
pub fn new_line(mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        b"\x1b\r".to_vec()
    } else {
        // Shift pressed, Enter pressed and released, Shift released:
        // CSI key ; scan code ; character ; down ; modifiers ; repeat _
        b"\x1b[16;42;0;1;16;1_\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_\x1b[16;42;0;0;0;1_".to_vec()
    }
}

/// Notches of the wheel over a cell (from 0), for a program that asked for
/// the mouse; `None` when it did not: the terminal then scrolls its own
/// history.
#[must_use]
pub fn wheel(mode: TermMode, notches: i32, row: usize, col: usize) -> Option<Vec<u8>> {
    if !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    let button: u8 = if notches > 0 { 64 } else { 65 };
    let one = if mode.contains(TermMode::SGR_MOUSE) {
        format!("\x1b[<{button};{};{}M", col + 1, row + 1).into_bytes()
    } else {
        // The older form has one byte per position, and stops at 223.
        let at = |n: usize| u8::try_from(n + 33).unwrap_or(u8::MAX);
        vec![0x1b, b'[', b'M', 32 + button, at(col), at(row)]
    };
    // A few at most: a fast wheel must not flood the program.
    Some(one.repeat(notches.unsigned_abs().min(10) as usize))
}

/// xterm modifier parameter: 1 + shift + 2·alt + 4·ctrl; `None` without
/// modifier.
fn modifier_param(k: &Keystroke) -> Option<u8> {
    let m = &k.modifiers;
    let p = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    (p > 1).then_some(p)
}

/// A cursor or editing key: `final` for `CSI 1;m final`, or `tilde` code
/// for `CSI code;m ~`.
fn special(k: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let letter = |c: char| -> Vec<u8> {
        match modifier_param(k) {
            Some(m) => format!("\x1b[1;{m}{c}").into_bytes(),
            None if app_cursor => format!("\x1bO{c}").into_bytes(),
            None => format!("\x1b[{c}").into_bytes(),
        }
    };
    let tilde = |code: u8| -> Vec<u8> {
        match modifier_param(k) {
            Some(m) => format!("\x1b[{code};{m}~").into_bytes(),
            None => format!("\x1b[{code}~").into_bytes(),
        }
    };
    let function = |c: char| -> Vec<u8> {
        match modifier_param(k) {
            Some(m) => format!("\x1b[1;{m}{c}").into_bytes(),
            None => format!("\x1bO{c}").into_bytes(),
        }
    };
    Some(match k.key.as_str() {
        "up" => letter('A'),
        "down" => letter('B'),
        "right" => letter('C'),
        "left" => letter('D'),
        "home" => letter('H'),
        "end" => letter('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => function('P'),
        "f2" => function('Q'),
        "f3" => function('R'),
        "f4" => function('S'),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => return None,
    })
}

/// Ctrl with a printable key: the C0 control character.
fn control(key: &str) -> Option<u8> {
    let mut chars = key.chars();
    let c = chars.next()?.to_ascii_lowercase();
    if chars.next().is_some() {
        return match key {
            "space" => Some(0),
            _ => None,
        };
    }
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '8' | '?' => Some(0x7f),
        _ => None,
    }
}

/// The bytes of a key press; `None` for keys the terminal does not send
/// (modifiers alone…).
#[must_use]
pub fn bytes(k: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let m = &k.modifiers;
    if m.platform {
        return None;
    }
    let alt = |mut b: Vec<u8>| {
        if m.alt {
            b.insert(0, 0x1b);
        }
        b
    };
    let simple = match k.key.as_str() {
        "enter" => Some(alt(b"\r".to_vec())),
        "backspace" if m.control => Some(alt(vec![0x08])),
        "backspace" => Some(alt(vec![0x7f])),
        "tab" if m.shift => Some(b"\x1b[Z".to_vec()),
        "tab" => Some(b"\t".to_vec()),
        "escape" => Some(alt(vec![0x1b])),
        _ => None,
    };
    if simple.is_some() {
        return simple;
    }
    if let Some(seq) = special(k, app_cursor) {
        return Some(seq);
    }
    let text = k.key_char.as_ref().filter(|t| !t.is_empty());
    // AltGr arrives as Ctrl+Alt with the composed character: send it as is.
    if m.control
        && m.alt
        && let Some(text) = text.filter(|t| !t.eq_ignore_ascii_case(&k.key))
    {
        return Some(text.as_bytes().to_vec());
    }
    if m.control
        && let Some(c) = control(&k.key)
    {
        return Some(alt(vec![c]));
    }
    let text = text?;
    Some(alt(text.as_bytes().to_vec()))
}

/// Pasted text as the program must receive it: line ends as Enter, and
/// with bracketed paste, wrapped so that the shell does not run it at once
/// (escape characters are removed: the text cannot end the bracket).
#[must_use]
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let normal = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let clean: String = normal.chars().filter(|c| *c != '\x1b').collect();
        let mut out = b"\x1b[200~".to_vec();
        out.extend_from_slice(clean.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normal.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use nexora_terminal::alacritty_terminal::term::TermMode;

    use super::{bytes, new_line, paste, wheel};

    fn key(text: &'static str) -> Keystroke {
        Keystroke::parse(text).unwrap()
    }

    fn typed(text: &'static str, ch: &str) -> Keystroke {
        let mut k = key(text);
        k.key_char = Some(ch.into());
        k
    }

    #[test]
    fn keys_send_xterm_sequences() {
        assert_eq!(bytes(&key("enter"), false).unwrap(), b"\r");
        assert_eq!(bytes(&key("up"), false).unwrap(), b"\x1b[A");
        assert_eq!(bytes(&key("up"), true).unwrap(), b"\x1bOA");
        assert_eq!(bytes(&key("ctrl-left"), false).unwrap(), b"\x1b[1;5D");
        assert_eq!(bytes(&key("shift-delete"), false).unwrap(), b"\x1b[3;2~");
        assert_eq!(bytes(&key("f5"), false).unwrap(), b"\x1b[15~");
        assert_eq!(bytes(&key("ctrl-c"), false).unwrap(), [3]);
        assert_eq!(bytes(&key("ctrl-space"), false).unwrap(), [0]);
        assert_eq!(bytes(&key("shift-tab"), false).unwrap(), b"\x1b[Z");
        assert_eq!(bytes(&typed("a", "a"), false).unwrap(), b"a");
        assert_eq!(bytes(&typed("alt-b", "b"), false).unwrap(), b"\x1bb");
        assert_eq!(bytes(&typed("ctrl-alt-q", "@"), false).unwrap(), b"@");
        assert!(bytes(&key("shift"), false).is_none());
    }

    #[test]
    fn the_wheel_goes_to_the_program_that_asked_for_the_mouse() {
        let sgr = TermMode::MOUSE_MOTION | TermMode::SGR_MOUSE;
        assert_eq!(wheel(TermMode::ALT_SCREEN, 1, 0, 0), None);
        assert_eq!(wheel(sgr, 1, 4, 9).unwrap(), b"\x1b[<64;10;5M");
        assert_eq!(wheel(sgr, -2, 0, 0).unwrap(), b"\x1b[<65;1;1M\x1b[<65;1;1M");
        assert_eq!(
            wheel(TermMode::MOUSE_REPORT_CLICK, 1, 0, 300).unwrap(),
            [0x1b, b'[', b'M', 96, 255, 33]
        );
    }

    #[test]
    fn shift_enter_never_runs_the_line_of_an_editor() {
        assert_eq!(new_line(TermMode::BRACKETED_PASTE), b"\x1b\r");
        assert!(new_line(TermMode::empty()).ends_with(b"_"));
    }

    #[test]
    fn pasted_text_is_bracketed_and_cleaned() {
        assert_eq!(paste("a\r\nb\n", false), b"a\rb\r");
        assert_eq!(paste("x\x1b[201~y", true), b"\x1b[200~x[201~y\x1b[201~");
    }
}
