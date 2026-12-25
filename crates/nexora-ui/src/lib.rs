//! Integration of GPUI into NEXORA: theme, fonts, accessibility, shortcut
//! registry, state model, last selection, text editing, translations, window state and test helpers. Views
//! reach GPUI through this crate and `nexora-widgets` (ADR-0012).

pub mod a11y;
pub mod dnd;
pub mod fonts;
pub mod i18n;
pub mod layers;
pub mod motion;
pub mod paint;
pub mod scale;
pub mod selection;
pub mod shortcuts;
pub mod spoken;
pub mod state;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod text_edit;
pub mod text_input;
pub mod theme;
pub mod virtual_list;
pub mod window;

#[cfg(test)]
mod tests;
