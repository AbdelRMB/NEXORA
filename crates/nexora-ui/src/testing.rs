//! Interface tests without a visible window: the accessibility tree of the
//! last frame, elements found by role and name, clicks and key presses.

use gpui::{Modifiers, Role, VisualTestContext};
use serde_json::Value;

/// A node of the accessibility tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Role, such as `Button`.
    pub role: String,
    /// Accessible name.
    pub label: Option<String>,
    /// Every other property, as GPUI reports it.
    pub aria: Value,
}

/// The accessibility tree of the last frame.
#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    focused: Option<String>,
}

impl Tree {
    /// Connects a simulated screen reader, draws, and reads the tree.
    pub fn capture(cx: &mut VisualTestContext) -> Self {
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap_or_default();
        let value: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
        let nodes = value["nodes"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, node)| Node {
                role: node["aria"]["role"].as_str().unwrap_or_default().to_string(),
                label: node["aria"]["label"].as_str().map(String::from),
                aria: node["aria"].clone(),
            })
            .collect();
        let focused = value["gpui_focus"].as_str().map(String::from);
        Self { nodes, focused }
    }

    /// The node of `role` named `name`.
    #[must_use]
    pub fn find(&self, role: Role, name: &str) -> Option<&Node> {
        let role = format!("{role:?}");
        self.nodes
            .iter()
            .find(|n| n.role == role && n.label.as_deref() == Some(name))
    }

    /// The names of the nodes of `role`.
    #[must_use]
    pub fn names(&self, role: Role) -> Vec<String> {
        let role = format!("{role:?}");
        self.nodes
            .iter()
            .filter(|n| n.role == role)
            .filter_map(|n| n.label.clone())
            .collect()
    }

    /// Whether a node has the focus.
    #[must_use]
    pub fn has_focus(&self) -> bool {
        self.focused.is_some()
    }
}

/// Clicks the centre of the element of `role` named `name` (set with
/// [`crate::a11y::Accessible::accessible`]). Returns `false` if it is not
/// on screen.
pub fn click(cx: &mut VisualTestContext, role: Role, name: &str) -> bool {
    cx.run_until_parked();
    // The selector map of GPUI is keyed by `&'static str`: tests only.
    let selector: &'static str = Box::leak(crate::a11y::selector(role, name).into_boxed_str());
    let Some(bounds) = cx.debug_bounds(selector) else {
        return false;
    };
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    true
}

/// The bounds of the element of `role` named `name`, if it is on screen.
pub fn bounds(cx: &mut VisualTestContext, role: Role, name: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.run_until_parked();
    // The selector map of GPUI is keyed by `&'static str`: tests only.
    let selector: &'static str = Box::leak(crate::a11y::selector(role, name).into_boxed_str());
    cx.debug_bounds(selector)
}
/// Types keys, written like GPUI bindings (`ctrl-k`, `tab`, `a b c`).
pub fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    cx.run_until_parked();
}

/// Presses and releases one key (`enter`, `space`): GPUI activates a focused
/// element on the release, which `keys` does not send.
pub fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    if let Ok(keystroke) = gpui::Keystroke::parse(key) {
        cx.simulate_event(gpui::KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
}
