//! Masking of known secret patterns in text bound for the logs.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::MASKED;

/// The patterns of the Go version (GitHub tokens, authorization headers,
/// bearer tokens and private keys) and the keys of Google.
static PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}",
        r"\bgithub_pat_[A-Za-z0-9_]{20,}",
        r"\bAIza[A-Za-z0-9_\-]{30,}",
        r"\bAQ\.[A-Za-z0-9_\-]{20,}",
        r#"(?i)\b(authorization|proxy-authorization)\s*[:=]\s*(?:bearer|token|basic)?\s*[^\s,;"']+"#,
        r"(?i)\bbearer\s+[A-Za-z0-9\-._~+/]{8,}=*",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z ]*PRIVATE KEY-----|$)",
    ]
    .iter()
    .filter_map(|p| Regex::new(p).ok())
    .collect()
});

/// Credentials written in a URL: `scheme://user:password@host`.
static URL_CREDENTIALS: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"([a-zA-Z][a-zA-Z0-9+.\-]*://)[^\s/@:]+(?::[^\s/@]*)?@").ok());

/// `text` with every known secret pattern replaced by `***`. Borrows the
/// text when nothing matches.
#[must_use]
pub fn redact(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for pattern in PATTERNS.iter() {
        if let Cow::Owned(replaced) = pattern.replace_all(&out, MASKED) {
            out = Cow::Owned(replaced);
        }
    }
    if let Some(urls) = URL_CREDENTIALS.as_ref()
        && let Cow::Owned(replaced) = urls.replace_all(&out, format!("${{1}}{MASKED}@"))
    {
        out = Cow::Owned(replaced);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corpus of the Go version.
    #[test]
    fn masks_every_known_secret() {
        let token = "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcd0123";
        let corpus = [
            token.to_string(),
            format!("gho_{}", "a".repeat(36)),
            format!("AIza{}", "a".repeat(35)),
            format!("AQ.{}", "a".repeat(40)),
            format!("github_pat_{}", "B".repeat(40)),
            "Authorization: Bearer abcdef0123456789".to_string(),
            "proxy-authorization=basic dXNlcjpwYXNz".to_string(),
            "bearer abcdefghijklmnop".to_string(),
            "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----".to_string(),
        ];
        for secret in &corpus {
            let line = format!("before {secret} after");
            let masked = redact(&line);
            assert!(!masked.contains(secret.as_str()), "{masked}");
            assert!(
                masked.contains(MASKED) && masked.starts_with("before"),
                "{masked}"
            );
        }
        assert_eq!(
            redact("https://user:pass@github.com/o/r.git"),
            "https://***@github.com/o/r.git"
        );
        assert_eq!(
            redact("https://token@github.com/o/r"),
            "https://***@github.com/o/r"
        );
    }

    #[test]
    fn leaves_ordinary_text_untouched() {
        let text = "git fetch origin main: 3 objects, https://github.com/o/r, ghp_short";
        assert!(matches!(redact(text), Cow::Borrowed(_)));
        assert_eq!(redact("user@example.com"), "user@example.com");
    }
}
