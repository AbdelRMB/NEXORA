//! Pseudo-localisation (`en-XA`): the English text accented, 40 % longer and
//! wrapped in `⟦ ⟧`. A visible text without the brackets was not translated;
//! a clipped bracket shows a layout that cannot absorb a longer translation.

fn accent(c: char) -> char {
    match c {
        'a' => 'á',
        'b' => 'ƀ',
        'c' => 'ç',
        'd' => 'ð',
        'e' => 'é',
        'g' => 'ĝ',
        'h' => 'ĥ',
        'i' => 'í',
        'k' => 'ķ',
        'l' => 'ļ',
        'n' => 'ñ',
        'o' => 'ó',
        'r' => 'ŕ',
        's' => 'š',
        't' => 'ţ',
        'u' => 'ú',
        'w' => 'ŵ',
        'y' => 'ý',
        'z' => 'ž',
        'A' => 'Á',
        'C' => 'Ç',
        'D' => 'Ð',
        'E' => 'É',
        'G' => 'Ĝ',
        'I' => 'Í',
        'N' => 'Ñ',
        'O' => 'Ó',
        'S' => 'Š',
        'U' => 'Ú',
        'Y' => 'Ý',
        other => other,
    }
}

/// The pseudo-localised form of `text`, like `pseudoLocalize` of the Go version.
#[must_use]
pub fn localize(text: &str) -> String {
    // JavaScript counted UTF-16 units; for the texts of NEXORA it is the same.
    let length = text.encode_utf16().count();
    let padding = "·".repeat(length.saturating_mul(2).div_ceil(5));
    let accented: String = text.chars().map(accent).collect();
    format!("⟦{accented}{padding}⟧")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_accented_padded_by_40_percent_and_wrapped() {
        assert_eq!(localize("Settings"), "⟦Šéţţíñĝš····⟧");
        assert_eq!(localize(""), "⟦⟧");
        assert_eq!(localize("a"), "⟦á·⟧");
    }
}
