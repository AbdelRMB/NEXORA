//! A request, as the user writes it.

use nexora_core::{AppError, ErrorCode};

use crate::fill::variables;

/// The methods offered.
pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Bytes of a name or a folder at most.
const MAX_NAME: usize = 200;
/// Bytes of an address at most.
const MAX_URL: usize = 8 * 1024;
/// Bytes of the headers at most.
const MAX_HEADERS: usize = 32 * 1024;
/// Bytes of a body at most.
const MAX_BODY: usize = 1024 * 1024;

/// The headers that carry a secret.
const SECRET_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "x-api-key",
    "api-key",
    "apikey",
    "x-auth-token",
    "x-access-token",
    "private-token",
];

/// What the user writes of a request; `{{NAME}}` is a variable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// Its folder; empty: none.
    pub folder: String,
    /// Its name.
    pub name: String,
    /// One of [`METHODS`].
    pub method: String,
    /// Its address.
    pub url: String,
    /// One header a line, `Name: value`; a line that starts with `#` is not
    /// sent.
    pub headers: String,
    /// What is sent; empty: nothing.
    pub body: String,
}

/// A request kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// Its id.
    pub id: String,
    /// What the user wrote.
    pub draft: Draft,
}

fn invalid(field: &str) -> AppError {
    AppError::new(ErrorCode::InvalidArgument).param("field", field)
}

/// The headers written, one a line.
///
/// # Errors
///
/// `INVALID_ARGUMENT` (`headers`) for a line that is not a header.
pub fn headers_of(text: &str) -> Result<Vec<(String, String)>, AppError> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = line.split_once(':').ok_or_else(|| invalid("headers"))?;
        let name = name.trim_end();
        let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
        if name.is_empty() || !name.chars().all(token) {
            return Err(invalid("headers"));
        }
        out.push((name.to_string(), value.trim().to_string()));
    }
    Ok(out)
}

impl Draft {
    /// Trims what surrounds the names and checks everything.
    ///
    /// # Errors
    ///
    /// `INVALID_ARGUMENT` (`field`), `REQUEST_SECRET` (`header`) for a secret
    /// written instead of a variable.
    pub fn checked(mut self) -> Result<Self, AppError> {
        self.name = self.name.trim().to_string();
        self.folder = self.folder.trim().to_string();
        self.url = self.url.trim().to_string();
        if self.name.is_empty() || self.name.len() > MAX_NAME {
            return Err(invalid("name"));
        }
        if self.folder.len() > MAX_NAME {
            return Err(invalid("folder"));
        }
        if !METHODS.contains(&self.method.as_str()) {
            return Err(invalid("method"));
        }
        if self.url.len() > MAX_URL {
            return Err(invalid("url"));
        }
        if self.body.len() > MAX_BODY {
            return Err(invalid("body"));
        }
        if self.headers.len() > MAX_HEADERS {
            return Err(invalid("headers"));
        }
        self.keeps_no_secret()?;
        Ok(self)
    }

    /// Refuses a secret in clear: it would be kept in the database, while a
    /// variable of a profile keeps it in the vault.
    fn keeps_no_secret(&self) -> Result<(), AppError> {
        // A header not sent is kept too.
        let written = self.headers.replace('#', "");
        for (name, value) in written.lines().filter_map(|l| l.split_once(':')) {
            let name = name.trim();
            let secret = SECRET_HEADERS.contains(&name.to_ascii_lowercase().as_str());
            if secret && !value.trim().is_empty() && variables(value).is_empty() {
                return Err(AppError::new(ErrorCode::RequestSecret).param("header", name));
            }
        }
        // `https://user:password@host`.
        let after = self.url.split_once("://").map_or("", |(_, rest)| rest);
        let authority = after.split(['/', '?', '#']).next().unwrap_or_default();
        let password = authority
            .rsplit_once('@')
            .and_then(|(user, _)| user.split_once(':'))
            .map_or("", |(_, password)| password);
        if !password.is_empty() && variables(password).is_empty() {
            return Err(AppError::new(ErrorCode::RequestSecret).param("header", "URL"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft {
            name: " List ".into(),
            method: "GET".into(),
            url: " http://localhost:3000/a ".into(),
            ..Draft::default()
        }
    }

    #[test]
    fn a_header_is_a_name_and_a_value() {
        let read = headers_of("Accept: text/plain\n\n# X-Off: 1\nX-Time : 10:30\n").unwrap();
        assert_eq!(
            read,
            [
                ("Accept".to_string(), "text/plain".to_string()),
                ("X-Time".to_string(), "10:30".to_string())
            ]
        );
        for wrong in ["Accept", ": x", "Bad Name: x"] {
            assert!(headers_of(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_request_is_trimmed_and_bounded() {
        let ok = draft().checked().unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.url.as_str()),
            ("List", "http://localhost:3000/a")
        );
        let wrong = |change: fn(&mut Draft)| {
            let mut d = draft();
            change(&mut d);
            d.checked().unwrap_err().code()
        };
        assert_eq!(wrong(|d| d.name = " ".into()), ErrorCode::InvalidArgument);
        assert_eq!(wrong(|d| d.method = "TRACE".into()), ErrorCode::InvalidArgument);
        assert_eq!(
            wrong(|d| d.body = "x".repeat(MAX_BODY + 1)),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn a_secret_in_clear_is_refused() {
        for headers in [
            "Authorization: Bearer abc",
            "accept: */*\nX-Api-Key: abc",
            "# Cookie: session=abc",
        ] {
            let d = Draft {
                headers: headers.into(),
                ..draft()
            };
            assert_eq!(
                d.checked().unwrap_err().code(),
                ErrorCode::RequestSecret,
                "{headers}"
            );
        }
        let d = Draft {
            headers: "Authorization: Bearer {{TOKEN}}\nX-Api-Key:".into(),
            ..draft()
        };
        assert!(d.checked().is_ok());
        let url = |url: &str| {
            Draft {
                url: url.into(),
                ..draft()
            }
            .checked()
        };
        assert!(url("https://me:abc@example.com/").is_err());
        assert!(url("https://me:{{PASSWORD}}@example.com/").is_ok());
        assert!(url("https://example.com/a@b:c").is_ok());
    }
}
