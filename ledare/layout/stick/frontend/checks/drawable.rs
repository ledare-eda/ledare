// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of what the expansion can't draw, which the text alone shows
//! ([`Checker::drawable`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::document::Span;
use crate::variant::*;

use super::index::Index;
use super::{Checker, all_straps};

/// What joins a column at a station height: the line, the via, the layer of
/// what joins it, and whether it lands there on a run.
struct Joined<'v> {
    line: Id,
    via: Id,
    layer: &'v str,
    lands: bool,
}

/// A column's station height for join exclusivity: a single line, or an
/// aligned rail group whose rails merge into one shared station.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum JoinHeight {
    Line(Id),
    Aligned(usize),
}

/// A set of contacts, or of gate straps (`gate`), that a run joins.
struct RunSet<'v> {
    of: Of,
    net: &'v str,
    gate: bool,
    pins: Option<&'v PinFilter>,
}

impl<'v> RunSet<'v> {
    fn contacts(c: &'v Contacts) -> RunSet<'v> {
        RunSet {
            of: c.of,
            net: &c.net,
            gate: false,
            pins: c.pins.as_ref(),
        }
    }

    fn gate(g: &'v Gate) -> RunSet<'v> {
        RunSet {
            of: g.of,
            net: &g.net,
            gate: true,
            pins: None,
        }
    }
}

/// An item of a wire's or a side-by-side strap's joins: whether it is an
/// `among`, whether it is a column whose side is open, its columns' vias, and
/// its sets of contacts and gate straps.
struct RunItem<'v> {
    among: bool,
    open: bool,
    vias: Vec<Id>,
    sets: Vec<RunSet<'v>>,
}

impl<'v> RunItem<'v> {
    /// Its contacts of the set that `centred_on` names.
    fn contacts_of(&self, over: &ContactSet) -> impl Iterator<Item = &RunSet<'v>> {
        self.sets
            .iter()
            .filter(|set| !set.gate && set.of == over.of && set.net == over.net)
    }
}

/// A wire's or a side-by-side strap's line, layer and items.
struct Run<'v> {
    line: Option<Id>,
    layer: &'v str,
    items: Vec<RunItem<'v>>,
}

impl<'v> Run<'v> {
    fn of_wire(wire: &'v Wire) -> Run<'v> {
        let item = |item: &'v Item<Join>| {
            let mut vias = Vec::new();
            let mut sets = Vec::new();
            for join in item.joins() {
                match join {
                    Join::Via(via) => vias.push(*via),
                    Join::Contacts(c) => sets.push(RunSet::contacts(c)),
                    Join::Gate(g) => sets.push(RunSet::gate(g)),
                    Join::End(..) => {}
                }
            }
            RunItem {
                among: matches!(item, Item::Group(_)),
                open: matches!(item, Item::Open(_)),
                vias,
                sets,
            }
        };
        Run {
            line: Some(wire.track),
            layer: &wire.layer,
            items: wire.joins.iter().map(item).collect(),
        }
    }

    /// The run of a strap that stands on `line`.
    fn of_strap(strap: &'v Strap, line: Option<Id>) -> Run<'v> {
        let item = |item: &'v Item<StrapJoin>| {
            let mut vias = Vec::new();
            let mut sets = Vec::new();
            for join in item.joins() {
                match join {
                    StrapJoin::Via(via) => vias.push(*via),
                    StrapJoin::Contacts(c) => sets.push(RunSet::contacts(c)),
                    StrapJoin::Gate(g) => sets.push(RunSet::gate(g)),
                    StrapJoin::Rail(_) => {}
                }
            }
            RunItem {
                among: matches!(item, Item::Group(_)),
                open: matches!(item, Item::Open(_)),
                vias,
                sets,
            }
        };
        Run {
            line,
            layer: &strap.layer,
            items: strap.joins.iter().map(item).collect(),
        }
    }
}

/// What joins the diagram's columns.
#[derive(Default)]
struct Landed<'v> {
    /// What joins each column at each station height.
    joins: BTreeMap<(Id, JoinHeight), Vec<Joined<'v>>>,
    /// The columns that something lists.
    listed: BTreeSet<Id>,
    /// The columns that a run places on the sets that their `centred_on` names.
    placed: BTreeSet<Id>,
}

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
    /// to edge and `interface(...)` exports it, as a net that the cell passes
    /// through (one that isn't exported is floating metal, which no terminal
    /// or export puts on its net); a column that lands on a
    /// run beside its sets and that something else joins at that height, or
    /// one in an `among` that isn't above its run's layer, but on it where
    /// the sets are a row of cells' pins alone, which it stands on, or one
    /// whose side is open on its run's own layer; a `centred_on` that no run
    /// places, or whose contacts the run takes outside the column's `among`; a
    /// column on m1 that lands on a rail; a diode, or a strap over a
    /// transistor's contacts, on another layer than m1; a strap on m1 that
    /// lands on a rail; a strap that lists a rail alone, or between other
    /// joins, so that no end of it stands on the side where its other joins
    /// do; two straps that land on one end of one rail; and what a column
    /// can't join of rails held at one height
    /// (`Variant::aligned_rail_column_problems`).
    pub(super) fn drawable(&mut self) {
        let v = self.v;
        let mut landed = Landed::default();
        let mut runs: Vec<Run> = Vec::new();
        for (i, thing) in v.things.iter().enumerate() {
            match &thing.def {
                Def::Wire(wire) => runs.push(Run::of_wire(wire)),
                Def::Rail(rail) => self.rail_landings(Id(i as u32), rail, &mut landed),
                _ => {}
            }
        }
        // The ends of rails that a strap lands on, by the rail and whether
        // it is the right end.
        let mut ends: BTreeSet<(Id, bool)> = BTreeSet::new();
        for strap in all_straps(v) {
            let line = self.ix.strap_line(strap);
            let diode = diode(v, strap);
            self.strap_layer(strap, line, diode);
            if !Index::vertical(strap) && !diode {
                self.strap_on_rails(strap, &mut ends);
                runs.push(Run::of_strap(strap, line));
            }
        }
        for run in &runs {
            self.run_landings(run, &mut landed);
        }
        for ((column, _), joins) in &landed.joins {
            self.landings_at_one_height(*column, joins);
        }
        for (i, thing) in v.things.iter().enumerate() {
            if let Def::Column(column) = &thing.def {
                self.column_is_drawn(Id(i as u32), column, thing.range, &landed);
            }
        }
        for (range, message) in self.v.aligned_rail_column_problems(&self.ix.aligned_groups) {
            self.fail(range, message);
        }
    }

    /// The station height of a column's join with `line`.
    fn join_height(&self, line: Id) -> JoinHeight {
        match self.ix.aligned_rail_group(line) {
            Some(gi) => JoinHeight::Aligned(gi),
            None => JoinHeight::Line(line),
        }
    }

    /// Records the columns that `rail`, the thing `line`, lists.
    fn rail_landings(&self, line: Id, rail: &Rail, landed: &mut Landed<'a>) {
        for join in &rail.joins {
            if let RailJoin::Via(via) = join {
                let column = self.v.via(*via).column;
                landed.listed.insert(column);
                landed
                    .joins
                    .entry((column, self.join_height(line)))
                    .or_default()
                    .push(Joined {
                        line,
                        via: *via,
                        layer: "m1",
                        lands: false,
                    });
            }
        }
    }

    /// Checks that `strap` stands on a line, `line`, and on m1 where it is
    /// a diode (`diode`) or takes a transistor's contacts.
    fn strap_layer(&mut self, strap: &Strap, line: Option<Id>, diode: bool) {
        if line.is_none() {
            let fix = self.strap_heights(strap);
            self.fail(
                strap.range,
                format!(
                    "a strap of columns alone stands at no height that the diagram gives: {fix}"
                ),
            );
        }
        let transistors = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .find_map(|j| match j {
                StrapJoin::Contacts(Contacts { of, range, .. })
                | StrapJoin::Gate(Gate { of, range, .. })
                    if matches!(self.v.thing(of.band).def, Def::Row(_)) =>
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
    }

    /// How to join the columns of `strap`, which lists columns alone, at a
    /// height that the diagram gives: that of each rail that lists some of
    /// them ([`Checker::at_rail`]), or a track's. A wire on a track beside
    /// such a rail joins them too, but leaves it to the lowering how much of
    /// the way the rail's metal covers in the wire's place.
    fn strap_heights(&self, strap: &Strap) -> String {
        let columns: Vec<Id> = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .filter_map(|join| match join {
                StrapJoin::Via(via) => Some(self.v.via(*via).column),
                _ => None,
            })
            .collect();
        let at_rails: Vec<String> = self
            .v
            .things
            .iter()
            .enumerate()
            .filter_map(|(i, thing)| match &thing.def {
                Def::Rail(rail) => self.at_rail(strap, &columns, Id(i as u32), rail),
                _ => None,
            })
            .collect();
        if at_rails.is_empty() {
            return "join them with a wire on a track".to_string();
        }
        format!(
            "join them at the height of a rail that lists some of them, {}; or at another \
             height by a wire on a track",
            at_rails.join("; or ")
        )
    }

    /// How to join `columns`, those of `strap`, at the height of `rail`, the
    /// thing `line`, which lists some of them: the others by a strap from the
    /// end of the rail beyond which they stand, or on the rail itself where
    /// they stand over it, or where the strap is on no layer above its
    /// metal. Such a strap lists each column that the rail is taken on to
    /// beyond that end too: one that it passed over unlisted, on the rail's
    /// metal under it, the lowering can't always join to it or keep apart
    /// from it, as where a symmetry statement pairs the column's landing
    /// (stick_format.md, "Rails"). It keeps the strap's `min_width`. Where
    /// another strap lands on that end already, the columns join that one
    /// instead, as two straps can't land on one end. `None` where the rail
    /// lists none of `columns`, or all, which it joins already.
    fn at_rail(&self, strap: &Strap, columns: &[Id], line: Id, rail: &Rail) -> Option<String> {
        let on_rail: BTreeSet<Id> = rail
            .joins
            .iter()
            .filter_map(|join| match join {
                RailJoin::Via(via) => Some(self.v.via(*via).column),
                _ => None,
            })
            .collect();
        let others: Vec<Id> = columns
            .iter()
            .filter(|column| !on_rail.contains(column))
            .copied()
            .collect();
        if others.is_empty() || others.len() == columns.len() {
            return None;
        }
        let &(left_end, right_end) = self.ix.ends.get(&line)?;
        let above = Index::level(self.facts, &strap.layer) > Index::level(self.facts, "m1");
        // Whether a column stands beyond the rail's right end, or its left.
        let beyond = |column: &Id, right: bool| {
            above
                && self
                    .ix
                    .column
                    .get(column)
                    .is_some_and(|&x| if right { x > right_end } else { x < left_end })
        };
        // The ends of `line` that another strap lands on already.
        let landed: BTreeSet<bool> = all_straps(self.v)
            .filter(|other| !std::ptr::eq(*other, strap))
            .flat_map(|other| {
                other
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .enumerate()
                    .filter_map(|(k, join)| match join {
                        StrapJoin::Rail(Landing { rail, .. }) if *rail == line => {
                            other.landing_end(k).map(|end| end == Half::Right)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let width = strap
            .width
            .map(|width| format!(", min_width = {width}"))
            .unwrap_or_default();
        let mut ways: Vec<String> = Vec::new();
        for (end, right) in [("left", false), ("right", true)] {
            if !others.iter().any(|column| beyond(column, right)) {
                continue;
            }
            if landed.contains(&right) {
                let theirs: Vec<Id> = others
                    .iter()
                    .filter(|column| beyond(column, right))
                    .copied()
                    .collect();
                ways.push(format!(
                    "by listing {} in the strap that lands on {}'s {end} end already",
                    self.names(&theirs),
                    self.name(line)
                ));
                continue;
            }
            let mut joins: Vec<Id> = on_rail
                .iter()
                .chain(&others)
                .filter(|column| beyond(column, right))
                .copied()
                .collect();
            joins.sort_by_key(|column| self.ix.column.get(column));
            joins.dedup();
            joins.insert(if right { 0 } else { joins.len() }, line);
            let joins: Vec<String> = joins.iter().map(|&join| self.label(join)).collect();
            ways.push(format!(
                "by `strap(net({:?}), {}, layer = {:?}{width})` on {}'s {end} end",
                strap.net,
                joins.join(", "),
                strap.layer,
                self.name(line)
            ));
        }
        let over: Vec<Id> = others
            .iter()
            .filter(|column| !beyond(column, false) && !beyond(column, true))
            .copied()
            .collect();
        if !over.is_empty() {
            ways.push(format!(
                "by listing {} on {}",
                self.names(&over),
                self.name(line)
            ));
        }
        Some(ways.join(" and "))
    }

    /// Checks the rails that a side-by-side strap lands on: that a via
    /// rises to it from each, and that it alone lands on that end, one that
    /// its other joins give it. `ends` holds the ends that straps land on
    /// so far, by the rail and whether it is the right end.
    fn strap_on_rails(&mut self, strap: &Strap, ends: &mut BTreeSet<(Id, bool)>) {
        let rails = strap
            .joins
            .iter()
            .flat_map(Item::joins)
            .any(|j| matches!(j, StrapJoin::Rail(_)));
        if rails && Index::level(self.facts, &strap.layer) <= Index::level(self.facts, "m1") {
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
        // A rail inside an `among` or an `in_order` is refused there
        // (`joins.rs`).
        let stated = |rail: &StrapJoin| {
            (strap.stated.iter().flat_map(|s| s.items.iter().flatten())).any(|join| join == rail)
        };
        for (k, join) in strap.joins.iter().flat_map(Item::joins).enumerate() {
            let StrapJoin::Rail(Landing { rail, .. }) = join else {
                continue;
            };
            if stated(join) {
                continue;
            }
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
            if !ends.insert((*rail, right)) {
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
    }

    /// Checks each column that `run` lands, in an `among` with sets or with its
    /// side open, and records every column that it lists.
    fn run_landings(&mut self, run: &Run<'a>, landed: &mut Landed<'a>) {
        for (k, item) in run.items.iter().enumerate() {
            let among = item.among && !item.sets.is_empty();
            for &via in &item.vias {
                let column = self.v.via(via).column;
                landed.listed.insert(column);
                if !among && self.over_alone(run, via, column) {
                    landed.placed.insert(column);
                }
                if item.open {
                    self.off_its_run(run, via, column);
                }
                if among {
                    if let Some(over) = &self.v.column(column).centred_on
                        && item.contacts_of(over).next().is_some()
                    {
                        landed.placed.insert(column);
                        self.over_in_among(run, k, column, over);
                    }
                    self.above_its_run(run, item, via);
                }
                if let Some(line) = run.line {
                    landed
                        .joins
                        .entry((column, self.join_height(line)))
                        .or_default()
                        .push(Joined {
                            line,
                            via,
                            layer: run.layer,
                            lands: among || item.open,
                        });
                }
            }
        }
    }

    /// Refuses `column`, which `run` lists by `via` in no `among`, where the run
    /// takes contacts that its `centred_on` names: it stands on them, so that it
    /// lands among them. Returns whether it did.
    fn over_alone(&mut self, run: &Run, via: Id, column: Id) -> bool {
        let Some(over) = &self.v.column(column).centred_on else {
            return false;
        };
        if !run
            .items
            .iter()
            .any(|i| i.contacts_of(over).next().is_some())
        {
            return false;
        }
        let name = self.name(column);
        self.fail(
            self.v.thing(via).range,
            format!(
                "{name} stands over contacts that this run takes, as its `centred_on` says: \
                 write it in an `among` with them, `among(contacts(...), ...)`",
            ),
        );
        true
    }

    /// Refuses the column of `via`, whose side of `run`'s contacts is open, on
    /// the run's own layer, where no via lands it on the run.
    fn off_its_run(&mut self, run: &Run, via: Id, column: Id) {
        let layer = &self.v.column(column).layer;
        if layer != run.layer {
            return;
        }
        let message = format!(
            "{} is on {layer}, the layer of the run that it joins, and nothing says on which side \
             of the run's contacts it stands: only a via lands a column anywhere along a run, so \
             say the side, `in_order(contacts(...), ...)`, or put the column on another layer",
            self.name(column),
        );
        self.fail(self.v.thing(via).range, message);
    }

    /// Checks that the `among` that lists `column`, `run`'s item `k`, holds
    /// the contacts that its `centred_on` names of a set in it.
    fn over_in_among(&mut self, run: &Run, k: usize, column: Id, over: &ContactSet) {
        let inside = &run.items[k];
        let has_pin_filter = over.pins.as_ref().is_some_and(PinFilter::uses_pins)
            || run
                .items
                .iter()
                .flat_map(|item| item.contacts_of(over))
                .any(|set| set.pins.is_some_and(PinFilter::uses_pins));
        let has_filter =
            over.pins.is_some() || inside.contacts_of(over).any(|set| set.pins.is_some());
        if has_pin_filter {
            // Pin-level filters (`key` or keyed
            // `pin(...)` entries) depend on placed child pin membership and
            // are checked during expansion once the full `centred_on` contact set is
            // resolved.
        } else if has_filter && over.parts.is_empty() && self.filterable_row(over.of.band) {
            let mut held = BTreeSet::new();
            for set in inside.contacts_of(over) {
                held.extend(self.selected_pins(set.of, set.net, set.pins));
            }
            let wanted = self.selected_pins(over.of, &over.net, over.pins.as_ref());
            if let Some((dev, term)) = wanted.difference(&held).next() {
                self.fail(
                    over.range,
                    format!(
                        "{}'s `centred_on` names pin \"{dev}.{term}\" of {}'s \
                         contacts of {:?}, which the joins in its `among` \
                         don't take: a column stands over contacts of its own \
                         `among`, so list it there with the join that takes \
                         them, or narrow `centred_on` with `only`/`without`",
                        self.name(column),
                        self.whose(over.of),
                        over.net
                    ),
                );
            }
        } else {
            // A whole set's `centred_on` stands the column on the
            // set's middle, which an `among` that holds some of
            // its parts alone doesn't take.
            let outside = run
                .items
                .iter()
                .enumerate()
                .any(|(l, other)| l != k && other.contacts_of(over).next().is_some());
            if over.parts.is_empty() && outside {
                self.fail(
                    over.range,
                    format!(
                        "{}'s `centred_on` stands it on the middle of {}'s \
                         contacts of {:?}, but this run joins some of them \
                         outside its `among`: a column stands over contacts of \
                         its own `among`, so list every part of the set there, \
                         or name in `centred_on` a part of those in it",
                        self.name(column),
                        self.whose(over.of),
                        over.net
                    ),
                );
            }
        }
    }

    /// Checks that the column of `via`, in `item`, an `among`, is
    /// on a layer above `run`'s.
    fn above_its_run(&mut self, run: &Run, item: &RunItem, via: Id) {
        let v = self.v;
        let column = v.via(via).column;
        let c = v.column(column);
        // On a row of cells' pins, a column on the run's own layer
        // stands on one of them, on its metal, as the run stops
        // on a pin of its own layer: the expansion judges it on
        // the pins as placed, whose layers the front end doesn't
        // know.
        let (column_level, run_level) = (
            Index::level(self.facts, &c.layer),
            Index::level(self.facts, run.layer),
        );
        let cells = item
            .sets
            .iter()
            .all(|set| !set.gate && matches!(v.thing(set.of.band).def, Def::Cells(_)));
        if column_level < run_level || (column_level == run_level && !cells) {
            self.fail(
                v.thing(via).range,
                format!(
                    "{} lands on the run among the sets of its `among`, from \
                     the run's layer, {}, up to its own, {}, which isn't \
                     above it{}",
                    self.name(column),
                    run.layer,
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

    /// Checks `joins`, what joins `column` at one height: nothing else
    /// where one is a landing on a run, and, on m1, no rail within its
    /// ends.
    fn landings_at_one_height(&mut self, column: Id, joins: &[Joined]) {
        let v = self.v;
        if joins.iter().any(|j| j.lands) && joins.len() > 1 {
            for j in joins {
                self.fail(
                    v.thing(j.via).range,
                    format!(
                        "{} lands here on a run beside its contacts or gate straps, and is \
                         joined at that height by something else too, which a landing can't be",
                        self.name(column)
                    ),
                );
            }
        }
        if v.column(column).layer != "m1" || joins.iter().any(|j| j.layer != "m1") {
            return;
        }
        for j in joins {
            let rail = matches!(v.thing(j.line).def, Def::Rail(_));
            // The list's places classify a landing on a rail within its ends
            // or beyond one: the column joins the rail, so its pair with the
            // rail is bound (`unordered` names no rail that a column joins),
            // and the list is what the order binds there.
            let within = match (self.ix.column.get(&column), self.ix.ends.get(&j.line)) {
                (Some(at), Some((left, right))) => left < at && at < right,
                _ => false,
            };
            if rail && within {
                self.fail(
                    v.thing(j.via).range,
                    format!(
                        "{} is on m1, the rail's metal, so no via lands it on the rail: \
                         a column that lands on a rail is on m2 or above",
                        self.name(column)
                    ),
                );
                return;
            }
        }
    }

    /// Checks that `column`, `id`, joins something, or runs from edge to
    /// edge as its net's pin, and that a run places it on what its `centred_on`
    /// names.
    fn column_is_drawn(&mut self, id: Id, column: &Column, range: Span, landed: &Landed) {
        // Both edges, as `to` may name one twice.
        let edge_to_edge = column.to.contains(&Edge::Top) && column.to.contains(&Edge::Bottom);
        let unlisted = !landed.listed.contains(&id);
        if unlisted && !edge_to_edge {
            self.fail(
                range,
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
        // Either refusal leaves the `centred_on` check to run, as an
        // `centred_on` that a `when` left unplaced is a fault of its own.
        else if unlisted && !self.v.is_interface_exported(id) {
            let pin = if self.facts.ports.contains_key(&column.net) {
                "export it in `interface(exports = [...])`, as a cell passes a net through, "
            } else {
                ""
            };
            self.fail(
                range,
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
        if let Some(over) = &column.centred_on
            && !landed.placed.contains(&id)
        {
            self.fail(
                over.range,
                format!(
                    "no wire or strap lists {} in an `among` with the contacts that \
                     its `centred_on` names, so nothing places it on them",
                    self.name(id)
                ),
            );
        }
    }
}
