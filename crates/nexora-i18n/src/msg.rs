//! Translatable messages and visible texts.

use std::borrow::Cow;
use std::sync::Arc;

use nexora_core::AppError;

use crate::Catalog;

/// A message: a key of the catalogues and its arguments. Written with
/// [`msg!`](crate::msg!) so that `cargo xtask i18n-check` finds the key.
#[derive(Clone, Debug, PartialEq)]
pub struct Msg {
    key: Cow<'static, str>,
    args: Vec<(Cow<'static, str>, Arg)>,
}

/// The value of an argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    /// Text, inserted as is (a name, a path).
    Text(String),
    /// A number: formatted for the language, and used to pick plural forms.
    Number(f64),
}

impl Msg {
    /// A message with a literal key. Use [`msg!`](crate::msg!).
    #[doc(hidden)]
    #[must_use]
    pub const fn __new(key: &'static str) -> Self {
        Self {
            key: Cow::Borrowed(key),
            args: Vec::new(),
        }
    }

    /// A message whose key is `prefix` followed by a value known at run
    /// time, such as an error code. Write the prefix with
    /// [`msg_prefix!`](crate::msg_prefix!): every key that starts with it then
    /// counts as used.
    #[must_use]
    pub fn dynamic(prefix: &'static str, suffix: &str) -> Self {
        Self {
            key: Cow::Owned(format!("{prefix}{suffix}")),
            args: Vec::new(),
        }
    }

    /// The message of an application error: `common-errors-<CODE>`, with
    /// the parameters of the error as arguments.
    #[must_use]
    pub fn error(error: &AppError) -> Self {
        let mut msg = Msg::dynamic(crate::msg_prefix!("common-errors-"), error.code().as_str());
        for (name, value) in error.params() {
            // A numeric parameter keeps its plural forms.
            let arg = value
                .parse::<f64>()
                .map_or_else(|_| Arg::Text(value.clone()), Arg::Number);
            msg.args.push((Cow::Owned(name.clone()), arg));
        }
        msg
    }

    /// A message read back from the database: its key, checked by the
    /// caller, and its arguments.
    #[must_use]
    pub fn stored(key: String, args: impl IntoIterator<Item = (String, Arg)>) -> Self {
        Self {
            key: Cow::Owned(key),
            args: args.into_iter().map(|(k, v)| (Cow::Owned(k), v)).collect(),
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn arg(mut self, name: &'static str, value: impl Into<Arg>) -> Self {
        self.args.push((Cow::Borrowed(name), value.into()));
        self
    }

    /// The key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The arguments, in order.
    pub fn args(&self) -> impl Iterator<Item = (&str, &Arg)> {
        self.args.iter().map(|(k, v)| (k.as_ref(), v))
    }
}

impl From<&str> for Arg {
    fn from(value: &str) -> Self {
        Arg::Text(value.to_string())
    }
}

impl From<String> for Arg {
    fn from(value: String) -> Self {
        Arg::Text(value)
    }
}

impl From<&String> for Arg {
    fn from(value: &String) -> Self {
        Arg::Text(value.clone())
    }
}

impl From<Arc<str>> for Arg {
    fn from(value: Arc<str>) -> Self {
        Arg::Text(value.to_string())
    }
}

impl From<f64> for Arg {
    fn from(value: f64) -> Self {
        Arg::Number(value)
    }
}

macro_rules! number_args {
    ($($t:ty),+) => {
        $(impl From<$t> for Arg {
            fn from(value: $t) -> Self {
                Arg::Number(f64::from(value))
            }
        })+
    };
}

number_args!(u8, u16, u32, i8, i16, i32, f32);

macro_rules! wide_number_args {
    ($($t:ty),+) => {
        $(impl From<$t> for Arg {
            // Counts shown to people are far below 2^53.
            #[allow(clippy::cast_precision_loss)]
            fn from(value: $t) -> Self {
                Arg::Number(value as f64)
            }
        })+
    };
}

wide_number_args!(u64, i64, usize, isize);

/// A visible text: a translated message, or data shown as is.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    /// A message of the catalogues.
    Msg(Msg),
    /// Data that is not translated: a project name, a branch, a path, a
    /// number already formatted. Never a sentence written in the code.
    Data(Arc<str>),
}

impl Text {
    /// Data shown as is (a name, a path…), never translated.
    #[must_use]
    pub fn data(value: impl Into<Arc<str>>) -> Self {
        Text::Data(value.into())
    }

    /// The text in the language of `catalog`.
    #[must_use]
    pub fn resolve<'a>(&'a self, catalog: &Catalog) -> Cow<'a, str> {
        match self {
            Text::Msg(msg) => Cow::Owned(catalog.format(msg)),
            Text::Data(value) => Cow::Borrowed(value),
        }
    }
}

impl From<Msg> for Text {
    fn from(msg: Msg) -> Self {
        Text::Msg(msg)
    }
}

/// Data as it may be shown: the invisible characters that reorder a text
/// (`invoice\u{202e}fdp.exe` reads `invoiceexe.pdf`) become visible. Those of
/// Arabic and Hebrew, which only place a letter, are kept.
#[must_use]
pub fn visible(value: &str) -> Cow<'_, str> {
    let reorders = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    if value.contains(reorders) {
        Cow::Owned(value.replace(reorders, "\u{fffd}"))
    } else {
        Cow::Borrowed(value)
    }
}

/// A message: `msg!("ui-dialog-close")`, `msg!("ui-tabs-close", label = "main.rs")`.
/// The key must be a literal, so that `cargo xtask i18n-check` finds it.
#[macro_export]
macro_rules! msg {
    ($key:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::Msg::__new($key)$(.arg(stringify!($name), $value))*
    };
}

/// The literal prefix of keys built at run time (see [`Msg::dynamic`]).
#[macro_export]
macro_rules! msg_prefix {
    ($prefix:literal) => {
        $prefix
    };
}

#[cfg(test)]
mod tests {
    use nexora_core::ErrorCode;

    use super::*;

    #[test]
    fn characters_that_reorder_a_text_are_shown() {
        assert_eq!(visible("invoice\u{202e}fdp.exe"), "invoice\u{fffd}fdp.exe");
        assert_eq!(visible("a\u{2066}b\u{2069}"), "a\u{fffd}b\u{fffd}");
        for kept in ["main.rs", "\u{5e9}\u{200f}", "\u{1f469}\u{200d}\u{1f4bb}"] {
            assert!(matches!(visible(kept), Cow::Borrowed(v) if v == kept));
        }
    }

    #[test]
    fn the_macro_keeps_the_key_and_the_arguments_in_order() {
        let m = crate::msg!("ui-tabs-close", name = "zed", count = 3_usize);
        assert_eq!(m.key(), "ui-tabs-close");
        let args: Vec<_> = m.args().map(|(k, v)| (k.to_string(), v.clone())).collect();
        assert_eq!(
            args,
            vec![
                ("name".to_string(), Arg::Text("zed".into())),
                ("count".to_string(), Arg::Number(3.0))
            ]
        );
    }

    #[test]
    fn an_error_becomes_its_message_with_its_parameters() {
        let error = AppError::new(ErrorCode::DbNewerThanApp)
            .param("version", "12")
            .param("name", "x");
        let m = Msg::error(&error);
        assert_eq!(m.key(), "common-errors-DB_NEWER_THAN_APP");
        assert!(m.args().any(|(k, v)| k == "version" && *v == Arg::Number(12.0)));
        assert!(m.args().any(|(k, v)| k == "name" && *v == Arg::Text("x".into())));
    }

    #[test]
    fn data_is_shown_as_is_in_every_language() {
        let t = Text::data("my-project");
        assert_eq!(t.resolve(&Catalog::new(crate::Lang::Pseudo)), "my-project");
    }
}
