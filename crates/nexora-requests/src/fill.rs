//! `{{NAME}}`: a variable of the profile chosen, put in place just before a
//! request is sent.

use nexora_core::{AppError, ErrorCode};

use crate::model::{Draft, headers_of};
use crate::send::Ready;

/// The next `{{NAME}}` of `text`: where it starts, its name, where it ends.
fn next(text: &str) -> Option<(usize, &str, usize)> {
    let mut from = 0;
    while let Some(start) = text[from..].find("{{").map(|i| from + i) {
        let inside = &text[start + 2..];
        let name_len = inside.find("}}")?;
        let name = inside[..name_len].trim();
        let mut chars = name.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if valid {
            return Some((start, name, start + 2 + name_len + 2));
        }
        from = start + 1;
        // `{{{A}}`: the braces that count are the last two.
        while !text.is_char_boundary(from) {
            from += 1;
        }
    }
    None
}

/// The variables `text` names, each once, in order.
#[must_use]
pub fn variables(text: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut rest = text;
    while let Some((_, name, end)) = next(rest) {
        if !out.contains(&name) {
            out.push(name);
        }
        rest = &rest[end..];
    }
    out
}

/// `text` with its variables in place. A value is put as it is: what looks
/// like a variable in it is not one.
///
/// # Errors
///
/// `REQUEST_VARIABLE_MISSING` (`name`).
pub fn fill(text: &str, value: &dyn Fn(&str) -> Option<String>) -> Result<String, AppError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((start, name, end)) = next(rest) {
        let found = value(name)
            .ok_or_else(|| AppError::new(ErrorCode::RequestVariableMissing).param("name", name))?;
        out.push_str(&rest[..start]);
        out.push_str(&found);
        rest = &rest[end..];
    }
    out.push_str(rest);
    Ok(out)
}

/// What is sent for `draft`, its variables in place.
///
/// # Errors
///
/// `REQUEST_VARIABLE_MISSING` (`name`), `INVALID_ARGUMENT` (`headers`).
pub fn filled(draft: &Draft, value: &dyn Fn(&str) -> Option<String>) -> Result<Ready, AppError> {
    let headers = headers_of(&draft.headers)?
        .into_iter()
        .map(|(name, text)| Ok((name, fill(&text, value)?)))
        .collect::<Result<_, AppError>>()?;
    Ok(Ready {
        method: draft.method.clone(),
        url: fill(draft.url.trim(), value)?,
        headers,
        body: fill(&draft.body, value)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(name: &str) -> Option<String> {
        match name {
            "HOST" => Some("http://localhost".into()),
            "ODD" => Some("{{HOST}}".into()),
            _ => None,
        }
    }

    #[test]
    fn variables_are_replaced_once() {
        assert_eq!(
            fill("{{HOST}}/a/{{ HOST }}", &value).unwrap(),
            "http://localhost/a/http://localhost"
        );
        assert_eq!(fill("{{ODD}}", &value).unwrap(), "{{HOST}}");
        assert_eq!(fill("{\"a\":{\"b\":{}}}", &value).unwrap(), "{\"a\":{\"b\":{}}}");
        assert_eq!(fill("{{{HOST}}}", &value).unwrap(), "{http://localhost}");
        assert_eq!(fill("{{é{{HOST}}", &value).unwrap(), "{{éhttp://localhost");
        assert_eq!(variables("{{A}}{{B}}{{A}}{{1}}{{"), ["A", "B"]);
    }

    #[test]
    fn a_variable_without_a_value_stops_the_request() {
        let e = fill("{{TOKEN}}", &value).unwrap_err();
        assert_eq!(e.code(), ErrorCode::RequestVariableMissing);
    }

    proptest::proptest! {
        #[test]
        fn any_text_is_read(text in "[{}a-zA-Zé _]{0,40}") {
            let names = variables(&text);
            let filled = fill(&text, &|_| Some(String::new())).unwrap();
            proptest::prop_assert!(filled.len() <= text.len());
            if names.is_empty() {
                proptest::prop_assert_eq!(filled, text);
            }
        }
    }
}
