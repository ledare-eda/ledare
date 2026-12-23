// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What stands on a run where no join's stop does ([`Ends`]): its ends at the
//! cell's edges, the free ends that its constructions' vias and its columns
//! whose sides are open land within (open.rs), and the anchors that an
//! `among`'s columns with those land between.
//!
//! Each pair's vias, and each stack's upper one, land on the run between its
//! nearest stops beyond them, the neighbours of their marks among the stops,
//! or an end of the run where it has none on a side, made once for every
//! construction that needs it: a junction on the wire's metal, held at the
//! place across of the outermost of those constructions' joins by a distance of
//! 0 to its pin, so that the run spans what the wire lists, whichever
//! construction the lowering takes, and from which the lowering may draw the
//! run on as far as its least area needs (`Segment.start_overhang`,
//! `end_overhang`).

use std::collections::BTreeMap;

use graph_rust_proto::ledare::routing::Distance;
use stick_frontend::Span;
use stick_frontend::variant::Edge;

use super::super::origin;
use super::super::stations::node_junction;
use super::among::Among;
use super::open::{Bound, Bounded};
use super::{Construction, Expander, Plan, Run, Stop, middle};

/// A free end of a run, and the outermost of the joins there of the constructions
/// whose vias land within it, which holds it; `None` where a column whose side
/// is open may stand beyond every stop there, so that nothing holds it
/// (open.rs).
struct FreeEnd {
    node: String,
    outermost: Option<usize>,
}

/// Of each construction whose vias land on a run, the run's node on their left
/// and the one on their right, `None` where the run has none.
type Beside = BTreeMap<Construction, [Option<String>; 2]>;

/// The ends of a run that no join writes, and the nodes that its constructions'
/// vias land between.
pub(super) struct Ends {
    /// Where the constructions' vias land: a node is `None` where it would be a
    /// free end whose name is refused.
    beside: Beside,
    /// The free ends made, the left one and the right one, past which the
    /// run may stand.
    free: [Option<FreeEnd>; 2],
}

impl Ends {
    /// The two nodes of the run between which the vias of `construction` land.
    pub fn around(&self, construction: Construction) -> Option<(String, String)> {
        let [left, right] = self.beside.get(&construction)?;
        Some((left.clone()?, right.clone()?))
    }

    /// The free ends that nothing holds, the left one and the right one.
    pub fn unheld(&self) -> [Option<String>; 2] {
        self.free.each_ref().map(|end| {
            let end = end.as_ref().filter(|end| end.outermost.is_none())?;
            Some(end.node.clone())
        })
    }
}

/// The first of `stops` that is a stop of the run's own, no mark.
fn own<'s>(mut stops: impl Iterator<Item = &'s Stop>) -> Option<&'s Stop> {
    stops.find(|s| s.mark.is_none())
}

/// Of each construction that `stops` marks, the nodes of the run's stops
/// nearest beyond its vias; and of each side, the outermost of the joins of
/// the constructions that have none there, by its index among what the run
/// takes.
fn beside(plan: &Plan, stops: &[Stop]) -> (Beside, [Option<usize>; 2]) {
    let x = |k: usize| middle(&plan.takes.taken[k]);
    let mut beside = Beside::new();
    let mut outermost: [Option<usize>; 2] = [None; 2];
    for (i, stop) in stops.iter().enumerate() {
        let Some((construction, left)) = stop.mark else {
            continue;
        };
        let neighbour = if left {
            own(stops[..i].iter().rev())
        } else {
            own(stops[i + 1..].iter())
        };
        let side = usize::from(!left);
        if neighbour.is_none() {
            for k in plan.joins_of(construction) {
                let beyond = |o: usize| if left { x(k) < x(o) } else { x(k) > x(o) };
                if outermost[side].is_none_or(beyond) {
                    outermost[side] = Some(k);
                }
            }
        }
        beside.entry(construction).or_default()[side] = neighbour.map(|s| s.node.clone());
    }
    (beside, outermost)
}

impl Expander<'_> {
    /// Adds the ends of `run` at the cell's edges, of its `to`, to `stops`.
    pub(super) fn edge_ends(&mut self, run: &Run, stops: &mut Vec<Stop>) {
        for edge in [Edge::Left, Edge::Right] {
            if !run.to.contains(&edge) {
                continue;
            }
            let end = format!("{}.{edge}", run.name);
            let what = format!("the end of {} at the cell's {edge} edge", run.words);
            if !self.boundary(&end, &run.layer, edge, run.range, what) {
                continue;
            }
            let stop = Stop::fixed(end, edge.as_str().to_string(), run.range);
            match edge {
                Edge::Left => stops.insert(0, stop),
                _ => stops.push(stop),
            }
        }
    }

    /// The nodes of the run of `plan` that its constructions' vias land
    /// between, with the free ends made that they need, and those on the sides of
    /// `open`, the left and the right, on which a column may stand beyond every
    /// stop, which it adds to `stops`.
    pub(super) fn free_ends(
        &mut self,
        plan: &Plan,
        stops: &mut Vec<Stop>,
        open: [bool; 2],
    ) -> Ends {
        let run = plan.takes.run;
        let (beside, outermost) = beside(plan, stops);
        let mut ends = Ends {
            beside,
            free: [None, None],
        };
        for (at, side) in ["left", "right"].into_iter().enumerate() {
            if outermost[at].is_none() && !open[at] {
                continue;
            }
            let outermost = outermost[at].filter(|_| !open[at]);
            let end = format!("{}.{side}", run.name);
            if !self.claim(&end, run.range) {
                continue;
            }
            let how = match outermost {
                Some(_) => {
                    "which its pairs' vias land within, held at the outermost of their joins"
                }
                None => "up to which a column whose side is open may stand",
            };
            let what = format!("the {side} end of {}, {how}", run.words);
            self.node(node_junction(&end, &run.layer), &end, run.range, what);
            if let Some(outermost) = outermost {
                let t = &plan.takes.taken[outermost];
                self.hold_at_pin(
                    &end,
                    &t.contact.name,
                    t.range,
                    format!(
                        "the distance that holds the {side} end of {} at one of {}, the outermost \
                         of the joins whose vias land at it",
                        run.words, t.set
                    ),
                );
            }
            let stop = Stop::fixed(end.clone(), side.to_string(), run.range);
            if at == 0 {
                stops.insert(0, stop);
            } else {
                stops.push(stop);
            }
            for nodes in ends.beside.values_mut() {
                nodes[at].get_or_insert_with(|| end.clone());
            }
            ends.free[at] = Some(FreeEnd {
                node: end,
                outermost,
            });
        }
        ends
    }

    /// Holds `node`, a junction on a run, at the place across of `pin`, a
    /// contact's, by a distance of 0 to it, which `what` says.
    fn hold_at_pin(&mut self, node: &str, pin: &str, range: Span, what: String) {
        let name = format!("{node}/{pin}");
        if !self.claim(&name, range) {
            return;
        }
        self.graph.distances.push(Distance {
            name: name.clone(),
            first: node.to_string(),
            second: pin.to_string(),
            most: 0,
            ..Default::default()
        });
        self.distances.push(origin(&name, range, what));
    }

    /// The nodes of the run of `plan` that the columns of `landings` land
    /// between, or those of `open` beside, where a contact that they land by is
    /// a paired join, by the contact's index: base nodes of the straight run
    /// (never a site's via slot, which `sites.rs` forbids in base `Via.on`),
    /// of `stops` or `ends` where one stands at the join's place, else an
    /// interior anchor junction at the join's mark, which it puts among
    /// `stops`.
    pub(super) fn anchors(
        &mut self,
        plan: &Plan,
        landings: &[Among],
        open: &[Bounded],
        ends: &Ends,
        stops: &mut [Stop],
    ) -> BTreeMap<usize, String> {
        let beside = open.iter().flat_map(|c| [&c.left, &c.right]);
        let beside = beside.filter_map(|bound| match bound {
            Bound::Contact(k) => Some(*k),
            Bound::Stop(_) | Bound::End => None,
        });
        let mut anchors: BTreeMap<usize, String> = BTreeMap::new();
        for k in landings
            .iter()
            .flat_map(|l| [l.first, l.last])
            .chain(beside)
        {
            let Some((p, upper)) = plan.pairs.of(k).filter(|_| !anchors.contains_key(&k)) else {
                continue;
            };
            let pair = &plan.pairs.all[p];
            let other = if upper { pair.lower } else { pair.upper };
            let x = |k: usize| middle(&plan.takes.taken[k]);
            let mark = Some((Construction::Pair(p), x(k) < x(other)));
            let Some(at) = stops.iter().position(|s| s.mark == mark) else {
                continue;
            };
            let found = standing_at(plan, ends, stops, at, x(k));
            anchors.extend(
                found
                    .or_else(|| self.anchor(plan, k, &mut stops[at]))
                    .map(|node| (k, node)),
            );
        }
        anchors
    }

    /// Makes an anchor at the place of contact `k` in place of `mark`, the mark
    /// there: a junction held at the contact's pin by a distance of 0. `None`
    /// where its name is refused.
    fn anchor(&mut self, plan: &Plan, k: usize, mark: &mut Stop) -> Option<String> {
        let run = plan.takes.run;
        let t = &plan.takes.taken[k];
        let contact = &t.contact.name;
        let anchor = format!("{}/{contact}.anchor", run.name);
        if !self.claim(&anchor, t.range) {
            return None;
        }
        let kind = node_junction(&anchor, &run.layer);
        self.node(
            kind,
            &anchor,
            t.range,
            format!(
                "the place of one of {} on {}, which a column in an `among` with it lands within",
                t.set, run.words
            ),
        );
        self.hold_at_pin(
            &anchor,
            contact,
            t.range,
            format!(
                "the distance that holds the place of one of {} on {} at its pin",
                t.set, run.words
            ),
        );
        *mark = Stop {
            key: format!("{contact}.anchor"),
            ..Stop::at(anchor.clone(), t)
        };
        Some(anchor)
    }

    /// Lets the run stand past each of its free ends, `ends`, that holds a
    /// construction's vias, by its last `pieces` segments, the graph's last.
    pub(super) fn overhang(&mut self, ends: &Ends, pieces: usize) {
        let held = |e: &FreeEnd| e.outermost.is_some();
        let [left, right] =
            (ends.free.each_ref()).map(|e| e.as_ref().filter(|e| held(e)).map(|e| &e.node));
        for segment in self.graph.segments.iter_mut().rev().take(pieces) {
            if left == Some(&segment.start) {
                segment.start_overhang = true;
            }
            if right == Some(&segment.end) {
                segment.end_overhang = true;
            }
        }
    }
}

/// The node of a free end or of a stop in the same group that stands at `x`,
/// the place of the mark `stops[at]`: a free end where nothing but marks stands
/// between the two.
fn standing_at(plan: &Plan, ends: &Ends, stops: &[Stop], at: usize, x: i64) -> Option<String> {
    let [left, right] = &ends.free;
    let marks = |stops: &[Stop]| stops.iter().all(|s| s.mark.is_some());
    let here = |end: &&FreeEnd| {
        end.outermost
            .is_some_and(|k| middle(&plan.takes.taken[k]) == x)
    };
    if let Some(end) = left.as_ref().filter(here)
        && marks(&stops[1..at])
    {
        return Some(end.node.clone());
    }
    if let Some(end) = right.as_ref().filter(here)
        && marks(&stops[at + 1..stops.len() - 1])
    {
        return Some(end.node.clone());
    }
    let placed = |s: &&Stop| s.x.is_some();
    let before = stops[..at].iter().rev().take_while(placed).count();
    let after = stops[at + 1..].iter().take_while(placed).count();
    own(stops[at - before..=at + after]
        .iter()
        .filter(|s| s.x == Some(x)))
    .map(|s| s.node.clone())
}
