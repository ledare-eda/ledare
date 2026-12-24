// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The columns of a run whose side of some of its sets is open (stick_format.md,
//! "Where the joins stand"): each lands on the run by its via (`Via.on`),
//! anywhere between what holds it on either side ([`Bound`]), which the
//! lowering chooses.
//!
//! What holds one is the nearest of the stops that stand on that side of it: a
//! column on its own, which parts the run, an end of the run's, or the outermost
//! contact there of the sets that it is held beyond, next to which a junction of
//! the run's stands, so that the column stands beside the contact, on none of it,
//! as one on its own does. Where nothing holds it on a side, the run has a free
//! end there, a junction beyond its outermost stop that nothing holds
//! (`Ends::free`): the run goes on from the stop to it, as far as the column
//! takes it, and the wire length draws it in to the outermost of the two, or as
//! far past them as the layer's least area needs. A piece has a positive length,
//! so that where the column stands among the contacts, the run stands a grid step
//! past the outermost one, within its via's pad.
//!
//! An open column parts none of the run's contacts, so that two rows' contacts
//! that face each other pair as on a run without it (pairs.rs); their
//! construction's vias land between the run's stops, or its free end.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::{Edge, Half, Id, Sides, SymmetryKind};

use super::super::stations::node_junction;
use super::ends::Ends;
use super::nodes::ContactNode;
use super::{Expander, Made, Plan, Run, Stop, middle};

/// A column that lands on a run where its side is open, by its via, with the
/// nodes of the stops held next to it on its left and on its right.
pub(super) struct Beside {
    pub via: Id,
    pub left: Option<String>,
    pub right: Option<String>,
}

/// What holds an open column on one side.
pub(super) enum Bound {
    /// A stop of the run, by its node.
    Stop(String),
    /// A contact that it stands beside, by its index among what the run takes.
    Contact(usize),
    /// Nothing but the end of the run.
    End,
}

/// An open column, by its via, with what holds it on its left and on its right.
pub(super) struct Bounded {
    pub via: Id,
    pub left: Bound,
    pub right: Bound,
}

/// On which sides of a run, its left and its right, one of `columns` stands with
/// nothing to hold it, where the run runs on to no edge.
pub(super) fn unheld(run: &Run, columns: &[Bounded]) -> [bool; 2] {
    [Edge::Left, Edge::Right].map(|edge| {
        !run.to.contains(&edge)
            && columns.iter().any(|c| {
                let bound = if edge == Edge::Left {
                    &c.left
                } else {
                    &c.right
                };
                matches!(bound, Bound::End)
            })
    })
}

/// The free ends of a run that nothing holds, and the vias that stand on the run,
/// by which a symmetry statement's image of it is found.
pub(in super::super) struct OpenEnds {
    ends: [Option<String>; 2],
    on: BTreeSet<String>,
}

/// The columns that stand on a run among its sets, each two that the order of
/// `columns` holds, which the run's pieces order none of.
pub(in super::super) struct Landings {
    pub layer: String,
    pub line: Id,
    /// The run, in the diagram's words.
    pub words: String,
    /// The column left of the other, and the other.
    pub pairs: Vec<(Id, Id)>,
}

impl Expander<'_> {
    /// What holds each of `columns` on the run of `plan`; `None` where the rows
    /// place a set that one stands left of at or left of one that it stands right
    /// of, which is refused.
    pub(super) fn bounded(&mut self, plan: &Plan, columns: Vec<Beside>) -> Option<Vec<Bounded>> {
        let takes = &plan.takes;
        let x = |k: usize| middle(&takes.taken[k]);
        let mut found = Vec::new();
        for Beside { via, left, right } in columns {
            let sides = takes.run.sides.get(&via);
            let group = takes.group_of_column(via);
            // The contacts of the sets on a side of it that no stop on its own
            // parts from it.
            let held = |of: fn(&Sides) -> &Vec<_>| -> Vec<usize> {
                takes
                    .occurrences()
                    .filter(|(t, _)| sides.is_some_and(|s| of(s).contains(&t.range)))
                    .filter(|(t, _)| takes.group_of(t) == group)
                    .map(|(_, k)| k)
                    .collect()
            };
            let last = held(|s| &s.right_of).into_iter().max_by_key(|&k| x(k));
            let first = held(|s| &s.left_of).into_iter().min_by_key(|&k| x(k));
            if let (Some(last), Some(first)) = (last, first)
                && x(first) <= x(last)
            {
                let column = self.variant.name(self.variant.via(via).column);
                let set = |k: usize| &takes.taken[k].set;
                let message = format!(
                    "the rows place {} at or left of {}, but {column} stands right of the latter \
                     and left of the former on {}",
                    set(first),
                    set(last),
                    takes.run.words
                );
                self.fail(takes.taken[first].range, message);
                return None;
            }
            let bound = |contact: Option<usize>, stop: Option<String>| match (contact, stop) {
                (Some(k), _) => Bound::Contact(k),
                (None, Some(node)) => Bound::Stop(node),
                (None, None) => Bound::End,
            };
            found.push(Bounded {
                via,
                left: bound(last, left),
                right: bound(first, right),
            });
        }
        Some(found)
    }

    /// The nodes that each of `columns` lands between on the run of `plan`, whose
    /// stops are `stops`: of one that stands beside a contact, a junction that it
    /// makes next to the contact's stop, at its place in `anchors` where a
    /// construction joins it, else its node in `nodes`.
    pub(super) fn landings_beside(
        &mut self,
        plan: &Plan,
        nodes: &[ContactNode],
        columns: Vec<Bounded>,
        anchors: &BTreeMap<usize, String>,
        stops: &mut Vec<Stop>,
    ) -> Vec<(Id, String, String)> {
        let mut beside: BTreeMap<(usize, Half), String> = BTreeMap::new();
        let mut found = Vec::new();
        for Bounded { via, left, right } in columns {
            let mut node = |bound: Bound, side: Half| match bound {
                Bound::Stop(node) => Some(node),
                Bound::End => match side {
                    Half::Left => stops.first(),
                    Half::Right => stops.last(),
                }
                .map(|stop| stop.node.clone()),
                Bound::Contact(k) => {
                    if let Some(node) = beside.get(&(k, side)) {
                        return Some(node.clone());
                    }
                    let own = anchors.get(&k).or_else(|| nodes[k].node())?;
                    let at = stops
                        .iter()
                        .position(|s| s.node == *own || s.rail == Some(k))?;
                    let stop = self.beside_contact(plan, k, side)?;
                    let node = stop.node.clone();
                    // Right of the contact that it stands right of.
                    stops.insert(at + usize::from(side == Half::Left), stop);
                    beside.insert((k, side), node.clone());
                    Some(node)
                }
            };
            if let (Some(left), Some(right)) = (node(left, Half::Left), node(right, Half::Right)) {
                found.push((via, left, right));
            }
        }
        found
    }

    /// Makes the junction of the run of `plan` next to contact `k`, which holds
    /// an open column on its `side` beside it; `None` where its name is refused.
    fn beside_contact(&mut self, plan: &Plan, k: usize, side: Half) -> Option<Stop> {
        let run = plan.takes.run;
        let t = &plan.takes.taken[k];
        let word = match side {
            Half::Left => "right_of",
            Half::Right => "left_of",
        };
        let key = format!("{}.{word}", t.contact.name);
        let node = format!("{}/{key}", run.name);
        if !self.claim(&node, t.range) {
            return None;
        }
        let what = format!(
            "the place on {} next to one of {}, beside which a column of it stands",
            run.words, t.set
        );
        self.node(node_junction(&node, &run.layer), &node, t.range, what);
        Some(Stop::fixed(node, key, t.range))
    }

    /// Lands each column of `columns` on `run` between its two nodes: each
    /// landing's via, and the two nodes. Their stations are on the run's metal,
    /// `metal`.
    pub(super) fn land_open(
        &mut self,
        run: &Run,
        columns: Vec<(Id, String, String)>,
        metal: &mut BTreeSet<String>,
    ) -> Vec<(Id, String, String)> {
        for (via, left, right) in &columns {
            let column = self.variant.via(*via).column;
            let on = Some((left.clone(), right.clone()));
            metal.extend(self.landing(run, *via, column, on));
        }
        columns
    }

    /// Keeps the free ends of the run `made` that nothing holds, of `ends`, for
    /// the symmetry statements.
    pub(super) fn keep_open_ends(&mut self, run: &Run, ends: &Ends, made: &Made) {
        let ends = ends.unheld();
        if ends.iter().all(Option::is_none) {
            return;
        }
        let mut on: BTreeSet<String> = (made.stops.iter())
            .filter(|node| self.vias.contains(*node))
            .cloned()
            .collect();
        for (column, ..) in &made.landed {
            on.extend(self.station_name(*column, run.line));
        }
        self.open_ends.push(OpenEnds { ends, on });
    }

    /// Keeps the order of the columns that stand among the sets of `run`, for the
    /// orders.
    pub(super) fn keep_landings(&mut self, run: &Run) {
        let column = |via: Id| self.variant.via(via).column;
        let pairs: Vec<(Id, Id)> = (run.sides.iter())
            .flat_map(|(&via, sides)| {
                (sides.follows.iter()).map(move |&first| (column(first), column(via)))
            })
            .collect();
        if !pairs.is_empty() {
            self.landings.push(Landings {
                layer: run.layer.clone(),
                line: run.line,
                words: run.words.clone(),
                pairs,
            });
        }
    }

    /// Adds to `pairs`, those of a symmetry statement of kind `kind`, the free
    /// ends of each two runs that are each other's images, or of one that is its
    /// own: where `pairs` pairs every via that stands on the one with one that
    /// stands on the other. The lowering stands each end by the outermost via
    /// and the least area alone, so that without them two runs as long as
    /// their area could run past their vias two ways. A run of which a via has no
    /// image is as long as its own vias stand apart.
    pub(in super::super) fn pair_open_ends(
        &self,
        kind: SymmetryKind,
        pairs: &mut Vec<(String, String)>,
    ) {
        let mut found: Vec<(String, String)> = Vec::new();
        for (i, a) in self.open_ends.iter().enumerate() {
            for b in &self.open_ends[i..] {
                let image = |node: &String, on: &BTreeSet<String>| {
                    pairs.iter().any(|(p, q)| {
                        (p == node && on.contains(q)) || (q == node && on.contains(p))
                    })
                };
                if !a.on.iter().all(|n| image(n, &b.on)) || !b.on.iter().all(|n| image(n, &a.on)) {
                    continue;
                }
                for (side, end) in a.ends.iter().enumerate() {
                    let image = &b.ends[if kind.swaps_x() { 1 - side } else { side }];
                    if let (Some(end), Some(image)) = (end, image)
                        && !found.contains(&(image.clone(), end.clone()))
                    {
                        found.push((end.clone(), image.clone()));
                    }
                }
            }
        }
        pairs.extend(found);
    }
}
