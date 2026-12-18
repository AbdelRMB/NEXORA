//! The saved layout of the terminals, in the format of the earlier version
//! (same table): binary splits with a ratio, leaves naming a pane and its
//! session.

use serde::{Deserialize, Serialize};

use super::panes::{Axis, Node};

/// A pane of a saved tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Pane {
    /// A terminal.
    Leaf {
        /// Identifier of the pane.
        id: String,
        /// The saved session.
        #[serde(rename = "sessionId")]
        session_id: String,
    },
    /// Two panes side by side (`row`) or stacked (`column`).
    Split {
        /// Identifier of the pane.
        id: String,
        /// `row` or `column`.
        direction: String,
        /// Share of the first pane.
        ratio: f32,
        /// The two panes.
        children: Vec<Pane>,
    },
}

/// A saved tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    /// Its panes.
    pub root: Pane,
    /// The pane with the focus.
    #[serde(rename = "activePane")]
    pub active_pane: String,
}

/// The saved tabs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout {
    /// The tabs, in order.
    pub tabs: Vec<SavedTab>,
    /// The tab shown.
    pub active: usize,
}

/// The pane identifier of a session.
fn pane_id(session: &str) -> String {
    format!("pane-{session}")
}

/// A tree as saved; `None` when none of its sessions is kept.
#[must_use]
pub fn to_pane(node: &Node, keep: &dyn Fn(&str) -> bool) -> Option<Pane> {
    match node {
        Node::Leaf(id) => keep(id).then(|| Pane::Leaf {
            id: pane_id(id),
            session_id: id.clone(),
        }),
        Node::Split {
            axis,
            children,
            sizes,
        } => {
            let kept: Vec<(Pane, f32)> = children
                .iter()
                .zip(sizes)
                .filter_map(|(c, s)| to_pane(c, keep).map(|p| (p, *s)))
                .collect();
            binary(kept, *axis)
        }
    }
}

/// Nests `[a, b, c]` as `[a, [b, c]]`, each ratio the first share.
fn binary(mut panes: Vec<(Pane, f32)>, axis: Axis) -> Option<Pane> {
    if panes.len() <= 1 {
        return panes.pop().map(|(p, _)| p);
    }
    let (first, share) = panes.remove(0);
    let rest: f32 = panes.iter().map(|(_, s)| s).sum();
    let ratio = share / (share + rest);
    let second = binary(panes, axis)?;
    Some(Pane::Split {
        id: format!("split-{}", leaf_ids(&first).first().cloned().unwrap_or_default()),
        direction: match axis {
            Axis::Row => "row".into(),
            Axis::Column => "column".into(),
        },
        ratio,
        children: vec![first, second],
    })
}

/// The sessions of a saved tree, in order.
#[must_use]
pub fn leaf_ids(pane: &Pane) -> Vec<String> {
    match pane {
        Pane::Leaf { session_id, .. } => vec![session_id.clone()],
        Pane::Split { children, .. } => children.iter().flat_map(leaf_ids).collect(),
    }
}

/// The session of a saved pane.
#[must_use]
pub fn session_of(pane: &Pane, pane_id: &str) -> Option<String> {
    match pane {
        Pane::Leaf { id, session_id } => (id == pane_id).then(|| session_id.clone()),
        Pane::Split { children, .. } => children.iter().find_map(|c| session_of(c, pane_id)),
    }
}

/// A saved tree with its sessions renamed by `map`; panes whose session is
/// gone are dropped.
#[must_use]
pub fn to_node(pane: &Pane, map: &dyn Fn(&str) -> Option<String>) -> Option<Node> {
    match pane {
        Pane::Leaf { session_id, .. } => map(session_id).map(Node::Leaf),
        Pane::Split {
            direction,
            ratio,
            children,
            ..
        } => {
            let ratio = if ratio.is_finite() {
                ratio.clamp(0.1, 0.9)
            } else {
                0.5
            };
            let mut kept: Vec<(Node, f32)> = Vec::new();
            for (i, c) in children.iter().take(2).enumerate() {
                if let Some(node) = to_node(c, map) {
                    kept.push((node, if i == 0 { ratio } else { 1.0 - ratio }));
                }
            }
            if kept.len() <= 1 {
                return kept.pop().map(|(n, _)| n);
            }
            let axis = if direction == "column" {
                Axis::Column
            } else {
                Axis::Row
            };
            let (children, sizes) = kept.into_iter().unzip();
            Some(Node::Split {
                axis,
                children,
                sizes,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str) -> Node {
        Node::Leaf(id.into())
    }

    #[test]
    fn three_panes_are_saved_as_nested_pairs_and_read_back() {
        let tree = Node::Split {
            axis: Axis::Row,
            children: vec![
                leaf("a"),
                Node::Split {
                    axis: Axis::Column,
                    children: vec![leaf("b"), leaf("c")],
                    sizes: vec![0.5, 0.5],
                },
                leaf("d"),
            ],
            sizes: vec![0.5, 0.25, 0.25],
        };
        let saved = to_pane(&tree, &|_| true).unwrap();
        let json = serde_json::to_string(&saved).unwrap();
        assert!(json.contains(r#""kind":"split""#) && json.contains(r#""sessionId":"a""#));
        let Pane::Split { ratio, children, .. } = &saved else {
            panic!()
        };
        assert!((ratio - 0.5).abs() < 1e-6);
        assert_eq!(children.len(), 2);
        assert_eq!(leaf_ids(&saved), ["a", "b", "c", "d"]);
        assert_eq!(session_of(&saved, "pane-c").as_deref(), Some("c"));
        let back = to_node(&serde_json::from_str(&json).unwrap(), &|id| {
            Some(format!("new-{id}"))
        })
        .unwrap();
        assert_eq!(back.leaves(), ["new-a", "new-b", "new-c", "new-d"]);
    }

    #[test]
    fn panes_not_kept_or_not_restored_are_dropped() {
        let tree = Node::Split {
            axis: Axis::Row,
            children: vec![leaf("a"), leaf("b")],
            sizes: vec![0.5, 0.5],
        };
        assert_eq!(
            to_pane(&tree, &|id| id == "b"),
            Some(Pane::Leaf {
                id: "pane-b".into(),
                session_id: "b".into()
            })
        );
        assert!(to_pane(&tree, &|_| false).is_none());
        let saved = to_pane(&tree, &|_| true).unwrap();
        assert_eq!(
            to_node(&saved, &|id| (id == "a").then(|| "x".into())),
            Some(leaf("x"))
        );
    }

    #[test]
    fn a_layout_of_the_earlier_version_is_read() {
        let json = r#"{"tabs":[{"root":{"kind":"split","id":"p1","direction":"column","ratio":0.3,
            "children":[{"kind":"leaf","id":"p2","sessionId":"s1"},{"kind":"leaf","id":"p3","sessionId":"s2"}]},
            "activePane":"p3"}],"active":0}"#;
        let layout: SavedLayout = serde_json::from_str(json).unwrap();
        let tab = &layout.tabs[0];
        assert_eq!(session_of(&tab.root, &tab.active_pane).as_deref(), Some("s2"));
        let Some(Node::Split { axis, sizes, .. }) = to_node(&tab.root, &|id| Some(id.to_string())) else {
            panic!()
        };
        assert_eq!(axis, Axis::Column);
        assert!((sizes[0] - 0.3).abs() < 1e-6);
    }
}
