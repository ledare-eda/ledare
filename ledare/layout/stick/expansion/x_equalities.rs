// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The refusal of columns that a `mirror_y` holds at one x while the text's
//! left-to-right orders, or the placed ends of the bands, hold them apart
//! ([`Expander::check_x_equalities`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use graph_rust_proto::ledare::routing::{correspondence::Transform, spatial_order::Direction};
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::Span;
use stick_frontend::variant::{Against, Bound, Id};

use super::Expander;
use super::classes::{Classes, Shared};

/// The classes of one x that a `MIRROR_Y` correspondence equates, each with
/// the last statement in the text that does.
type Equated = BTreeMap<String, Span>;

/// An order that puts one class strictly left of another, `to`, by an item
/// of each.
#[derive(Clone)]
struct StrictEdge {
    to: String,
    from_item: String,
    to_item: String,
    label: String,
}

/// The strict orders from each class.
type StrictEdges = BTreeMap<String, Vec<StrictEdge>>;

/// A band's end that a column stands before or after, as placed.
#[derive(Clone, Copy)]
struct BoundEnd {
    column: Id,
    band: Id,
    /// Whether it is the band's left end.
    left: bool,
    x: i64,
}

/// Of each class of one x, the placed ends of the bands that its items stand
/// beside.
#[derive(Default)]
struct BandEnds {
    /// Those written before its items.
    before: BTreeMap<String, Vec<BoundEnd>>,
    /// Those written after its items.
    after: BTreeMap<String, Vec<BoundEnd>>,
}

/// Classes that strict orders lead around, back to the first.
struct Cycle {
    classes: Vec<String>,
    /// The order that leads back to the first.
    closing: StrictEdge,
}

/// The span written last among `spans`.
fn last_written(spans: impl IntoIterator<Item = Option<Span>>) -> Option<Span> {
    spans.into_iter().flatten().max_by_key(|s| (s.start, s.end))
}

/// The first shortest cycle of `edges` through `root`.
fn cycle_through(root: &str, edges: &StrictEdges) -> Option<Cycle> {
    let mut prev: BTreeMap<String, String> = BTreeMap::new();
    let mut queue: VecDeque<String> = [root.to_string()].into();
    while let Some(curr) = queue.pop_front() {
        for edge in edges.get(&curr).into_iter().flatten() {
            if edge.to == root {
                let mut classes = vec![root.to_string()];
                let mut cur = curr;
                while cur != root {
                    let before = prev.get(&cur).expect("BFS parent").clone();
                    classes.push(cur);
                    cur = before;
                }
                return Some(Cycle {
                    classes,
                    closing: edge.clone(),
                });
            }
            if !prev.contains_key(&edge.to) {
                prev.insert(edge.to.clone(), curr.clone());
                queue.push_back(edge.to.clone());
            }
        }
    }
    None
}

/// The classes that `start` stands left of or at, along 0 or more strict
/// `edges`, each with the last statement that equates a class on the way,
/// if any does.
fn reached(start: &str, edges: &StrictEdges, equated: &Equated) -> BTreeMap<String, Option<Span>> {
    let mut visited: BTreeMap<String, Option<Span>> = BTreeMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    visited.insert(start.to_string(), equated.get(start).copied());
    queue.push_back(start.to_string());
    while let Some(curr) = queue.pop_front() {
        let cur_span = visited[&curr];
        for edge in edges.get(&curr).into_iter().flatten() {
            let next_span = last_written([cur_span, equated.get(&edge.to).copied()]);
            let better = match visited.get(&edge.to) {
                None => true,
                Some(None) => next_span.is_some(),
                Some(Some(_)) => false,
            };
            if better {
                visited.insert(edge.to.clone(), next_span);
                queue.push_back(edge.to.clone());
            }
        }
    }
    visited
}

impl Expander<'_> {
    /// Checks that the x-equality groups formed by all emitted `MIRROR_Y`
    /// correspondences and vertical segments have no contradiction with
    /// emitted `LEFT_TO_RIGHT` orders (including transitive chains across
    /// statements and orders on placed pins' layers) or with placed band ends
    /// (`Bound::End`, per emitted column run/node).
    pub(super) fn check_x_equalities(&mut self) {
        let mut classes = Classes::of_graph(&self.graph, Shared::X, []);
        let equated = self.equate_mirrored(&mut classes);
        if equated.is_empty() {
            return;
        }
        let edges = self.strict_edges(&mut classes);
        let mut failures = self.equated_cycles(&equated, &edges);
        let ends = self.band_ends(&mut classes);
        failures.extend(self.equated_ends(&equated, &edges, &ends));
        for (span, message) in failures {
            self.fail(span, message);
        }
    }

    /// Unites in `classes` what the emitted `MIRROR_Y` correspondences equate
    /// x across, their pairs, and gives the classes that they equate.
    fn equate_mirrored(&self, classes: &mut Classes) -> Equated {
        let corr_spans: BTreeMap<&str, Span> = self
            .correspondences
            .iter()
            .map(|o| {
                (
                    o.name.as_str(),
                    Span {
                        start: o.start,
                        end: o.end,
                    },
                )
            })
            .collect();
        // Uniting two classes takes the entries of both, so each key stays the
        // name of its class.
        let mut eq_spans: Equated = BTreeMap::new();
        for c in &self.graph.correspondences {
            if c.transform.as_known() != Some(Transform::MIRROR_Y) {
                continue;
            }
            let span = corr_spans.get(c.name.as_str()).copied().unwrap_or_default();
            for pair in &c.pairs {
                if pair.first == pair.second
                    || !classes.contains(&pair.first)
                    || !classes.contains(&pair.second)
                {
                    continue;
                }
                let prev_a = eq_spans.remove(&classes.class(&pair.first));
                let prev_b = eq_spans.remove(&classes.class(&pair.second));
                let (root, merged) = classes.unite(&pair.first, &pair.second);
                if merged || prev_a.is_some() || prev_b.is_some() {
                    let best = last_written([prev_a, prev_b, Some(span)]).unwrap_or(span);
                    eq_spans.insert(root, best);
                }
            }
        }
        eq_spans
    }

    /// The strict `LEFT_TO_RIGHT` orders between classes of one x.
    fn strict_edges(&self, classes: &mut Classes) -> StrictEdges {
        let mut adj: StrictEdges = BTreeMap::new();
        for order in &self.graph.orders {
            if order.direction.as_known() != Some(Direction::LEFT_TO_RIGHT)
                || order.items.len() != 2
            {
                continue;
            }
            let (u, v) = (&order.items[0], &order.items[1]);
            if !classes.contains(u) || !classes.contains(v) {
                continue;
            }
            let label = if order.label.is_empty() {
                order.name.clone()
            } else {
                order.label.clone()
            };
            adj.entry(classes.class(u)).or_default().push(StrictEdge {
                to: classes.class(v),
                from_item: u.clone(),
                to_item: v.clone(),
                label,
            });
        }
        adj
    }

    /// The refusals of the strict orders' cycles through an equated class,
    /// each cycle once, at the last statement that equates a class of it.
    fn equated_cycles(&self, equated: &Equated, edges: &StrictEdges) -> Vec<(Span, String)> {
        // Each emitted column item's column, for human-readable names.
        let mut col_of_item: BTreeMap<&str, Id> = BTreeMap::new();
        for (&col, made) in &self.columns_made {
            for (node, _) in &made.chain {
                col_of_item.insert(node, col);
            }
            for (piece, _) in &made.pieces {
                col_of_item.insert(piece, col);
            }
        }
        let item_name = |item: &str| -> String {
            col_of_item
                .get(item)
                .map(|&id| self.variant.name(id))
                .unwrap_or_else(|| format!("`{item}`"))
        };
        let mut failures: Vec<(Span, String)> = Vec::new();
        let mut reported: BTreeSet<String> = BTreeSet::new();
        for (root, &root_span) in equated {
            if reported.contains(root) {
                continue;
            }
            let Some(cycle) = cycle_through(root, edges) else {
                continue;
            };
            let mut span = root_span;
            for c in &cycle.classes {
                if let Some(&s) = equated.get(c) {
                    reported.insert(c.clone());
                    span = last_written([Some(span), Some(s)]).unwrap_or(span);
                }
            }
            let edge = &cycle.closing;
            let message = format!(
                "{} and {} are held at equal x by `mirror_y`, which conflicts with the \
                 left-to-right order `{}` placing {} left of {}",
                item_name(&edge.from_item),
                item_name(&edge.to_item),
                edge.label,
                item_name(&edge.from_item),
                item_name(&edge.to_item),
            );
            failures.push((span, message));
        }
        failures
    }

    /// The placed ends of the bands that each class of one x stands before
    /// and after (`Bound::End`), per emitted column run/node.
    fn band_ends(&self, classes: &mut Classes) -> BandEnds {
        let mut ends = BandEnds::default();
        for bound in &self.variant.bound {
            let Bound::End {
                column,
                band,
                against,
            } = bound
            else {
                continue;
            };
            let row = self.lines.band(*band);
            let name = self.variant.thing(row).label.clone().unwrap_or_default();
            let Some(rect) = self
                .placed
                .object(&name, Role::BOUND)
                .and_then(|o| o.rect.as_option())
            else {
                continue;
            };
            let end = |left: bool, x: i64| BoundEnd {
                column: *column,
                band: *band,
                left,
                x,
            };
            let (left, right) = (end(true, rect.x0), end(false, rect.x1));
            for item in self.end_items(*column, *band) {
                if !classes.contains(&item.name) {
                    continue;
                }
                let cls = classes.class(&item.name);
                match against {
                    Against::Left => ends.after.entry(cls).or_default().extend([left, right]),
                    Against::Within => {
                        ends.before.entry(cls.clone()).or_default().push(left);
                        ends.after.entry(cls).or_default().push(right);
                    }
                    Against::Right => ends.before.entry(cls).or_default().extend([left, right]),
                }
            }
        }
        ends
    }

    /// The refusals of the band ends that leave no x for an equated class,
    /// checked within each class and along the strict orders from it, each
    /// two columns once.
    fn equated_ends(
        &self,
        equated: &Equated,
        edges: &StrictEdges,
        ends: &BandEnds,
    ) -> Vec<(Span, String)> {
        let mut failures: Vec<(Span, String)> = Vec::new();
        let mut reported: BTreeSet<(Id, Id)> = BTreeSet::new();
        for (c1, befores) in &ends.before {
            let Some(first) = befores.iter().max_by_key(|e| e.x) else {
                continue;
            };
            for (c2, eq_span) in reached(c1, edges, equated) {
                let Some(span) = eq_span else {
                    continue;
                };
                let Some(second) = ends
                    .after
                    .get(&c2)
                    .and_then(|afters| afters.iter().min_by_key(|e| e.x))
                else {
                    continue;
                };
                if first.x < second.x {
                    continue;
                }
                // Skip single-column failures already reported by ends_as_placed.
                if first.column == second.column && *c1 == c2 {
                    continue;
                }
                let pair_key = (
                    first.column.min(second.column),
                    first.column.max(second.column),
                );
                if !reported.insert(pair_key) {
                    continue;
                }
                failures.push((span, self.no_place(first, second, *c1 == c2)));
            }
        }
        failures
    }

    /// Why no place lies for the column that is written after the end
    /// `first` and the one before the end `second`, `one` where the two
    /// stand at one x, else the first at or left of the second.
    fn no_place(&self, first: &BoundEnd, second: &BoundEnd, one: bool) -> String {
        let end_words = |end: &BoundEnd| {
            format!(
                "{}'s {} end",
                self.variant.name(end.band),
                if end.left { "left" } else { "right" }
            )
        };
        let (after_col, before_col) = (first.column, second.column);
        if one {
            format!(
                "{} and {} are held at one x by `mirror_y`, but {} is written after {} and {} \
                 before {}, and the rows place {} at or right of {}, so that no place lies between \
                 them",
                self.variant.name(after_col),
                self.variant.name(before_col),
                self.variant.name(after_col),
                end_words(first),
                self.variant.name(before_col),
                end_words(second),
                end_words(first),
                end_words(second),
            )
        } else {
            format!(
                "{} (written after {}) is forced at or left of {} (written before {}) by \
                 `mirror_y` and the left-to-right order, but the rows place {} at or right of {}, \
                 so that no place lies between them",
                self.variant.name(after_col),
                end_words(first),
                self.variant.name(before_col),
                end_words(second),
                end_words(first),
                end_words(second),
            )
        }
    }
}

#[cfg(test)]
#[path = "x_equalities_tests.rs"]
mod tests;
