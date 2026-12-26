//! Accessibility: every interactive element has a role and a name
//! (AccessKit, through GPUI), and changes the user must hear are announced.

use gpui::{
    InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
    div,
};

/// Gives an element (with an id) its role and its accessible name. In test builds the
/// same pair finds it back ([`crate::testing`]).
pub trait Accessible: StatefulInteractiveElement + Sized {
    /// Sets the role and the name (already translated).
    #[must_use]
    fn accessible(self, role: Role, name: impl Into<SharedString>) -> Self {
        let name: SharedString = name.into();
        #[cfg(any(test, all(debug_assertions, feature = "test-support")))]
        let this = self.debug_selector(|| selector(role, &name));
        #[cfg(not(any(test, all(debug_assertions, feature = "test-support"))))]
        let this = self;
        // The system reads a plain text from its value: a label without one
        // is left out of the tree.
        let this = if role == Role::Label {
            this.aria_value(name.clone())
        } else {
            this
        };
        this.role(role).aria_label(name)
    }
}

impl<T: StatefulInteractiveElement> Accessible for T {}

/// The test selector of an element: `Role:name`.
#[must_use]
pub fn selector(role: Role, name: &str) -> String {
    format!("{role:?}:{name}")
}

/// A polite live region: screen readers read `message` when it changes,
/// without moving the focus (results found, saved, error…). Invisible.
#[must_use]
pub fn announcer(message: impl Into<SharedString>) -> impl IntoElement {
    let message: SharedString = message.into();
    div()
        .id("nexora-announcer")
        .role(Role::Status)
        .aria_label(message.clone())
        .a11y_synthetic_children(|tree| {
            tree.parent_node().set_live(accesskit::Live::Polite);
        })
        .absolute()
        .size_0()
        .overflow_hidden()
        .child(message)
}
