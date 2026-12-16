//! Integration of GPUI into NEXORA: theme, fonts, accessibility, shortcut
//! registry, state model, text editing, window state and test helpers. Views
//! reach GPUI through this crate and `nexora-widgets` (ADR-0012).

pub mod a11y;
pub mod fonts;
pub mod layers;
pub mod motion;
pub mod shortcuts;
pub mod state;
#[cfg(any(test, feature = "test-support"))]
pub mod testing;
pub mod text_edit;
pub mod theme;
pub mod window;

#[cfg(test)]
mod tests;
