//! Virtualised collections: only what is on screen is built. GPUI draws
//! lists of uniform rows (`uniform_list`) and of variable heights (`list`);
//! this module adds the models of grids and trees drawn as rows.

use std::collections::HashSet;
use std::hash::Hash;
use std::ops::Range;

/// A grid of `count` items in `columns` columns, drawn as rows of a uniform
/// list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    /// Number of items.
    pub count: usize,
    /// Items per row (at least 1).
    pub columns: usize,
}

impl Grid {
    /// A grid whose column count fits `width` with cells of `cell` (at least
    /// one column).
    #[must_use]
    pub fn fitting(count: usize, width: f32, cell: f32) -> Self {
        // Whole columns: the ratio is small and positive.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let columns = if cell > 0.0 {
            (width / cell).floor().max(1.0) as usize
        } else {
            1
        };
        Self { count, columns }
    }

    /// Number of rows.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.count.div_ceil(self.columns.max(1))
    }

    /// The items of `row`.
    #[must_use]
    pub fn row(&self, row: usize) -> Range<usize> {
        let columns = self.columns.max(1);
        let start = (row * columns).min(self.count);
        start..(start + columns).min(self.count)
    }

    /// The row holding `item`.
    #[must_use]
    pub fn row_of(&self, item: usize) -> usize {
        item / self.columns.max(1)
    }
}

/// A node of a tree.
pub trait TreeNode: Sized {
    /// Stable identifier (a path, an id).
    type Key: Clone + Eq + Hash;
    /// Its identifier.
    fn key(&self) -> Self::Key;
    /// Its children.
    fn children(&self) -> &[Self];
}

/// A visible row of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow<K> {
    /// The node.
    pub key: K,
    /// Depth (0: a root).
    pub depth: usize,
    /// Has children.
    pub branch: bool,
    /// Its children are shown.
    pub expanded: bool,
}

/// Which nodes are expanded, and the rows they make visible.
#[derive(Clone, Debug)]
pub struct TreeState<K: Clone + Eq + Hash> {
    expanded: HashSet<K>,
}

impl<K: Clone + Eq + Hash> Default for TreeState<K> {
    fn default() -> Self {
        Self {
            expanded: HashSet::new(),
        }
    }
}

impl<K: Clone + Eq + Hash> TreeState<K> {
    /// Whether `key` is expanded.
    #[must_use]
    pub fn is_expanded(&self, key: &K) -> bool {
        self.expanded.contains(key)
    }

    /// Expands or collapses `key`.
    pub fn set_expanded(&mut self, key: K, expanded: bool) {
        if expanded {
            self.expanded.insert(key);
        } else {
            self.expanded.remove(&key);
        }
    }

    /// The visible rows, in order: the children of collapsed nodes are
    /// skipped, so a large tree costs only what is open.
    pub fn rows<N: TreeNode<Key = K>>(&self, roots: &[N]) -> Vec<TreeRow<K>> {
        let mut out = Vec::new();
        let mut stack: Vec<(&N, usize)> = roots.iter().rev().map(|n| (n, 0)).collect();
        while let Some((node, depth)) = stack.pop() {
            let key = node.key();
            let expanded = self.expanded.contains(&key);
            let branch = !node.children().is_empty();
            out.push(TreeRow {
                key,
                depth,
                branch,
                expanded,
            });
            if expanded {
                stack.extend(node.children().iter().rev().map(|c| (c, depth + 1)));
            }
        }
        out
    }

    /// The tree keys: Right expands a closed branch or goes to its first
    /// child, Left collapses an open branch or goes to the parent. Returns
    /// the row to select.
    pub fn key_nav(&mut self, rows: &[TreeRow<K>], selected: usize, right: bool) -> usize {
        let Some(row) = rows.get(selected) else {
            return selected;
        };
        match (right, row.branch, row.expanded) {
            (true, true, false) => {
                self.expanded.insert(row.key.clone());
                selected
            }
            (true, true, true) => (selected + 1).min(rows.len().saturating_sub(1)),
            (false, true, true) => {
                self.expanded.remove(&row.key);
                selected
            }
            (false, _, _) => rows[..selected]
                .iter()
                .rposition(|r| r.depth + 1 == row.depth)
                .unwrap_or(selected),
            (true, false, _) => selected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Context, IntoElement, ListAlignment, ListState, ParentElement, Render, Styled, TestAppContext,
        Window, div, list, px,
    };
    use std::cell::Cell;
    use std::rc::Rc;

    struct Folder {
        name: &'static str,
        children: Vec<Folder>,
    }

    impl TreeNode for Folder {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.name
        }
        fn children(&self) -> &[Self] {
            &self.children
        }
    }

    fn leaf(name: &'static str) -> Folder {
        Folder {
            name,
            children: Vec::new(),
        }
    }

    #[test]
    fn grids_cut_items_into_rows() {
        let grid = Grid::fitting(10, 1000.0, 300.0);
        assert_eq!((grid.columns, grid.rows()), (3, 4));
        assert_eq!(grid.row(3), 9..10);
        assert_eq!(grid.row(9), 10..10);
        assert_eq!(grid.row_of(7), 2);
        assert_eq!(Grid::fitting(5, 100.0, 300.0).columns, 1);
    }

    #[test]
    fn trees_show_open_branches_and_move_with_arrows() {
        let roots = vec![
            Folder {
                name: "src",
                children: vec![
                    Folder {
                        name: "ui",
                        children: vec![leaf("a.rs")],
                    },
                    leaf("b.rs"),
                ],
            },
            leaf("README"),
        ];
        let mut state = TreeState::default();
        let names =
            |rows: &[TreeRow<&'static str>]| rows.iter().map(|r| r.key).collect::<Vec<&'static str>>();
        assert_eq!(names(&state.rows(&roots)), ["src", "README"]);
        // Right on a closed branch opens it, again goes to its first child.
        let rows = state.rows(&roots);
        assert_eq!(state.key_nav(&rows, 0, true), 0);
        let rows = state.rows(&roots);
        assert_eq!(names(&rows), ["src", "ui", "b.rs", "README"]);
        assert_eq!(state.key_nav(&rows, 0, true), 1);
        state.set_expanded("ui", true);
        let rows = state.rows(&roots);
        assert_eq!((rows[2].key, rows[2].depth), ("a.rs", 2));
        // Left on a leaf goes to its parent, on an open branch closes it.
        assert_eq!(state.key_nav(&rows, 2, false), 1);
        assert_eq!(state.key_nav(&rows, 1, false), 1);
        assert_eq!(names(&state.rows(&roots)), ["src", "ui", "b.rs", "README"]);
    }

    struct Feed {
        state: ListState,
        built: Rc<Cell<usize>>,
    }

    impl Render for Feed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let built = self.built.clone();
            div().size_full().child(
                list(self.state.clone(), move |i, _, _| {
                    built.set(built.get() + 1);
                    // Heights from 20 to 110 px.
                    #[allow(clippy::cast_precision_loss)]
                    let h = 20.0 + (i % 10) as f32 * 10.0;
                    div().h(px(h)).child(format!("Item {i}")).into_any_element()
                })
                .size_full(),
            )
        }
    }

    #[gpui::test]
    fn variable_heights_are_virtualised(cx: &mut TestAppContext) {
        let built = Rc::new(Cell::new(0));
        let counter = built.clone();
        let (view, cx) = cx.add_window_view(move |_, _| Feed {
            state: ListState::new(10_000, ListAlignment::Top, px(200.0)),
            built: counter,
        });
        cx.run_until_parked();
        assert!(
            built.get() > 0 && built.get() < 200,
            "{} items built",
            built.get()
        );
        // Reveal a far item: only its neighbourhood is built.
        built.set(0);
        view.update(cx, |feed, cx| {
            feed.state.scroll_to_reveal_item(9_000);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(built.get() < 400, "{} items built", built.get());
    }
}
