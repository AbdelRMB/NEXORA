//! The logs of a container, as text.

/// The text of the logs: without a terminal, each piece comes after eight
/// bytes that say which output it is from and its length.
pub(crate) fn text(bytes: &[u8]) -> String {
    let joined = pieces(bytes).unwrap_or_else(|| bytes.to_vec());
    plain(&String::from_utf8_lossy(&joined))
}

fn pieces(mut bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    while !bytes.is_empty() {
        let (&head, rest) = bytes.split_first_chunk::<8>()?;
        if head[0] > 2 || head[1..4] != [0, 0, 0] {
            return None;
        }
        let length = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        // The last piece may be cut.
        let length = length.min(rest.len());
        out.extend_from_slice(&rest[..length]);
        bytes = &rest[length..];
    }
    Some(out)
}

/// Without the colours and the moves of a terminal.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                Some(']') => while chars.next().is_some_and(|c| c != '\u{7}' && c != '\u{1b}') {},
                _ => {}
            },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(output: u8, text: &str) -> Vec<u8> {
        let mut out = vec![output, 0, 0, 0];
        out.extend(u32::try_from(text.len()).unwrap().to_be_bytes());
        out.extend(text.as_bytes());
        out
    }

    #[test]
    fn both_outputs_are_joined() {
        let bytes = [piece(1, "one\n"), piece(2, "two\n")].concat();
        assert_eq!(text(&bytes), "one\ntwo\n");
        assert_eq!(text(&bytes[..bytes.len() - 2]), "one\ntw");
        assert_eq!(text(b"a terminal\r\n"), "a terminal\n");
        assert_eq!(text(b""), "");
    }

    #[test]
    fn colours_and_moves_are_left_out() {
        assert_eq!(
            plain("\u{1b}[1;31mred\u{1b}[0m \u{1b}]0;title\u{7}x\u{8}"),
            "red x"
        );
        assert_eq!(plain("\u{1b}["), "");
    }
}
