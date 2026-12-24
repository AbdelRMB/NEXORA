//! The variables of a snippet: `${1:name}` is asked for before the copy.
//! `${1}` takes the same value again, and `\${1:name}` is left as it is
//! written. The expansions of a shell (`${1:-default}`, `${1:0:3}`) are not
//! variables: a name starts with a letter.

use std::collections::BTreeMap;

/// Characters of a name at most.
const MAX_NAME: usize = 60;

/// Something to fill before a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// Its number: the order in which it is asked for.
    pub number: u32,
    /// Its name, also its value when nothing is typed.
    pub name: String,
}

/// A piece of a code.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    Text(&'a str),
    /// A place to fill: its number, its name if it has one, and how it is
    /// written.
    Place(u32, Option<&'a str>, &'a str),
}

/// Reads the place at the start of `text` (`${`…`}`).
fn place(text: &str) -> Option<Piece<'_>> {
    let inside = text.strip_prefix("${")?;
    let end = inside.find(['}', '\n'])?;
    if !inside[end..].starts_with('}') {
        return None;
    }
    let written = &text[..end + 3];
    let (number, name) = match inside[..end].split_once(':') {
        Some((number, name)) => (number, Some(name)),
        None => (&inside[..end], None),
    };
    if number.is_empty() || number.len() > 4 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(name) = name
        && (!name.starts_with(char::is_alphabetic) || name.chars().count() > MAX_NAME)
    {
        return None;
    }
    Some(Piece::Place(number.parse().ok()?, name, written))
}

fn pieces(code: &str) -> Vec<Piece<'_>> {
    let (mut found, mut from, mut at) = (Vec::new(), 0, 0);
    while let Some(next) = code[at..].find("${") {
        let start = at + next;
        let Some(piece) = place(&code[start..]) else {
            at = start + 2;
            continue;
        };
        let Piece::Place(_, _, written) = piece else {
            break;
        };
        let end = start + written.len();
        if code[..start].ends_with('\\') {
            // Written on purpose: only the backslash goes.
            found.push(Piece::Text(&code[from..start - 1]));
            found.push(Piece::Text(written));
        } else {
            found.push(Piece::Text(&code[from..start]));
            found.push(piece);
        }
        (from, at) = (end, end);
    }
    found.push(Piece::Text(&code[from..]));
    found
}

fn named(pieces: &[Piece<'_>]) -> BTreeMap<u32, String> {
    let mut names = BTreeMap::new();
    for piece in pieces {
        if let Piece::Place(number, Some(name), _) = piece {
            names.entry(*number).or_insert_with(|| (*name).to_string());
        }
    }
    names
}

/// What `code` asks for, by number; the first name of a number is kept.
#[must_use]
pub fn variables(code: &str) -> Vec<Variable> {
    named(&pieces(code))
        .into_iter()
        .map(|(number, name)| Variable { number, name })
        .collect()
}

/// `code` with its variables replaced: by the value of their number, or by
/// their name when it is missing or empty. A code without variable is left
/// untouched.
#[must_use]
pub fn fill(code: &str, values: &BTreeMap<u32, String>) -> String {
    let pieces = pieces(code);
    let names = named(&pieces);
    if names.is_empty() {
        return code.to_string();
    }
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Text(text) => *text,
            Piece::Place(number, _, written) => values
                .get(number)
                .filter(|v| !v.is_empty())
                .or_else(|| names.get(number))
                .map_or(*written, String::as_str),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(list: &[(u32, &str)]) -> BTreeMap<u32, String> {
        list.iter().map(|(n, v)| (*n, (*v).to_string())).collect()
    }

    #[test]
    fn variables_are_asked_in_order_and_filled_everywhere() {
        let code = "git push ${2:remote} ${1:branch}\necho ${1} ${1:other}";
        let asked: Vec<_> = variables(code).into_iter().map(|v| (v.number, v.name)).collect();
        assert_eq!(asked, [(1, "branch".to_string()), (2, "remote".to_string())]);
        assert_eq!(
            fill(code, &values(&[(1, "main"), (2, "origin")])),
            "git push origin main\necho main main"
        );
        // Nothing typed: the names stay.
        assert_eq!(
            fill(code, &values(&[(2, "")])),
            "git push remote branch\necho branch branch"
        );
    }

    #[test]
    fn what_a_language_writes_is_not_a_variable() {
        for code in [
            "echo ${1:-default} ${1:0:3} ${HOME} ${1}",
            "`${a} ${b:c}` $1 ${",
            "${1:never closed\n}",
            r"\${1}",
            "",
        ] {
            assert_eq!(variables(code), [], "{code}");
            assert_eq!(fill(code, &values(&[(1, "x")])), code);
        }
        assert_eq!(
            fill(r"\${1:kept} ${1:é} ${9}", &values(&[(1, "ü")])),
            "${1:kept} ü ${9}"
        );
    }
}
