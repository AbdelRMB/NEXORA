//! Translations and locale-aware formatting.
//!
//! The interface is written in English and translated into French. Messages
//! live in Fluent catalogues (`locales/<lang>/<namespace>.ftl`, converted from
//! the ICU catalogues of the Go version by `cargo xtask i18n-convert`) and are
//! embedded in the binary.
//!
//! A visible text is a [`Text`]: either a [`Msg`] (a key and its arguments,
//! written with [`msg!`]) or data shown as is (a project name, a path),
//! wrapped explicitly with [`Text::data`]. Components accept nothing else, so
//! a sentence written in the code does not compile where a text is expected.
//!
//! ```
//! use nexora_i18n::{Catalog, Lang, msg};
//!
//! let fr = Catalog::new(Lang::Fr);
//! assert_eq!(fr.format(&msg!("ui-dialog-close")), "Fermer");
//! ```

mod catalog;
pub mod format;
mod lang;
mod msg;
pub mod pseudo;

pub use catalog::{Catalog, NAMESPACES};
pub use lang::Lang;
pub use msg::{Arg, Msg, Text};
