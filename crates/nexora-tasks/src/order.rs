//! The manual order: text keys (base 62) between which there is always
//! room, so that moving a task writes only that task.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// Digits counted on when adding at an end: a billion steps before the
/// keys grow.
const WIDTH: usize = 6;

fn value(byte: u8) -> usize {
    DIGITS.iter().position(|d| *d == byte).unwrap_or(0)
}

fn digits(key: &str) -> Vec<usize> {
    key.bytes().map(value).collect()
}

/// The key of `digits`. It never ends with `0`: nothing would fit before.
fn text(mut digits: Vec<usize>) -> String {
    while digits.last() == Some(&0) {
        digits.pop();
    }
    digits.into_iter().map(|d| char::from(DIGITS[d])).collect()
}

/// The first digits of `key`, one step further or back; `None` at the end
/// of the range.
fn step(key: &str, up: bool) -> Option<String> {
    let mut d = digits(key);
    d.resize(WIDTH, 0);
    for digit in d.iter_mut().rev() {
        if up && *digit < 61 {
            *digit += 1;
            return Some(text(d));
        }
        if !up && *digit > 0 {
            *digit -= 1;
            return Some(text(d)).filter(|k| !k.is_empty());
        }
        *digit = if up { 0 } else { 61 };
    }
    None
}

/// Digits strictly between `a` and `b` (`None`: no upper bound), `a < b`.
fn middle(a: &[usize], b: Option<&[usize]>) -> Vec<usize> {
    let mut out = Vec::new();
    let mut b = b;
    let mut i = 0;
    loop {
        let low = a.get(i).copied().unwrap_or(0);
        let high = b.map_or(62, |b| b.get(i).copied().unwrap_or(0));
        if high > low + 1 {
            out.push(low.midpoint(high));
            return out;
        }
        out.push(low);
        if high > low {
            // Anything after `low` is under `b` from here on.
            b = None;
        }
        i += 1;
    }
}

/// A key between `after` and `before` (empty: no neighbour on that side).
/// Neighbours in the wrong order are read as "at the end of `after`".
#[must_use]
pub fn between(after: &str, before: &str) -> String {
    let clean = |k: &str| text(digits(k));
    let (a, b) = (clean(after), clean(before));
    match (a.as_str(), b.as_str()) {
        ("", "") => text(vec![31]),
        (a, "") => step(a, true).unwrap_or_else(|| text(middle(&digits(a), None))),
        ("", b) => step(b, false).unwrap_or_else(|| text(middle(&[], Some(&digits(b))))),
        (a, b) if a < b => text(middle(&digits(a), Some(&digits(b)))),
        (a, _) => step(a, true).unwrap_or_else(|| text(middle(&digits(a), None))),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn keys_stay_short_at_the_ends() {
        let mut last = between("", "");
        let mut first = last.clone();
        for _ in 0..5000 {
            let next = between(&last, "");
            assert!(next > last, "{next} after {last}");
            last = next;
            let next = between("", &first);
            assert!(next < first, "{next} before {first}");
            first = next;
        }
        assert!(last.len() <= WIDTH && first.len() <= WIDTH);
    }

    #[test]
    fn there_is_always_room_between_two_keys() {
        let (low, mut high) = (between("", ""), between(&between("", ""), ""));
        for _ in 0..200 {
            let mid = between(&low, &high);
            assert!(low < mid && mid < high, "{low} {mid} {high}");
            high = mid;
        }
        assert!(between("b", "a").as_str() > "b", "wrong order: after the first");
        assert!(between("zzzzzz", "").as_str() > "zzzzzz");
        assert!(between("", "000001").as_str() < "000001");
    }

    proptest! {
        #[test]
        fn random_moves_keep_a_strict_order(moves in proptest::collection::vec(any::<u16>(), 1..200)) {
            let mut keys: Vec<String> = Vec::new();
            for m in moves {
                let at = usize::from(m) % (keys.len() + 1);
                let before = keys.get(at).cloned().unwrap_or_default();
                let after = at.checked_sub(1).map_or_default(|i| keys[i].clone());
                keys.insert(at, between(&after, &before));
                prop_assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
            }
        }
    }
}
