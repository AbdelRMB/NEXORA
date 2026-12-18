//! The panes of a terminal tab: a tree of splits whose leaves are
//! sessions. Pure data, without GPUI, so that splitting, closing and
//! moving between panes are tested on their own.

/// How the children of a split are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Side by side (split right).
    Row,
    /// One above the other (split down).
    Column,
}

/// A direction to move the focus to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// To the left.
    Left,
    /// To the right.
    Right,
    /// Above.
    Up,
    /// Below.
    Down,
}

/// Smallest share of a split a pane keeps when resized.
pub const MIN_SHARE: f32 = 0.1;

/// A pane, or a split of panes.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A session, by identifier.
    Leaf(String),
    /// Panes laid out along `axis`; `sizes` are their shares, summing to 1.
    Split {
        /// The direction of the split.
        axis: Axis,
        /// The panes, at least two.
        children: Vec<Node>,
        /// Their shares.
        sizes: Vec<f32>,
    },
}

/// A rectangle in the unit square: x, y, width, height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

const EPSILON: f32 = 1e-4;

impl Node {
    /// The sessions, in reading order.
    #[must_use]
    pub fn leaves(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect(&mut out);
        out
    }

    fn collect<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Node::Leaf(id) => out.push(id),
            Node::Split { children, .. } => children.iter().for_each(|c| c.collect(out)),
        }
    }

    /// Whether `id` is one of the panes.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        match self {
            Node::Leaf(leaf) => leaf == id,
            Node::Split { children, .. } => children.iter().any(|c| c.contains(id)),
        }
    }

    /// Opens `new` next to `target` (after it, along `axis`), halving the
    /// place of `target`. Returns whether `target` was found.
    pub fn split(&mut self, target: &str, new: &str, axis: Axis) -> bool {
        match self {
            Node::Leaf(id) if id == target => {
                *self = Node::Split {
                    axis,
                    children: vec![Node::Leaf(id.clone()), Node::Leaf(new.to_string())],
                    sizes: vec![0.5, 0.5],
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split {
                axis: own,
                children,
                sizes,
            } => {
                if *own == axis
                    && let Some(i) = children
                        .iter()
                        .position(|c| matches!(c, Node::Leaf(id) if id == target))
                {
                    let half = sizes[i] / 2.0;
                    sizes[i] = half;
                    sizes.insert(i + 1, half);
                    children.insert(i + 1, Node::Leaf(new.to_string()));
                    return true;
                }
                children.iter_mut().any(|c| c.split(target, new, axis))
            }
        }
    }

    /// Removes the pane `id`; its place goes to its neighbours. Returns
    /// `None` when it was the last pane (the tab closes), the tree
    /// otherwise (unchanged when `id` is not in it).
    #[must_use]
    pub fn remove(self, id: &str) -> Option<Node> {
        match self {
            Node::Leaf(leaf) if leaf == id => None,
            leaf @ Node::Leaf(_) => Some(leaf),
            Node::Split {
                axis,
                children,
                sizes,
            } => {
                let mut kept = Vec::with_capacity(children.len());
                let mut kept_sizes = Vec::with_capacity(children.len());
                for (child, size) in children.into_iter().zip(sizes) {
                    if let Some(child) = child.remove(id) {
                        kept.push(child);
                        kept_sizes.push(size);
                    }
                }
                match kept.len() {
                    0 => None,
                    1 => kept.pop(),
                    _ => {
                        let total: f32 = kept_sizes.iter().sum();
                        let sizes = kept_sizes.into_iter().map(|s| s / total).collect();
                        Some(Node::Split {
                            axis,
                            children: kept,
                            sizes,
                        })
                    }
                }
            }
        }
    }

    /// The rectangle of each pane in the unit square.
    #[must_use]
    pub fn rects(&self) -> Vec<(&str, Rect)> {
        let mut out = Vec::new();
        self.layout(
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            },
            &mut out,
        );
        out
    }

    fn layout<'a>(&'a self, r: Rect, out: &mut Vec<(&'a str, Rect)>) {
        match self {
            Node::Leaf(id) => out.push((id, r)),
            Node::Split {
                axis,
                children,
                sizes,
            } => {
                let mut offset = 0.0;
                for (child, size) in children.iter().zip(sizes) {
                    let rect = match axis {
                        Axis::Row => Rect {
                            x: r.x + offset * r.w,
                            w: size * r.w,
                            ..r
                        },
                        Axis::Column => Rect {
                            y: r.y + offset * r.h,
                            h: size * r.h,
                            ..r
                        },
                    };
                    child.layout(rect, out);
                    offset += size;
                }
            }
        }
    }

    /// The pane next to `from` in `direction`: the one touching it that
    /// overlaps it most.
    #[must_use]
    pub fn neighbour(&self, from: &str, direction: Direction) -> Option<String> {
        let rects = self.rects();
        let (_, a) = rects.iter().find(|(id, _)| *id == from)?;
        // Reversed: among equal overlaps, the first pane wins.
        rects
            .iter()
            .rev()
            .filter(|(id, _)| *id != from)
            .filter_map(|(id, b)| {
                let (touch, overlap) = match direction {
                    Direction::Left => ((b.x + b.w - a.x).abs(), span(a.y, a.h, b.y, b.h)),
                    Direction::Right => ((a.x + a.w - b.x).abs(), span(a.y, a.h, b.y, b.h)),
                    Direction::Up => ((b.y + b.h - a.y).abs(), span(a.x, a.w, b.x, b.w)),
                    Direction::Down => ((a.y + a.h - b.y).abs(), span(a.x, a.w, b.x, b.w)),
                };
                (touch < EPSILON && overlap > EPSILON).then_some((id, overlap))
            })
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(id, _)| (*id).to_string())
    }

    /// The split at `path` (indices of the children from the root).
    #[must_use]
    pub fn at(&self, path: &[usize]) -> Option<&Node> {
        match path.split_first() {
            None => Some(self),
            Some((i, rest)) => match self {
                Node::Split { children, .. } => children.get(*i)?.at(rest),
                Node::Leaf(_) => None,
            },
        }
    }

    /// Moves the border after child `index` of the split at `path` by
    /// `delta` (a share of the split), keeping each pane above
    /// [`MIN_SHARE`].
    pub fn resize(&mut self, path: &[usize], index: usize, delta: f32) {
        let node = match path.split_first() {
            None => self,
            Some((i, rest)) => {
                if let Node::Split { children, .. } = self
                    && let Some(child) = children.get_mut(*i)
                {
                    child.resize(rest, index, delta);
                }
                return;
            }
        };
        if let Node::Split { sizes, .. } = node
            && index + 1 < sizes.len()
        {
            let pair = sizes[index] + sizes[index + 1];
            let first =
                (sizes[index] + delta).clamp(MIN_SHARE.min(pair / 2.0), (pair - MIN_SHARE).max(pair / 2.0));
            sizes[index] = first;
            sizes[index + 1] = pair - first;
        }
    }
}

/// Length of the overlap of two segments.
fn span(a: f32, al: f32, b: f32, bl: f32) -> f32 {
    ((a + al).min(b + bl) - a.max(b)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(id: &str) -> Node {
        Node::Leaf(id.into())
    }

    #[test]
    fn split_then_split_again_in_the_same_direction_adds_a_sibling() {
        let mut n = leaf("a");
        assert!(n.split("a", "b", Axis::Row));
        assert!(n.split("b", "c", Axis::Row));
        assert_eq!(n.leaves(), ["a", "b", "c"]);
        let Node::Split { sizes, .. } = &n else { panic!() };
        assert_eq!(sizes, &[0.5, 0.25, 0.25]);
        assert!(!n.split("zzz", "d", Axis::Row));
    }

    #[test]
    fn splits_nest_across_directions() {
        let mut n = leaf("a");
        n.split("a", "b", Axis::Row);
        n.split("b", "c", Axis::Column);
        assert_eq!(n.leaves(), ["a", "b", "c"]);
        assert_eq!(n.neighbour("a", Direction::Right).as_deref(), Some("b"));
        assert_eq!(n.neighbour("b", Direction::Down).as_deref(), Some("c"));
        assert_eq!(n.neighbour("c", Direction::Up).as_deref(), Some("b"));
        assert_eq!(n.neighbour("c", Direction::Left).as_deref(), Some("a"));
        assert_eq!(n.neighbour("a", Direction::Left), None);
        assert_eq!(n.neighbour("a", Direction::Up), None);
    }

    #[test]
    fn removing_a_pane_collapses_its_split() {
        let mut n = leaf("a");
        n.split("a", "b", Axis::Row);
        n.split("b", "c", Axis::Column);
        let n = n.remove("c").unwrap();
        assert_eq!(n, {
            let mut m = leaf("a");
            m.split("a", "b", Axis::Row);
            m
        });
        let n = n.remove("a").unwrap();
        assert_eq!(n, leaf("b"));
        assert_eq!(n.clone().remove("nope"), Some(leaf("b")));
        assert_eq!(n.remove("b"), None);
    }

    #[test]
    fn removing_keeps_shares_summing_to_one() {
        let mut n = leaf("a");
        n.split("a", "b", Axis::Row);
        n.split("b", "c", Axis::Row);
        let n = n.remove("a").unwrap();
        let Node::Split { sizes, .. } = &n else { panic!() };
        assert!((sizes.iter().sum::<f32>() - 1.0).abs() < EPSILON);
        assert!((sizes[0] - 0.5).abs() < EPSILON);
    }

    #[test]
    fn resize_is_bounded() {
        let mut n = leaf("a");
        n.split("a", "b", Axis::Row);
        n.resize(&[], 0, 0.2);
        let Node::Split { sizes, .. } = &n else { panic!() };
        assert!((sizes[0] - 0.7).abs() < EPSILON);
        n.resize(&[], 0, 5.0);
        let Node::Split { sizes, .. } = &n else { panic!() };
        assert!((sizes[1] - MIN_SHARE).abs() < EPSILON);
        n.resize(&[], 0, -5.0);
        let Node::Split { sizes, .. } = &n else { panic!() };
        assert!((sizes[0] - MIN_SHARE).abs() < EPSILON);
    }

    #[test]
    fn resize_reaches_nested_splits() {
        let mut n = leaf("a");
        n.split("a", "b", Axis::Row);
        n.split("b", "c", Axis::Column);
        n.resize(&[1], 0, 0.1);
        let Some(Node::Split { sizes, axis, .. }) = n.at(&[1]) else {
            panic!()
        };
        assert_eq!(*axis, Axis::Column);
        assert!((sizes[0] - 0.6).abs() < EPSILON);
        assert!(n.contains("c") && !n.contains("d"));
    }
}
