// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A run's stops, left to right ([`Expander::stops`]): the contacts between two
//! columns as the rows place them, the rest where the text puts them.

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::within::End;
use graph_rust_proto::ledare::routing::{Within, node};
use stick_frontend::Span;
use stick_frontend::variant::{Half, Id, Line, Place, Point};

use super::super::stations::node_junction;
use super::super::{origin, symmetry};
use super::among::{Among, InAmong, Occurrences};
use super::nodes::{ContactNode, Sharers};
use super::open::Beside;
use super::takes::Takes;
use super::{Construction, Expander, Held, Part, Plan, Run, Stop, holds_set, middle};

/// A run's stops where the text writes them.
enum Slot {
    /// The contacts between two columns, which stand as placed.
    Group(Vec<Stop>),
    /// What the text places.
    Fixed(Stop),
    /// A column's, with the column in the diagram's words.
    Column(Stop, String),
    /// Where a column whose side is open stands against the others: no stop, as
    /// it lands on the run.
    Open(Id),
}

impl Slot {
    /// The node of a stop that is held there.
    fn node(&self) -> Option<&String> {
        match self {
            Slot::Fixed(stop) | Slot::Column(stop, _) => Some(&stop.node),
            Slot::Group(_) | Slot::Open(_) => None,
        }
    }
}

/// The stops of the contacts, of `nodes`, that the join of part `part` of item
/// `item` takes, and the marks of where the vias of a construction that joins
/// one of them stand.
fn set_stops(plan: &Plan, nodes: &[ContactNode], item: usize, part: usize) -> Vec<Stop> {
    let taken = &plan.takes.taken;
    let here = |k: usize| taken[k].item == item && taken[k].part == part;
    let mut stops: Vec<Stop> = (0..taken.len())
        .filter(|&k| here(k))
        .filter_map(|k| nodes[k].stop.clone())
        .collect();
    // Of each stepped via stack of this join, the marks
    // of its upper via's place, after the pairs'.
    for (s, stack) in plan.stacks.iter().enumerate() {
        if here(stack.join) {
            let t = &taken[stack.join];
            for left in [true, false] {
                stops.push(Stop::mark(Construction::Stack(s), left, middle(t), t.range));
            }
        }
    }
    // Of each pair on a track whose upper join this is,
    // the marks of its vias' left and right edges.
    for (p, pair) in plan.pairs.all.iter().enumerate() {
        if pair.family == constructions::DIRECT || pair.site.is_none() || !here(pair.upper) {
            continue;
        }
        let t = &taken[pair.upper];
        let (a, b) = (middle(t), middle(&taken[pair.lower]));
        for (left, x) in [(true, a.min(b)), (false, a.max(b))] {
            stops.push(Stop::mark(Construction::Pair(p), left, x, t.range));
        }
    }
    stops
}

impl Expander<'_> {
    /// The stops of the run of `plan`, left to right, those of the contacts it
    /// takes of `nodes`, with the marks of its constructions' vias among them;
    /// the columns that land among the sets of their `among`, which no segment
    /// of the run says; and those that land where their sides are open, each with
    /// the stops held next to it. `None` where the run is refused.
    pub(super) fn stops(
        &mut self,
        plan: &Plan,
        nodes: &[ContactNode],
        sharers: &mut Sharers,
    ) -> Option<(Vec<Stop>, Vec<Among>, Vec<Beside>)> {
        let run = plan.takes.run;
        let occurrences = Occurrences::new(plan, nodes);
        // The stops in the order written.
        let mut slots: Vec<Slot> = Vec::new();
        let mut landings: Vec<Among> = Vec::new();
        for (i, (kind, parts)) in run.items.iter().enumerate() {
            let among = *kind == Held::Among && holds_set(parts);
            for (j, part) in parts.iter().enumerate() {
                match part {
                    Part::Set { .. } => {
                        let stops = set_stops(plan, nodes, i, j);
                        match slots.last_mut() {
                            Some(Slot::Group(group)) => group.extend(stops),
                            _ => slots.push(Slot::Group(stops)),
                        }
                    }
                    Part::Column(via) if among => {
                        match self.column_in_among(plan, &occurrences, i, *via)? {
                            InAmong::Nothing => {}
                            InAmong::Lands(landing) => landings.push(landing),
                            InAmong::Stops(stop) => {
                                if let Some(Slot::Group(group)) = slots.last_mut() {
                                    group.push(stop);
                                }
                            }
                        }
                    }
                    Part::Column(via) if *kind == Held::Open => slots.push(Slot::Open(*via)),
                    Part::Column(via) => {
                        let (column, label, _) = self.column_of(*via);
                        let node = self.station_node(column, run.line)?;
                        let stop = Stop::fixed(node, label, self.variant.thing(*via).range);
                        slots.push(Slot::Column(stop, self.variant.name(column)));
                    }
                    Part::End(side, range) => {
                        slots.extend(self.written_end(run, *side, *range).map(Slot::Fixed));
                    }
                    Part::Rail(rail, Some(half), join) => {
                        let stop = self.rail_stop(run, *rail, *half, *join, sharers)?;
                        slots.push(Slot::Fixed(stop));
                    }
                    // A strap lands on a rail's end on the side where its
                    // other joins stand; `resolve` refuses a landing that has
                    // no such side.
                    Part::Rail(rail, None, _) => {
                        let message = format!(
                            "{} lands on {} with no end on the one side where its other joins \
                             stand",
                            run.words,
                            self.variant.name(*rail)
                        );
                        self.fail(run.range, message);
                    }
                }
            }
        }
        let open = (slots.iter().enumerate())
            .filter_map(|(k, slot)| match slot {
                Slot::Open(via) => Some(Beside {
                    via: *via,
                    left: slots[..k].iter().rev().find_map(Slot::node).cloned(),
                    right: slots[k + 1..].iter().find_map(Slot::node).cloned(),
                }),
                _ => None,
            })
            .collect();
        Some((self.in_order(&plan.takes, slots)?, landings, open))
    }

    /// The stop of the free end of `run` on its side `half`, written at
    /// `range`, a point of a wire's track.
    fn written_end(&mut self, run: &Run, half: Half, range: Span) -> Option<Stop> {
        let side = match half {
            Half::Left => "left",
            Half::Right => "right",
        };
        let end = format!("{}.{side}", run.name);
        if !self.claim(&end, range) {
            return None;
        }
        let mut kind = node_junction(&end, &run.layer);
        if let node::Kind::Junction(j) = &mut kind {
            j.reaching = true;
        }
        self.node(kind, &end, range, format!("the free end of {}", run.words));
        if let (Some(track), Some(wire)) = (run.track, run.wire) {
            let point = Point {
                line: Line::Line(track),
                place: Place::End(wire, half),
            };
            self.made_point(point, symmetry::nowhere(end.clone()), range, false);
        }
        Some(Stop::fixed(end, side.to_string(), range))
    }

    /// The stop where a strap, `run`, lands on `rail`, at its end `half`, by
    /// the join at `join`: there a point of the symmetry statements; `None`
    /// where it is refused.
    fn rail_stop(
        &mut self,
        run: &Run,
        rail: Id,
        half: Half,
        join: Span,
        sharers: &mut Sharers,
    ) -> Option<Stop> {
        let stop = self.rail_landing(run, rail, half)?;
        // The landing's via is its join's, which the join's
        // `cuts` names.
        self.join_vias
            .entry(join)
            .or_default()
            .push(stop.node.clone());
        sharers.add_place(&stop.node, join);
        let point = Point {
            line: Line::Line(rail),
            place: Place::RailEnd(rail, half),
        };
        let landed = symmetry::nowhere(stop.node.clone());
        self.made_point(point, landed, run.range, false);
        Some(stop)
    }

    /// The stop where a strap, `run`, lands on `rail`'s metal: a via at a
    /// pin of the rail, up to the strap's layer, held at the rail's end on
    /// the side `end` ([`Expander::rail_end`]).
    fn rail_landing(&mut self, run: &Run, rail: Id, end: Half) -> Option<Stop> {
        let range = run.range;
        // `resolve` refuses a strap on m1 that lands on a rail.
        let source = self.rail_contact(rail, range)?.name.clone();
        let rail_label = self.label(rail);
        let via = format!("{}/{rail_label}", run.name);
        let pin = format!("{via}.pin");
        let words = format!("where {} lands on {}", run.words, self.variant.name(rail));
        if !self.rail_pin(&pin, &source, range, format!("the pin {words}")) {
            return None;
        }
        if !self.claim(&via, range) {
            return None;
        }
        let kind = self.via(&via, "m1", &run.layer, Some(&pin));
        self.node(kind, &via, range, format!("the via {words}"));
        self.rail_end(&via, rail, end, range)?;
        Some(Stop::fixed(via, rail_label, range))
    }

    /// Holds `via`, where a strap lands on `rail`, at the rail's end on the
    /// side `end` (stick_format.md, "Straps"), by a within of the rail's
    /// object as the rows place it, `native.<row>.rail`, never the metal
    /// drawn there, so that a rail taken on past that end keeps it: its pads
    /// on m1, the rail's metal, alone, as a wider pad of the strap's layer
    /// would else be the one held flush (decisions/routing.md, "A
    /// strap's landing at its rail's end is held there by the IR's own
    /// relation, ..."). Named and labelled as an order is, by the diagram's
    /// words for that end, `right_end(ground)`, and its item; `None` where
    /// the rows place the rail no object.
    fn rail_end(&mut self, via: &str, rail: Id, end: Half, range: Span) -> Option<()> {
        let object = self.rail_object(rail, range)?;
        let (side, value) = match end {
            Half::Left => ("left", End::LEFT),
            Half::Right => ("right", End::RIGHT),
        };
        let label = format!("{side}_end({})", self.label(rail));
        let name = format!("{label}/{via}");
        if !self.claim(&name, range) {
            return None;
        }
        self.graph.withins.push(Within {
            name: name.clone(),
            item: via.to_string(),
            object,
            end: EnumValue::from(value),
            layers: vec!["m1".to_string()],
            label,
            ..Default::default()
        });
        let what = format!(
            "the landing {via} held at {}'s {side} end, as the rows place it",
            self.variant.name(rail)
        );
        self.withins.push(origin(&name, range, what));
        Some(())
    }

    /// The stops of `slots`, left to right: the contacts between two columns
    /// stand as placed, and each group of them right of the one before; `None`
    /// where the rows place one otherwise, which is refused.
    fn in_order(&mut self, takes: &Takes, slots: Vec<Slot>) -> Option<Vec<Stop>> {
        let set_at = |range: Span| takes.taken.iter().find(|t| t.range == range);
        let mut stops: Vec<Stop> = Vec::new();
        // The last contact before, its place across and its set.
        let mut before: Option<(i64, String)> = None;
        // The columns written since the last group, in the diagram's words.
        let mut between: Vec<String> = Vec::new();
        for slot in slots {
            match slot {
                Slot::Open(_) => {}
                Slot::Fixed(stop) => stops.push(stop),
                Slot::Column(stop, words) => {
                    between.push(words);
                    stops.push(stop);
                }
                Slot::Group(mut group) => {
                    group.sort_by_key(|s| s.x);
                    if let (Some((x, set)), Some(first)) = (&before, group.first())
                        && first.x.is_some_and(|f| f <= *x)
                    {
                        let parting = match between.as_slice() {
                            [] => "a column".to_string(),
                            names => names.join(" and "),
                        };
                        let message = format!(
                            "the rows place {} at or left of {set}, but {} has {parting} between \
                             them, right of the latter and left of the former",
                            set_at(first.range).map_or("these", |t| t.set.as_str()),
                            takes.run.words
                        );
                        self.fail(first.range, message);
                        return None;
                    }
                    between.clear();
                    if let Some(last) = group.last() {
                        let set = set_at(last.range).map_or(String::new(), |t| t.set.clone());
                        before = last.x.map(|x| (x, set));
                    }
                    stops.extend(group);
                }
            }
        }
        Some(stops)
    }

    /// Whether `stops`, of a run that takes what `takes` says, are one
    /// terminal alone, on its own metal, which it refuses: a wire of it would
    /// be its pin and nothing else, no via, escape or run, which the lowering
    /// refuses as a terminal that nothing meets; and one that takes a cell's
    /// rail pin alone so continues it nowhere.
    pub(super) fn refuse_lone_terminal(&mut self, takes: &Takes, stops: &[Stop]) -> bool {
        let ([stop], [t]) = (stops, takes.taken.as_slice()) else {
            return false;
        };
        if stop.node != stop.key {
            return false;
        }
        let (words, layer) = (&takes.run.words, &takes.run.layer);
        let message = match stop.rail {
            None => format!(
                "{words} takes one of {} alone, on its own metal, {layer}, so it draws nothing \
                 beyond the terminal",
                t.set
            ),
            Some(_) => format!(
                "{words} takes one of {}, a cell's rail pin, alone, on its own metal, {layer}, \
                 so it continues the rail nowhere: a wire that continues a rail runs on from it \
                 to a column or to an edge in its `to`",
                t.set
            ),
        };
        self.fail(t.range, message);
        true
    }
}
