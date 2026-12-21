//! Design system of NEXORA: every component, written in the project on GPUI
//! (no third-party component library, ADR-0012). Same look and keyboard
//! behaviour as the components of the Go version.
//!
//! Components take their visible texts as [`Text`](nexora_i18n::Text): a
//! translated message (`msg!`) or explicit data. They read the theme and the
//! translations from the GPUI globals of `nexora-ui`, and give every
//! interactive element a role and a name for screen readers.

pub mod assets;
pub mod button;
pub mod choice;
pub mod code;
pub mod data;
pub mod date;
pub mod dialog;
pub mod feedback;
pub mod field;
pub mod icon;
pub mod input;
pub mod kbd;
pub mod markdown;
pub mod menu;
pub mod navigation;
pub mod scroll;
pub mod select;
pub mod splitter;
pub mod style;
pub mod tech_icon;
pub mod toast;
pub mod tooltip;
pub mod tree;

#[cfg(test)]
mod tests;

pub use assets::{Assets, IconName};
pub use button::{Button, ButtonSize, ButtonVariant, IconButton};
pub use icon::{Icon, IconSize};
pub use nexora_i18n::{Msg, Text, msg};
