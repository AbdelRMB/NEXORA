//! The graph of the history: the column of each commit and the lines that
//! join it to its parents, computed from the parents alone. The commits
//! must come children first (`git log --date-order`).

use std::collections::HashSet;

use crate::log::Commit;

/// A line of the graph in one row: its column and its colour number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lane {
    /// Column, from 0.
    pub column: usize,
    /// Number of the line, in order of appearance: a line keeps it from
    /// one row to the next.
    pub color: usize,
}

/// What is drawn beside one commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphRow {
    /// The commit itself.
    pub node: Lane,
    /// Lines that come from the row above and end on the commit.
    pub from_above: Vec<Lane>,
    /// Lines that leave the commit for its parents, below.
    pub to_below: Vec<Lane>,
    /// Lines that go past the commit.
    pub passing: Vec<Lane>,
}

impl GraphRow {
    /// How many columns the row uses.
    #[must_use]
    pub fn width(&self) -> usize {
        self.from_above
            .iter()
            .chain(&self.to_below)
            .chain(&self.passing)
            .chain([&self.node])
            .map(|l| l.column + 1)
            .max()
            .unwrap_or(1)
    }
}

/// A column in use: the commit its line goes to.
struct Waiting<'a> {
    hash: &'a str,
    color: usize,
}

/// The first free column.
fn free(lanes: &mut Vec<Option<Waiting<'_>>>) -> usize {
    lanes.iter().position(Option::is_none).unwrap_or_else(|| {
        lanes.push(None);
        lanes.len() - 1
    })
}

/// The lines related to the commit `hash`: those of the commits it comes
/// from and of those that come from it, by their colour number. Empty when
/// it is not among `commits`, whose rows are `rows`.
#[must_use]
pub fn kin(commits: &[Commit], rows: &[GraphRow], hash: &str) -> HashSet<usize> {
    let Some(at) = commits.iter().position(|c| c.hash == hash) else {
        return HashSet::new();
    };
    // Children first: its descendants are above, its ancestors below.
    let mut below: HashSet<&str> = HashSet::from([hash]);
    let mut related = vec![false; commits.len()];
    for (i, commit) in commits.iter().enumerate().skip(at) {
        if below.contains(commit.hash.as_str()) {
            related[i] = true;
            below.extend(commit.parents.iter().map(String::as_str));
        }
    }
    let mut above: HashSet<&str> = HashSet::from([hash]);
    for (i, commit) in commits.iter().enumerate().take(at).rev() {
        if commit.parents.iter().any(|p| above.contains(p.as_str())) {
            related[i] = true;
            above.insert(&commit.hash);
        }
    }
    let nodes = rows.iter().zip(related).filter(|(_, related)| *related);
    nodes.map(|(row, _)| row.node.color).collect()
}

/// One row per commit. A line stays in its column until it ends, so that
/// nothing moves when the next page is added. With `first_parent`, a merge
/// has only the line of its first parent: the others were not read.
#[must_use]
pub fn graph(commits: &[Commit], first_parent: bool) -> Vec<GraphRow> {
    let mut lanes: Vec<Option<Waiting<'_>>> = Vec::new();
    let mut colors = 0;
    let mut next_color = || {
        colors += 1;
        colors - 1
    };
    let mut rows = Vec::with_capacity(commits.len());
    for commit in commits {
        let mut from_above = Vec::new();
        let mut passing = Vec::new();
        for (column, slot) in lanes.iter_mut().enumerate() {
            let Some(waiting) = slot else { continue };
            let lane = Lane {
                column,
                color: waiting.color,
            };
            if waiting.hash == commit.hash {
                from_above.push(lane);
                *slot = None;
            } else {
                passing.push(lane);
            }
        }
        // The leftmost line that ends here, or a new one: a branch head.
        let node = from_above.first().copied().unwrap_or_else(|| Lane {
            column: free(&mut lanes),
            color: next_color(),
        });
        let mut to_below: Vec<Lane> = Vec::new();
        let parents = if first_parent { 1 } else { usize::MAX };
        for (i, parent) in commit.parents.iter().take(parents).enumerate() {
            if i == 0 {
                // The first parent follows in the same column.
                lanes[node.column] = Some(Waiting {
                    hash: parent,
                    color: node.color,
                });
                to_below.push(node);
                continue;
            }
            let known = lanes.iter().enumerate().find_map(|(column, slot)| {
                slot.as_ref().filter(|w| w.hash == parent).map(|w| Lane {
                    column,
                    color: w.color,
                })
            });
            let lane = known.unwrap_or_else(|| {
                let lane = Lane {
                    column: free(&mut lanes),
                    color: next_color(),
                };
                lanes[lane.column] = Some(Waiting {
                    hash: parent,
                    color: lane.color,
                });
                lane
            });
            if !to_below.contains(&lane) {
                to_below.push(lane);
            }
        }
        rows.push(GraphRow {
            node,
            from_above,
            to_below,
            passing,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::{GraphRow, graph, kin};
    use crate::log::Commit;

    /// Commits written `hash parent parent…`, newest first.
    fn rows(list: &[&str]) -> Vec<GraphRow> {
        let commits: Vec<Commit> = list
            .iter()
            .map(|line| {
                let mut words = line.split(' ').map(str::to_string);
                Commit {
                    hash: words.next().unwrap(),
                    parents: words.collect(),
                    ..Commit::default()
                }
            })
            .collect();
        graph(&commits, false)
    }

    fn columns(rows: &[GraphRow]) -> Vec<usize> {
        rows.iter().map(|r| r.node.column).collect()
    }

    #[test]
    fn a_straight_history_uses_one_column() {
        let r = rows(&["c b", "b a", "a"]);
        assert_eq!(columns(&r), vec![0, 0, 0]);
        assert!(r[0].from_above.is_empty(), "nothing above the head");
        assert!(r[2].to_below.is_empty(), "nothing below the first commit");
        assert!(r.iter().all(|r| r.width() == 1 && r.node.color == 0));
    }

    #[test]
    fn a_merge_opens_a_column_closed_where_the_branch_started() {
        let r = rows(&["m b t", "t a", "b a", "a"]);
        assert_eq!(columns(&r), vec![0, 1, 0, 0]);
        assert_eq!(r[0].to_below.len(), 2);
        assert_eq!(r[1].passing.len(), 1);
        assert_eq!(r[3].from_above.len(), 2, "both lines end on a");
        assert_eq!(r[3].width(), 2);
        assert_ne!(r[1].node.color, r[2].node.color);
    }

    #[test]
    fn a_free_column_is_used_again() {
        let r = rows(&["x a", "y a", "a z", "w z", "z"]);
        assert_eq!(columns(&r), vec![0, 1, 0, 1, 0]);
        assert_ne!(r[1].node.color, r[3].node.color, "another line");
    }

    #[test]
    fn a_merge_joins_a_line_already_there() {
        // t is the head of a branch shown before the merge of it.
        let r = rows(&["n t", "m b t", "t a", "b a", "a"]);
        assert_eq!(columns(&r), vec![0, 1, 0, 1, 0]);
        assert_eq!(r[1].to_below[1].column, 0);
        assert_eq!(r[1].passing[0].column, 0);
        assert_eq!(r.iter().map(GraphRow::width).max(), Some(2));
    }

    #[test]
    fn a_longer_list_starts_the_same() {
        let all = ["m b t", "t a", "b a", "a z", "z"];
        assert_eq!(rows(&all)[..3], rows(&all[..3])[..]);
    }

    #[test]
    fn a_parent_given_twice_is_one_line() {
        assert_eq!(rows(&["m a a", "a"])[0].to_below.len(), 1);
    }

    fn commits(list: &[&str]) -> Vec<Commit> {
        list.iter()
            .map(|line| {
                let mut words = line.split(' ').map(str::to_string);
                Commit {
                    hash: words.next().unwrap(),
                    parents: words.collect(),
                    ..Commit::default()
                }
            })
            .collect()
    }

    #[test]
    fn only_the_first_parent_is_followed_when_asked() {
        let commits = commits(&["m a b", "a r", "r"]);
        assert_eq!(graph(&commits, false)[0].width(), 2);
        assert!(graph(&commits, true).iter().all(|r| r.width() == 1));
    }

    #[test]
    fn a_commit_is_related_to_what_it_comes_from_and_leads_to() {
        // `x` and `y` leave `r`; `m` merges `x` in the main line.
        let commits = commits(&["y1 r", "m a x1", "x1 r", "a r", "r"]);
        let rows = graph(&commits, false);
        let line = |i: usize| rows[i].node.color;
        let of_x = kin(&commits, &rows, "x1");
        assert!(of_x.contains(&line(1)) && of_x.contains(&line(2)));
        assert_eq!(of_x.contains(&line(0)), line(0) == line(4));
        assert!(kin(&commits, &rows, "gone").is_empty());
    }
}
