// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The columns of a run's `among`s ([`InAmong`]): where each stands against
//! the stops that it stands right of and left of (among.rs), and its landing
//! on the run among the sets of its own.

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{Landing, Via, node};
use stick_frontend::Span;
use stick_frontend::variant::{Id, Sides};

use super::super::among::{Stand, Written, stand};
use super::nodes::ContactNode;
use super::{Expander, Made, Plan, Run, Stop, Taken, middle};

/// A column that lands on the run among the sets of its `among`, by its via,
/// between the nodes of the contacts `first` and `last`.
pub(super) struct Among {
    pub via: Id,
    pub first: usize,
    pub last: usize,
}

/// What a column of an `among` makes of the run's own.
pub(super) enum InAmong {
    /// Nothing: it rises from a contact, or is refused.
    Nothing,
    /// A stop of the run, a via that the column rises from.
    Stops(Stop),
    /// Its landing, which no segment of the run says.
    Lands(Among),
}

/// The written occurrences of the contacts that a run takes, with the stop
/// that each takes: what the run takes, then each second occurrence of a
/// contact on the frame's axis (`Takes::twice`), whose stop is the first's.
/// Each counts for where a column of an `among` stands.
pub(super) struct Occurrences<'p, 'a> {
    plan: &'p Plan<'p, 'a>,
    nodes: &'p [ContactNode],
    /// Each with its contact's index.
    written: Vec<(&'p Taken<'a>, usize)>,
    /// The contact whose stop each node is.
    keeper: BTreeMap<&'p str, usize>,
}

impl<'p, 'a> Occurrences<'p, 'a> {
    pub fn new(plan: &'p Plan<'p, 'a>, nodes: &'p [ContactNode]) -> Self {
        let kept =
            |(k, node): (usize, &'p ContactNode)| Some((node.stop.as_ref()?.node.as_str(), k));
        Self {
            plan,
            nodes,
            written: plan.takes.occurrences().collect(),
            keeper: nodes.iter().enumerate().filter_map(kept).collect(),
        }
    }

    /// Occurrence `n` as the written order reads it, at the place across of
    /// the contact that keeps its stop.
    fn at(&self, n: usize) -> Written {
        let (_, k) = self.written[n];
        let kept = self.nodes[k]
            .node()
            .and_then(|node| self.keeper.get(node.as_str()).copied())
            .unwrap_or(k);
        Written {
            index: n,
            stop: k,
            x: middle(&self.plan.takes.taken[kept]),
        }
    }

    /// The occurrences for which `is` holds, but those that a join refused,
    /// which have no node.
    fn with_nodes(&self, is: impl Fn(&Taken) -> bool) -> Vec<usize> {
        (0..self.written.len())
            .filter(|&n| {
                let (t, k) = self.written[n];
                is(t) && self.nodes[k].node().is_some()
            })
            .collect()
    }

    /// The stops of the sets that the column of `via`, in item `item`, stands
    /// right of, and those that it stands left of, that no column on its own
    /// parts from the item's.
    fn outside(&self, item: usize, via: Id) -> (Vec<Written>, Vec<Written>) {
        let takes = &self.plan.takes;
        let group = (self.written.iter())
            .find(|(t, _)| t.item == item)
            .and_then(|&(t, _)| takes.group_of(t));
        let sides = takes.run.sides.get(&via);
        let side = |of: fn(&Sides) -> &Vec<Span>| -> Vec<Written> {
            let stands = |t: &Taken| sides.is_some_and(|s| of(s).contains(&t.range));
            self.with_nodes(|t| stands(t) && takes.group_of(t) == group)
                .into_iter()
                .map(|n| self.at(n))
                .collect()
        };
        (side(|s| &s.right_of), side(|s| &s.left_of))
    }
}

impl Expander<'_> {
    /// What the column of `via`, in the run's item `item`, an `among` with
    /// sets, makes of the run's own; `None` where the run is refused.
    pub(super) fn column_in_among(
        &mut self,
        plan: &Plan,
        occurrences: &Occurrences,
        item: usize,
        via: Id,
    ) -> Option<InAmong> {
        let run = plan.takes.run;
        let taken = &plan.takes.taken;
        let gap = plan.spines.gap(via);
        // The occurrences in its `among`.
        let members = occurrences.with_nodes(|t| t.item == item);
        let (before, after) = occurrences.outside(item, via);
        let joins: Vec<&Taken> = occurrences.written.iter().map(|&(t, _)| t).collect();
        // A column over a set stands on what its `centred_on` names,
        // or between its middle two, each of which stands
        // where the text puts the column.
        let over = plan.spines.stands_on(via);
        let misplaced = over.iter().find_map(|&k| {
            // Its occurrence in the `among`.
            let n = (members.iter().copied())
                .find(|&n| occurrences.written[n].1 == k)
                .unwrap_or(k);
            stand(&[occurrences.at(n)], &before, &after).filter(|s| !matches!(s, Stand::Among(..)))
        });
        if let Some(stand) = misplaced {
            self.refuse_among(run, &joins, via, &members, &stand);
            return Some(InAmong::Nothing);
        }
        if plan.spines.holds(via) && gap.is_none() {
            return Some(InAmong::Nothing);
        }
        let (first, last) = match gap {
            Some(pair) => pair,
            None => {
                let own: Vec<Written> = members.iter().map(|&n| occurrences.at(n)).collect();
                match stand(&own, &before, &after) {
                    Some(Stand::Among(first, last)) => (first, last),
                    Some(stand) => {
                        self.refuse_among(run, &joins, via, &members, &stand);
                        return Some(InAmong::Nothing);
                    }
                    None => return Some(InAmong::Nothing),
                }
            }
        };
        let on_pins = [first, last].iter().any(|&k| {
            let node = occurrences.nodes[k].node();
            node.is_none_or(|n| !self.vias.contains(n))
        });
        if !on_pins {
            return Some(InAmong::Lands(Among { via, first, last }));
        }
        if gap.is_some() {
            // Between two terminals on the run's own metal:
            // a via of the run between them.
            let (column, label, _) = self.column_of(via);
            let station = self.landing(run, via, column, None)?;
            let x = (middle(&taken[first]) + middle(&taken[last])) / 2;
            return Some(InAmong::Stops(Stop {
                x: Some(x),
                ..Stop::fixed(station, label, self.variant.thing(via).range)
            }));
        }
        self.fail(
            self.variant.thing(via).range,
            format!(
                "this column lands on {} among the sets of its `among`, between the vias of \
                 their first and last contacts, but {} stand on the run's own metal, with no via",
                run.words, taken[first].set
            ),
        );
        Some(InAmong::Nothing)
    }

    /// Lands the columns of `landings` on the run of `plan`, each between the
    /// anchors of its two contacts (`Ends::anchors`), or their nodes, of
    /// `nodes`, where they have none: each landing's via, and its two nodes.
    /// Their stations are on the run's metal, `metal`.
    pub(super) fn land_among(
        &mut self,
        plan: &Plan,
        nodes: &[ContactNode],
        landings: &[Among],
        anchors: &BTreeMap<usize, String>,
        metal: &mut BTreeSet<String>,
    ) -> Vec<(Id, String, String)> {
        let mut landed = Vec::new();
        let node = |k: usize| anchors.get(&k).or_else(|| nodes[k].node()).cloned();
        for &Among { via, first, last } in landings {
            let (Some(a), Some(b)) = (node(first), node(last)) else {
                continue;
            };
            let column = self.variant.via(via).column;
            metal.extend(self.landing(plan.takes.run, via, column, Some((a.clone(), b.clone()))));
            landed.push((via, a, b));
        }
        landed
    }

    /// The landing of column `column`, through its via `via`, on `run`:
    /// between the nodes `on`, or, with none, a via of the run that the
    /// run's segments join. Its name.
    pub(super) fn landing(
        &mut self,
        run: &Run,
        via: Id,
        column: Id,
        on: Option<(String, String)>,
    ) -> Option<String> {
        let station = self.station_name(column, run.line)?;
        let range = self.variant.thing(via).range;
        let column_layer = self.variant.column(column).layer.clone();
        self.made.insert(station.clone());
        if !self.claim(&station, range) {
            return None;
        }
        let what = match &on {
            Some(_) => format!(
                "the landing of {} on {} beside its contacts",
                self.variant.name(column),
                run.words
            ),
            None => format!(
                "the via of {} where {} rises between the middle two of the terminals that it \
                 stands over",
                run.words,
                self.variant.name(column)
            ),
        };
        // Of a column on a layer below the run's, whose side is open, the via
        // lands on the run by its top.
        let below = self.metal(&column_layer) < self.metal(&run.layer);
        let (bottom, top) = if below {
            (column_layer, run.layer.clone())
        } else {
            (run.layer.clone(), column_layer)
        };
        let kind = node::Kind::Via(Box::new(Via {
            name: station.clone(),
            bottom,
            top,
            on: match on {
                Some((first, second)) => buffa::MessageField::some(Landing {
                    first,
                    second,
                    layer: if below {
                        run.layer.clone()
                    } else {
                        String::new()
                    },
                    ..Default::default()
                }),
                None => buffa::MessageField::none(),
            },
            ..Default::default()
        }));
        self.node(kind, &station, range, what);
        Some(station)
    }

    /// Refuses each of `landed`, the landings of [`Expander::land_among`] on
    /// `run`, that stands on no one straight run of the run as made, which
    /// holds both nodes that it lands between (`Via.on`): a continued rail pin
    /// between them parts the run, and the lowering would find no run that
    /// holds both.
    pub(super) fn refuse_parted(
        &mut self,
        run: &Run,
        made: &Made,
        landed: &[(Id, String, String)],
    ) {
        for (via, a, b) in landed {
            if a == b || made.one_run_holds(a, b) {
                continue;
            }
            let column = self.variant.via(*via).column;
            let message = format!(
                "{} lands on {} beside its contacts, between {a} and {b}, but no \
                 straight run of it holds both, as the lowering finds them: a cell's rail pin \
                 that it continues parts it between them, or its continuation of one ends \
                 between them, where the run goes on at its own width: say that the column \
                 stands among sets that one run holds, by `among`, or on which side of them \
                 all, by `in_order`",
                self.variant.name(column),
                run.words
            );
            self.fail(self.variant.thing(*via).range, message);
        }
    }
}
