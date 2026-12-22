// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of what the expansion can't draw, which the text alone shows
//! ([`Checker::drawable`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::variant::*;

use super::index::Index;
use super::{Checker, all_straps};

/// What joins a column at a station height: the line, the via, the layer of
/// what joins it, and whether it lands among the sets in its brackets.
type Joined = (Id, Id, String, bool);

/// A column's station height for join exclusivity: a single line, or an
/// aligned rail group whose rails merge into one shared station.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum JoinHeight {
    Line(Id),
    Aligned(usize),
}

/// An item of a wire's or a side-by-side strap's joins: whether it is in
/// brackets, its columns' vias, and its sets of contacts and gate straps.
type RunItem<'v> = (
    bool,
    Vec<Id>,
    Vec<(Of, &'v str, bool, Option<&'v PinFilter>)>,
);

/// A wire's or a side-by-side strap's line, layer and items.
type RunItems<'v> = (Option<Id>, String, Vec<RunItem<'v>>);

/// Whether `strap` is a diode: the contacts and the gate straps of one net
/// in one row of transistors, and nothing else.
fn diode(variant: &Variant, strap: &Strap) -> bool {
    let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
    matches!(
        joins[..],
        [StrapJoin::Contacts(c), StrapJoin::Gate(g)]
            if c.of == g.of && c.net == g.net
                && matches!(variant.thing(c.of.band).def, Def::Row(_))
    )
}

impl<'a> Checker<'a> {
    /// Checks what Stick's expansion can't draw, which the text alone shows
    /// (stick_format.md, "Each variant checks", "Drawing"): a strap of
    /// columns alone; a column that nothing joins, unless it runs from edge
    /// to edge as its net's pin, as a net that the cell passes through (one
    /// without `pin` is floating metal, which no terminal or export puts on
    /// its net), or whose `pin = True` has no piece; a column in brackets with sets that something else joins
    /// at that height, or that isn't above its run's layer, but on it where
    /// the sets are a row of cells' pins alone, which it stands on; an `over` that
    /// no run places, or a whole set's whose run joins some of its parts
    /// outside the column's brackets; a column on m1 that lands on a rail; a
    /// diode, or a strap over a transistor's contacts, on another layer than
    /// m1; a strap on m1 that lands on a rail; a strap that lists a rail
    /// alone, or between other joins, so that no end of it stands on the
    /// side where its other joins do; two straps that land on one end of
    /// one rail; a pin between a thing and itself; and a rail's pin between
    /// two columns that it doesn't list itself, or that don't both stand
    /// beyond one of its ends.
    pub(super) fn drawable(&mut self) {
        let v = self.v;
        // What joins each column at each station height: the line, via, layer,
        // and whether it lands among the sets in its brackets.
        let join_height = |line: Id| match self.ix.aligned_rail_group(line) {
            Some(gi) => JoinHeight::Aligned(gi),
            None => JoinHeight::Line(line),
        };
        let mut joins: BTreeMap<(Id, JoinHeight), Vec<Joined>> = BTreeMap::new();
        let mut listed: BTreeSet<Id> = BTreeSet::new();
        // The columns that a run places on the sets that their `over` names.
        let mut placed: BTreeSet<Id> = BTreeSet::new();
        let sets = |joins: &[(Of, &str, bool, Option<&PinFilter>)], over: &ContactSet| {
            joins
                .iter()
                .any(|&(of, net, gate, _)| !gate && of == over.of && net == over.net)
        };
        let mut runs: Vec<RunItems> = Vec::new();
        // The ends of rails that a strap lands on, by the rail and whether
        // it is the right end.
        let mut landed: BTreeSet<(Id, bool)> = BTreeSet::new();
        for (i, thing) in v.things.iter().enumerate() {
            match &thing.def {
                Def::Wire(wire) => {
                    let items = wire
                        .joins
                        .iter()
                        .map(|item| {
                            let mut vias = Vec::new();
                            let mut found = Vec::new();
                            for join in item.joins() {
                                match join {
                                    Join::Via(via) => vias.push(*via),
                                    Join::Contacts(c) => {
                                        found.push((c.of, c.net.as_str(), false, c.pins.as_ref()))
                                    }
                                    Join::Gate(g) => found.push((g.of, g.net.as_str(), true, None)),
                                    Join::End(_) => {}
                                }
                            }
                            (matches!(item, Item::Group(_)), vias, found)
                        })
                        .collect();
                    runs.push((Some(wire.track), wire.layer.clone(), items));
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            let column = v.via(*via).column;
                            listed.insert(column);
                            let line = Id(i as u32);
                            joins.entry((column, join_height(line))).or_default().push((
                                line,
                                *via,
                                "m1".to_string(),
                                false,
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in all_straps(v) {
            let line = self.ix.strap_line(strap);
            if line.is_none() {
                self.fail(
                    strap.range,
                    "a strap of columns alone stands at no height that the diagram gives: join \
                     them with a wire on a track",
                );
            }
            let diode = diode(v, strap);
            let transistors = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .find_map(|j| match j {
                    StrapJoin::Contacts(Contacts { of, range, .. })
                    | StrapJoin::Gate(Gate { of, range, .. })
                        if matches!(v.thing(of.band).def, Def::Row(_)) =>
                    {
                        Some(*range)
                    }
                    _ => None,
                });
            if strap.layer != "m1" {
                if diode {
                    self.fail(
                        strap.range,
                        format!(
                            "a diode joins each contact to the gate strap beside it on m1, the \
                             rows' metal, not on {}",
                            strap.layer
                        ),
                    );
                } else if let Some(range) = transistors {
                    self.fail(
                        range,
                        format!(
                            "these are a transistor's contacts or gate straps, on m1, which no \
                             via stands on, as its pad is wider than their window: a strap \
                             joins them on m1, and a wire on {} takes them from its track",
                            strap.layer
                        ),
                    );
                }
            }
            if !Index::vertical(strap) && !diode {
                let rails = strap
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .any(|j| matches!(j, StrapJoin::Rail(_)));
                if rails && Index::level(self.facts, &strap.layer) <= Index::level(self.facts, "m1")
                {
                    self.fail(
                        strap.range,
                        format!(
                            "a strap on {} lands on a rail's metal, m1, by a via up to its own \
                             layer, which isn't above it: join the rail on m1 by listing its \
                             columns on the rail",
                            strap.layer
                        ),
                    );
                }
                // A strap lands on a rail's end on the side where its other
                // joins stand (`Strap::landing_end`): with joins on both
                // sides, or none, there is no such side. Two straps landing
                // on one end would put their vias' cuts in one place, which
                // no diagram needs yet.
                for (k, join) in strap.joins.iter().flat_map(Item::joins).enumerate() {
                    let StrapJoin::Rail(Landing { rail, .. }) = join else {
                        continue;
                    };
                    let Some(end) = strap.landing_end(k) else {
                        let (listed, fix) = if k == 0 {
                            ("alone", "list what it joins the rail to")
                        } else {
                            (
                                "between joins written before it and after it",
                                "list the rail first or last, and write a strap for each side",
                            )
                        };
                        self.fail(
                            strap.range,
                            format!(
                                "this strap lists {} {listed}, but lands on a rail's end on \
                                 the one side where its other joins stand: {fix}",
                                self.name(*rail)
                            ),
                        );
                        continue;
                    };
                    let right = end == Half::Right;
                    if !landed.insert((*rail, right)) {
                        self.fail(
                            strap.range,
                            format!(
                                "this strap lands on {}'s {} end, where another strap lands \
                                 already, and their vias would stand in one place: list this \
                                 strap's other joins in that strap",
                                self.name(*rail),
                                if right { "right" } else { "left" }
                            ),
                        );
                    }
                }
                let items = strap
                    .joins
                    .iter()
                    .map(|item| {
                        let mut vias = Vec::new();
                        let mut found = Vec::new();
                        for join in item.joins() {
                            match join {
                                StrapJoin::Via(via) => vias.push(*via),
                                StrapJoin::Contacts(c) => {
                                    found.push((c.of, c.net.as_str(), false, c.pins.as_ref()))
                                }
                                StrapJoin::Gate(g) => {
                                    found.push((g.of, g.net.as_str(), true, None))
                                }
                                StrapJoin::Rail(_) => {}
                            }
                        }
                        (matches!(item, Item::Group(_)), vias, found)
                    })
                    .collect();
                runs.push((line, strap.layer.clone(), items));
            }
        }
        for (line, layer, items) in &runs {
            for (k, (bracket, vias, found)) in items.iter().enumerate() {
                let among = *bracket && !found.is_empty();
                for &via in vias {
                    let column = v.via(via).column;
                    listed.insert(column);
                    let c = v.column(column);
                    if among {
                        if let Some(over) = &c.over
                            && sets(found, over)
                        {
                            placed.insert(column);
                            let has_site_filter =
                                over.pins.as_ref().is_some_and(PinFilter::uses_sites)
                                    || items.iter().any(|(_, _, other)| {
                                        other.iter().any(|&(of, net, gate, pins)| {
                                            !gate
                                                && of == over.of
                                                && net == over.net
                                                && pins.is_some_and(PinFilter::uses_sites)
                                        })
                                    });
                            let has_filter = over.pins.is_some()
                                || found.iter().any(|&(of, net, gate, pins)| {
                                    !gate && of == over.of && net == over.net && pins.is_some()
                                });
                            if has_site_filter {
                                // Site-level filters (`only_sites`, `without_sites`, or keyed
                                // `site(...)` entries) depend on placed child site membership and
                                // are checked during expansion once the full `over` contact set is
                                // resolved.
                            } else if has_filter
                                && over.parts.is_empty()
                                && self.filterable_row(over.of.band)
                            {
                                let mut in_brackets = BTreeSet::new();
                                for &(of, net, gate, pins) in found {
                                    if !gate && of == over.of && net == over.net {
                                        in_brackets.extend(self.selected_pins(of, net, pins));
                                    }
                                }
                                let wanted =
                                    self.selected_pins(over.of, &over.net, over.pins.as_ref());
                                if let Some((dev, term)) = wanted.difference(&in_brackets).next() {
                                    self.fail(
                                        over.range,
                                        format!(
                                            "{}'s `over` names pin \"{dev}.{term}\" of {}'s \
                                             contacts of {:?}, which the joins in brackets with \
                                             it don't take: a column stands over contacts that \
                                             its brackets hold, so list it in brackets with the \
                                             join that takes them, or narrow `over` with \
                                             `only`/`without`",
                                            self.name(column),
                                            self.whose(over.of),
                                            over.net
                                        ),
                                    );
                                }
                            } else {
                                // A whole set's `over` stands the column on the
                                // set's middle, which brackets that hold some of
                                // its parts alone don't take.
                                let outside = items
                                    .iter()
                                    .enumerate()
                                    .any(|(l, (_, _, other))| l != k && sets(other, over));
                                if over.parts.is_empty() && outside {
                                    self.fail(
                                        over.range,
                                        format!(
                                            "{}'s `over` stands it on the middle of {}'s \
                                             contacts of {:?}, but this run joins some of them \
                                             outside the brackets that list it: a column stands \
                                             over contacts that its brackets hold, so list it in \
                                             brackets with every part of the set, or name in \
                                             `over` a part of those in its brackets",
                                            self.name(column),
                                            self.whose(over.of),
                                            over.net
                                        ),
                                    );
                                }
                            }
                        }
                        // On a row of cells' pins, a column on the run's own layer
                        // stands on one of them, on its metal, as the run stops
                        // on a pin of its own layer: the expansion judges it on
                        // the pins as placed, whose layers the front end doesn't
                        // know.
                        let (column_level, run_level) = (
                            Index::level(self.facts, &c.layer),
                            Index::level(self.facts, layer),
                        );
                        let cells = found.iter().all(|&(of, _, gate, _)| {
                            !gate && matches!(v.thing(of.band).def, Def::Cells(_))
                        });
                        if column_level < run_level || (column_level == run_level && !cells) {
                            self.fail(
                                v.thing(via).range,
                                format!(
                                    "{} lands on the run among the sets in its brackets, from \
                                     the run's layer, {layer}, up to its own, {}, which isn't \
                                     above it{}",
                                    self.name(column),
                                    c.layer,
                                    if column_level == run_level {
                                        ": a column on its run's own layer stands on a pin of a \
                                         row of cells alone, on its metal"
                                    } else {
                                        ""
                                    }
                                ),
                            );
                        }
                    }
                    if let Some(line) = line {
                        joins
                            .entry((column, join_height(*line)))
                            .or_default()
                            .push((*line, via, layer.clone(), among));
                    }
                }
            }
        }
        for ((column, _), found) in &joins {
            if found.iter().any(|j| j.3) && found.len() > 1 {
                for (_, via, ..) in found {
                    self.fail(
                        v.thing(*via).range,
                        format!(
                            "{} lands here on a run, in brackets with its contacts or gate \
                             straps, and is joined at that height by something else too, which a \
                             landing can't be",
                            self.name(*column)
                        ),
                    );
                }
            }
            let c = v.column(*column);
            if c.layer == "m1" && found.iter().all(|j| j.2 == "m1") {
                for &(line, via, ..) in found {
                    let rail = matches!(v.thing(line).def, Def::Rail(_));
                    // The list's places classify a landing on a rail within its ends
                    // or beyond one: the column joins the rail, so its pair with the
                    // rail is bound (`unordered` names no rail that a column joins),
                    // and the list is what the order binds there.
                    let within = match (self.ix.column.get(column), self.ix.ends.get(&line)) {
                        (Some(at), Some((left, right))) => left < at && at < right,
                        _ => false,
                    };
                    if rail && within {
                        self.fail(
                            v.thing(via).range,
                            format!(
                                "{} is on m1, the rail's metal, so no via lands it on the rail: \
                                 a column that lands on a rail is on m2 or above",
                                self.name(*column)
                            ),
                        );
                        break;
                    }
                }
            }
        }
        for (i, thing) in v.things.iter().enumerate() {
            let id = Id(i as u32);
            if let Def::Column(column) = &thing.def {
                // Both edges, as `to` may name one twice.
                let edge_to_edge =
                    column.to.contains(&Edge::Top) && column.to.contains(&Edge::Bottom);
                let unlisted = !listed.contains(&id);
                if unlisted && !edge_to_edge {
                    self.fail(
                        thing.range,
                        format!(
                            "{} joins nothing: no wire, rail or strap lists it, and such a \
                             column is drawn only from one edge to the other, with both in \
                             `to`, as its net's pin, so nothing of it is drawn",
                            self.name(id)
                        ),
                    );
                }
                // From edge to edge, with nothing that lists it, it
                // reaches no terminal, and only an interface export names its net.
                // Either refusal leaves the `over` check to run, as an
                // `over` that a `when` left unplaced is a fault of its own.
                else if unlisted && !self.v.is_interface_exported(id) {
                    let pin = if self.facts.ports.contains_key(&column.net) {
                        "export it in `interface(ports = [...])`, as a cell passes a net through, "
                    } else {
                        ""
                    };
                    self.fail(
                        thing.range,
                        format!(
                            "{} joins nothing: no wire, rail or strap lists it, and it has \
                             no pin, so it is floating metal that no terminal or export puts \
                             on its net: list it in a wire, rail or strap of {:?} that joins \
                             it, {pin}or drop it",
                            self.name(id),
                            column.net
                        ),
                    );
                }
                if let Some(over) = &column.over
                    && !placed.contains(&id)
                {
                    self.fail(
                        over.range,
                        format!(
                            "no wire or strap lists {} in brackets with the contacts that \
                             its `over` names, so nothing places it on them",
                            self.name(id)
                        ),
                    );
                }
            }
        }
        for (range, message) in self.v.aligned_rail_column_problems(&self.ix.aligned_groups) {
            self.fail(range, message);
        }
    }
}
