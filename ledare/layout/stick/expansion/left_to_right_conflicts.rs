// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The refusal of `left_to_right` statements that contradict the left-to-right
//! orders that the text binds, or each other
//! ([`Expander::check_left_to_right_conflicts`]).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use graph_rust_proto::ledare::routing::segment::Direction as SegmentDir;
use stick_frontend::Span;

use super::Expander;
use super::classes::{Classes, Shared};

/// What stands at one x, or a side of an object, between which the orders
/// run left to right.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum XNode {
    Run(String),
    ObjLeft(String),
    ObjRight(String),
}

/// What puts one [`XNode`] left of another.
#[derive(Clone)]
enum EdgeKind {
    Bound(String),
    ObjSpan,
    Explicit { range: Span, text: String },
}

/// Of each [`XNode`], those that it is left of, and why.
#[derive(Default)]
struct LeftOf(BTreeMap<XNode, Vec<(XNode, EdgeKind)>>);

/// The statements and the bound orders on a cycle.
struct Cycle {
    /// The statements, each once, in the order of the text.
    statements: Vec<(Span, String)>,
    /// The bound orders, by their labels, each once.
    bounds: Vec<String>,
}

impl LeftOf {
    fn add(&mut self, from: XNode, to: XNode, kind: EdgeKind) {
        self.0.entry(from).or_default().push((to, kind));
    }

    /// The first shortest cycle that a statement `text` at `range`, which
    /// puts `from` left of `to`, closes: a way from `to` back to `from`.
    fn cycle(&self, from: &XNode, to: &XNode, range: Span, text: &str) -> Option<Cycle> {
        let prev = self.way(to, from)?;
        // A list of three items or more may put several of them on a cycle,
        // each two by a text of its own.
        let mut stmts: BTreeMap<(u32, u32, String), (Span, String)> = BTreeMap::new();
        let key = |range: Span, text: &str| (range.start, range.end, text.to_string());
        stmts.insert(key(range, text), (range, text.to_string()));
        let mut bounds: Vec<String> = Vec::new();
        let mut cur = from.clone();
        while cur != *to {
            let (p, kind) = prev.get(&cur).expect("BFS parent").clone();
            match kind {
                EdgeKind::Explicit {
                    range: er,
                    text: et,
                } => {
                    stmts.entry(key(er, &et)).or_insert((er, et));
                }
                EdgeKind::Bound(label) => {
                    if !bounds.contains(&label) {
                        bounds.push(label);
                    }
                }
                EdgeKind::ObjSpan => {}
            }
            cur = p;
        }
        Some(Cycle {
            statements: stmts.into_values().collect(),
            bounds,
        })
    }

    /// The first shortest way from `start` to `goal`, two nodes: of each
    /// node that the search reached, the one before it and why it is left
    /// of it. None where `start` isn't left of `goal`.
    fn way(&self, start: &XNode, goal: &XNode) -> Option<BTreeMap<XNode, (XNode, EdgeKind)>> {
        let mut prev: BTreeMap<XNode, (XNode, EdgeKind)> = BTreeMap::new();
        let mut seen: BTreeSet<XNode> = [start.clone()].into();
        let mut queue: VecDeque<XNode> = VecDeque::new();
        queue.push_back(start.clone());
        while let Some(cur) = queue.pop_front() {
            for (nxt, kind) in self.0.get(&cur).into_iter().flatten() {
                if *nxt == *goal {
                    prev.insert(nxt.clone(), (cur.clone(), kind.clone()));
                    return Some(prev);
                }
                if seen.insert(nxt.clone()) {
                    prev.insert(nxt.clone(), (cur.clone(), kind.clone()));
                    queue.push_back(nxt.clone());
                }
            }
        }
        None
    }
}

impl Cycle {
    /// What is said of the cycle, at each of its statements.
    fn refusals(&self) -> Vec<(Span, String)> {
        let Cycle { statements, bounds } = self;
        if let [(range, text)] = &statements[..]
            && !bounds.is_empty()
        {
            let said = format!(
                "`{text}` contradicts the bound left-to-right order `{}` on the same vertical \
                 runs: this statement is against the written order",
                bounds[0]
            );
            return vec![(*range, said)];
        }
        (statements.iter().enumerate())
            .map(|(i, (range, text))| {
                let others: Vec<String> = statements
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .map(|(_, (_, ot))| format!("`{ot}`"))
                    .collect();
                let message = if bounds.is_empty() {
                    format!(
                        "`{text}` together with {} forms a contradictory left-to-right cycle on \
                         the same vertical runs",
                        others.join(", ")
                    )
                } else {
                    let bound_words: Vec<String> =
                        bounds.iter().map(|b| format!("`{b}`")).collect();
                    let noun = if bounds.len() == 1 { "order" } else { "orders" };
                    format!(
                        "`{text}` together with {} forms a left-to-right cycle against the bound \
                         {noun} {} on the same vertical runs",
                        others.join(", "),
                        bound_words.join(", ")
                    )
                };
                (*range, message)
            })
            .collect()
    }
}

impl Expander<'_> {
    /// Catches any `left_to_right` statement that emits a `LEFT_TO_RIGHT`
    /// order contradicting the bound `LEFT_TO_RIGHT` orders (or horizontal
    /// wire/strap segments) on the same vertical runs, reporting the conflict
    /// at the authored statement. Complements the front end for columns whose
    /// run membership or cell-pin layers are only settled during expansion.
    pub(super) fn check_left_to_right_conflicts(
        &mut self,
        bound_l2r: &[(String, String, String)],
        explicit_l2r: &[(String, String, Span, String)],
    ) {
        if explicit_l2r.is_empty() {
            return;
        }
        let mut classes = Classes::of_graph(&self.graph, Shared::X, []);
        let mut left_of = self.bound_left_of(&mut classes, bound_l2r);
        let mut reported: BTreeSet<Span> = BTreeSet::new();
        let mut failures: Vec<(Span, String)> = Vec::new();
        let mut explicit_edges: Vec<(XNode, XNode, Span, &str)> = Vec::new();
        for (u, v, range, text) in explicit_l2r {
            if !classes.contains(u) || !classes.contains(v) {
                continue;
            }
            let ru = XNode::Run(classes.class(u));
            let rv = XNode::Run(classes.class(v));
            if ru == rv {
                if reported.insert(*range) {
                    failures.push((
                        *range,
                        format!(
                            "`{text}` orders two items on the same vertical run (`{u}` and `{v}`): \
                             this statement contradicts its vertical run"
                        ),
                    ));
                }
                continue;
            }
            let explicit = EdgeKind::Explicit {
                range: *range,
                text: text.clone(),
            };
            left_of.add(ru.clone(), rv.clone(), explicit);
            explicit_edges.push((ru, rv, *range, text));
        }
        // Find cycles in the combined graph of bound and explicit left-to-right
        // orders, reporting every authored statement on each cycle.
        for (ru, rv, range, text) in &explicit_edges {
            if reported.contains(range) {
                continue;
            }
            let Some(cycle) = left_of.cycle(ru, rv, *range, text) else {
                continue;
            };
            reported.extend(cycle.statements.iter().map(|(s, _)| *s));
            failures.extend(cycle.refusals());
        }
        for (range, message) in failures {
            self.fail(range, message);
        }
    }

    /// What the text puts left of what, before its `left_to_right` statements: the
    /// orders `bound_l2r`, two items and a label each; what stands within an
    /// object, between its sides; and the ends of each horizontal segment.
    fn bound_left_of(
        &self,
        classes: &mut Classes,
        bound_l2r: &[(String, String, String)],
    ) -> LeftOf {
        let mut left_of = LeftOf::default();
        let mut objs: BTreeSet<String> = BTreeSet::new();
        for (u, v, label) in bound_l2r {
            let (from, to) = match (classes.contains(u), classes.contains(v)) {
                (true, true) => (XNode::Run(classes.class(u)), XNode::Run(classes.class(v))),
                (true, false) => {
                    objs.insert(v.clone());
                    (XNode::Run(classes.class(u)), XNode::ObjLeft(v.clone()))
                }
                (false, true) => {
                    objs.insert(u.clone());
                    (XNode::ObjRight(u.clone()), XNode::Run(classes.class(v)))
                }
                (false, false) => continue,
            };
            left_of.add(from, to, EdgeKind::Bound(label.clone()));
        }
        for w in &self.graph.withins {
            if classes.contains(&w.item) {
                let rc = XNode::Run(classes.class(&w.item));
                let label = if w.label.is_empty() {
                    w.name.clone()
                } else {
                    w.label.clone()
                };
                objs.insert(w.object.clone());
                left_of.add(
                    XNode::ObjLeft(w.object.clone()),
                    rc.clone(),
                    EdgeKind::Bound(label.clone()),
                );
                left_of.add(
                    rc,
                    XNode::ObjRight(w.object.clone()),
                    EdgeKind::Bound(label),
                );
            }
        }
        for obj in objs {
            left_of.add(
                XNode::ObjLeft(obj.clone()),
                XNode::ObjRight(obj),
                EdgeKind::ObjSpan,
            );
        }
        for seg in &self.graph.segments {
            let (left, right) = match seg.direction.as_known() {
                Some(SegmentDir::RIGHT) => (&seg.start, &seg.end),
                Some(SegmentDir::LEFT) => (&seg.end, &seg.start),
                _ => continue,
            };
            if classes.contains(left) && classes.contains(right) {
                left_of.add(
                    XNode::Run(classes.class(left)),
                    XNode::Run(classes.class(right)),
                    EdgeKind::Bound(seg.name.clone()),
                );
            }
        }
        left_of
    }
}

#[cfg(test)]
#[path = "left_to_right_conflicts_tests.rs"]
mod tests;
