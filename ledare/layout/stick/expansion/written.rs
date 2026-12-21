// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the expansion makes of a diagram's statements but the orders and
//! the symmetry statements (proposals/done/stick_blocks.md, step 2f): in the
//! graph, the spacings, widths and same metals that the IR holds, each
//! named and labelled by its statement's text, as `print` writes it, as a
//! picture's expansion names them (`_spacings`, `_widths`, `_same_metals`);
//! the layout's statements that the caller states, each of
//! [`crate::statements::stated`] but those that the rows draw by, which
//! `stick_declarations` gives; the cell's abutting edges and its pins'
//! places; of rows of cells, the pins that a
//! `pass_through` passes, each `meet`'s two sets of pins and each
//! `exclude_fill`'s instances and passive devices, which the caller draws,
//! checks and states;
//! and the vias' cuts that the joins state, by the vias' names in the graph.

use std::collections::BTreeMap;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::RelaxationStatement;
use expansion_rust_proto::ledare::stick::{FillExclusion, Meeting, PassedPin};
use graph_rust_proto::ledare::routing::{SameMetal, Spacing, Width, same_metal};
use parameters_rust_proto::ledare::{EdgePin, SingleCuts};
use placed_rust_proto::ledare::rows::contact::Kind;
use statements_rust_proto::ledare::{Statement, TwoCuts, statement, two_cuts};
use stick_frontend::Span;
use stick_frontend::variant::{
    Coverage, Cuts, Def, Gate, Half, Id, Item, Join, PinFilter, RailJoin, Released, StatementKind,
    StrapJoin, Variant,
};
use units_rust_proto::ledare::{Length, length};

use super::{Expander, all_straps, origin};
use crate::statements::{SINGLE_CUTS_WHY, draws_rows, stated};

/// What the statements give beside the graph: the layout's statements, the
/// abutting edges and the pins' places; and of rows of cells, the pins
/// passed through, the meets and the fill's exclusions.
pub(super) struct Written {
    pub statements: Vec<Statement>,
    pub abut: Vec<String>,
    pub pins_at: Vec<EdgePin>,
    pub passed: Vec<PassedPin>,
    pub meets: Vec<Meeting>,
    pub fill_exclusions: Vec<FillExclusion>,
}

impl Expander<'_> {
    /// Each statement's part of the graph, with its provenance, and what
    /// the caller states of it, in the order of the text.
    pub(super) fn written(&mut self) -> Written {
        let variant = self.variant;
        let mut found = Written {
            statements: Vec::new(),
            abut: Vec::new(),
            pins_at: Vec::new(),
            passed: Vec::new(),
            meets: Vec::new(),
            fill_exclusions: Vec::new(),
        };
        let mut spacings = Vec::new();
        let mut widths = Vec::new();
        let mut same_metals = Vec::new();
        let mut seen_met: BTreeMap<String, (Id, Id, String, bool)> = BTreeMap::new();
        for written in &variant.statements {
            let text = &written.text;
            let range = written.range;
            match &written.kind {
                StatementKind::Spacing { a, b, times } => {
                    if self.claim(text, range) {
                        self.graph.spacings.push(Spacing {
                            name: text.clone(),
                            a: a.clone(),
                            b: b.clone(),
                            times: *times,
                            label: text.clone(),
                            ..Default::default()
                        });
                        spacings.push(origin(text, range, format!("the statement {text}")));
                    }
                }
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } => {
                    if self.claim(text, range) {
                        self.graph.widths.push(Width {
                            name: text.clone(),
                            nets: nets.clone(),
                            nm: *value,
                            layers: layers.clone().unwrap_or_default(),
                            label: text.clone(),
                            ..Default::default()
                        });
                        widths.push(origin(text, range, format!("the statement {text}")));
                    }
                }
                StatementKind::SameMetal { devices, coverage } => {
                    if self.claim(text, range) {
                        self.graph.same_metals.push(SameMetal {
                            name: text.clone(),
                            members: devices.clone(),
                            coverage: EnumValue::from(match coverage {
                                Coverage::None => same_metal::Coverage::NONE,
                                Coverage::Equal => same_metal::Coverage::EQUAL,
                            }),
                            ..Default::default()
                        });
                        same_metals.push(origin(text, range, format!("the statement {text}")));
                    }
                }
                StatementKind::Abut { edges } => {
                    for edge in edges {
                        let edge = edge.as_str().to_string();
                        if !found.abut.contains(&edge) {
                            found.abut.push(edge);
                        }
                    }
                }
                StatementKind::PinsAt { pins } => {
                    found.pins_at.extend(pins.iter().map(|pin| EdgePin {
                        port: pin.port.clone(),
                        at: MessageField::some(Length {
                            value: Some(length::Value::Nm(pin.at)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }));
                }
                StatementKind::NoEndPads { nets, layers, at } if !at.is_empty() => {
                    if let Some(statement) = self.no_end_pads_at(written, nets, layers, at) {
                        found.statements.push(statement);
                    }
                }
                StatementKind::PassThrough { rows, ports } => {
                    for port in ports {
                        let mut contacts = Vec::new();
                        for &row in rows {
                            contacts.extend(self.pins(row, None, port, None, range));
                        }
                        if contacts.is_empty() {
                            self.fail(
                                range,
                                format!(
                                    "this `pass_through` passes {port:?}, which its rows' \
                                     instances join, but no cell of its rows has a pin of it \
                                     as placed"
                                ),
                            );
                            continue;
                        }
                        found.passed.push(PassedPin {
                            port: port.clone(),
                            contacts,
                            ..Default::default()
                        });
                    }
                }
                StatementKind::Meet { a, b } => {
                    let seam = if a.of.band.0 <= b.of.band.0 {
                        (a.of.band, b.of.band)
                    } else {
                        (b.of.band, a.of.band)
                    };
                    let meet_uses_sites = a.pins.as_ref().is_some_and(PinFilter::uses_sites)
                        || b.pins.as_ref().is_some_and(PinFilter::uses_sites);
                    let mut sets = Vec::new();
                    for set in [a, b] {
                        let pins = self.pins(
                            set.of.band,
                            set.of.half,
                            &set.net,
                            set.pins.as_ref(),
                            set.range,
                        );
                        if pins.is_empty() {
                            let filter = match &set.pins {
                                Some(f) => format!(" ({})", f.words()),
                                None => String::new(),
                            };
                            self.fail(
                                set.range,
                                format!(
                                    "{} has no pins of {:?}{filter} as placed, which this `meet` \
                                     joins",
                                    self.variant.name(set.of.band),
                                    set.net
                                ),
                            );
                        }
                        let row = self.row(set.of.band, set.range);
                        for pin_name in &pins {
                            let is_checked = row.is_some_and(|r| {
                                r.contacts.iter().any(|c| {
                                    c.name == *pin_name
                                        && (c.checked_site
                                            || c.site_region.is_set()
                                            || !c.site_key.is_empty())
                                })
                            });
                            if let Some((prev_lo, prev_hi, earlier_text, prev_uses_sites)) =
                                seen_met.get(pin_name)
                                && ((*prev_lo, *prev_hi) == seam
                                    || meet_uses_sites
                                    || *prev_uses_sites
                                    || is_checked)
                            {
                                self.fail(
                                    set.range,
                                    format!(
                                        "placed site {pin_name} already participates in \
                                         {earlier_text}: a placed site may participate in at most \
                                         one meet"
                                    ),
                                );
                            } else {
                                seen_met.insert(
                                    pin_name.clone(),
                                    (seam.0, seam.1, text.clone(), meet_uses_sites),
                                );
                            }
                        }
                        sets.push(pins);
                    }
                    let [a_pins, b_pins] = <[Vec<String>; 2]>::try_from(sets)
                        .unwrap_or_else(|_| unreachable!("two sets"));
                    found.meets.push(Meeting {
                        name: text.clone(),
                        net: a.net.clone(),
                        a: a_pins,
                        b: b_pins,
                        start: range.start,
                        end: range.end,
                        ..Default::default()
                    });
                }
                StatementKind::ExcludeFill { rows } => {
                    let (members, passive_rows) =
                        crate::declarations::fill_members(variant, rows, |message| {
                            self.fail(range, message);
                        });
                    found.fill_exclusions.push(FillExclusion {
                        members,
                        rows: passive_rows,
                        why: written.why.clone().unwrap_or_default(),
                        ..Default::default()
                    });
                }
                _ => {}
            }
            if !draws_rows(&written.kind)
                && let Some(statement) = stated(variant, written)
            {
                found.statements.push(statement);
            }
        }
        self.statement_origins = [spacings, widths, same_metals].concat();
        found.statements.extend(self.cuts());
        found
    }

    /// The names of the pins of `net` of the cells of row of cells `row`, or
    /// of its `half`, narrowed by `pins` when given, left to right as placed:
    /// its terminals and its rails.
    fn pins(
        &mut self,
        row: Id,
        half: Option<Half>,
        net: &str,
        pins: Option<&PinFilter>,
        range: Span,
    ) -> Vec<String> {
        let Some(placed) = self.row(row, range) else {
            return Vec::new();
        };
        match self.placed.select_checked(
            placed,
            &[Kind::TERMINAL, Kind::RAIL],
            net,
            half,
            pins,
            false,
        ) {
            Ok(selected) => selected.into_iter().map(|c| c.name.clone()).collect(),
            Err(message) => {
                self.fail(pins.map_or(range, |f| f.range), message);
                Vec::new()
            }
        }
    }

    /// The statement of a `no_end_pads` that names joins, `at`, which
    /// releases the rooms of end pads at the vias that they make, the
    /// same vias that their `cuts` would name: of a `via` join its
    /// column's station, of a strap's landing its via on the rail, and of
    /// a join on contacts or gate straps, or a part of one, their vias, a
    /// column's station among them where the column rises from one, by
    /// their names in the graph, sorted, as `no_end_pads(at = )` names a
    /// routing's (decisions/routing.md, "The lowering keeps the
    /// room of the end pad ..."). A join that makes no via, as a column on
    /// its wire's layer or contacts that a rail takes on its own metal, is
    /// refused at the statement, as it would release nothing.
    fn no_end_pads_at(
        &mut self,
        written: &stick_frontend::variant::Statement,
        nets: &[String],
        layers: &[String],
        at: &[Released],
    ) -> Option<Statement> {
        let variant = self.variant;
        let mut vias: Vec<String> = Vec::new();
        let mut empty = Vec::new();
        for join in at {
            let (made, words): (Vec<String>, String) = match join {
                Released::Via(via) => {
                    let column = variant.via(*via).column;
                    let station = super::stations::line_of_via(variant, *via)
                        .and_then(|line| self.stations.get(&(column, line)))
                        .map(|s| s.name.clone())
                        .filter(|name| self.vias.contains(name));
                    (
                        station.into_iter().collect(),
                        format!("the join with {}", variant.name(column)),
                    )
                }
                Released::Join { range, .. } => (
                    self.join_vias.get(range).cloned().unwrap_or_default(),
                    "a join that it names".to_string(),
                ),
            };
            if made.is_empty() {
                empty.push(words);
            }
            vias.extend(made);
        }
        if !empty.is_empty() {
            self.fail(
                written.range,
                format!(
                    "this `no_end_pads` names {}, which makes no via, so that it releases \
                     nothing there: name the joins whose vias' end pads it releases",
                    empty.join(" and ")
                ),
            );
            return None;
        }
        vias.sort();
        vias.dedup();
        Some(Statement {
            kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                nets: nets.to_vec(),
                layers: layers.to_vec(),
                why: written.why.clone().unwrap_or_default(),
                at: vias,
                ..Default::default()
            }))),
            ..Default::default()
        })
    }

    /// The vias' cuts that the joins state, `cuts` on each or on its wire,
    /// rail or strap: a statement of single cuts at vias for each net, and
    /// of two cuts for each axis, each naming its vias, sorted, in the
    /// order of their first joins in the text. A join's `cuts` names the
    /// vias that the graph holds of it, its column's station, a strap's
    /// landing's via on its rail, or its
    /// contacts' and gate straps' vias, a column's station among those where
    /// the column rises from one of them, which two joins' `cuts` must then
    /// state alike; where a join makes none, as a
    /// column on its wire's layer, or contacts that a rail or a strap takes
    /// on their own metal, it says nothing (stick_format.md, "Stating a
    /// choice"). A via that the lowering doesn't choose for is the
    /// lowering's to refuse.
    fn cuts(&mut self) -> Vec<Statement> {
        let variant = self.variant;
        // Each join with `cuts`, by its place: its value, its net and its
        // vias.
        let mut joins: Vec<(Span, Cuts, String, Vec<String>)> = Vec::new();
        let join_vias = &self.join_vias;
        let mut set = |range: Span, cuts: Option<Cuts>, net: &str| {
            let Some(cuts) = cuts else {
                return;
            };
            // Its contacts' vias, a column's station among them where the
            // column rises from one, or where one shares the via that it
            // rises from.
            let vias = join_vias
                .get(&range)
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            joins.push((range, cuts, net.to_string(), vias));
        };
        for thing in &variant.things {
            match &thing.def {
                Def::Wire(wire) => {
                    for join in wire.joins.iter().flat_map(Item::joins) {
                        match join {
                            Join::Contacts(c) => set(c.range, c.cuts, &c.net),
                            Join::Gate(g) => set(g.range, g.cuts, &g.net),
                            Join::Via(_) | Join::End(_) => {}
                        }
                    }
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        match join {
                            RailJoin::Contacts(c) => set(c.range, c.cuts, &c.net),
                            RailJoin::Gate(g) => set(g.range, g.cuts, &g.net),
                            RailJoin::Via(_) => {}
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in all_straps(variant) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                match join {
                    StrapJoin::Contacts(c) => set(c.range, c.cuts, &c.net),
                    StrapJoin::Gate(g) => set(g.range, g.cuts, &g.net),
                    // Its landing's via on the rail.
                    StrapJoin::Rail(landing) => set(landing.range, landing.cuts, &strap.net),
                    StrapJoin::Via(_) => {}
                }
            }
        }
        for (i, thing) in variant.things.iter().enumerate() {
            let Def::Via(via) = &thing.def else {
                continue;
            };
            let Some(cuts) = via.cuts else {
                continue;
            };
            let id = Id(i as u32);
            let station = super::stations::line_of_via(variant, id)
                .and_then(|line| self.stations.get(&(via.column, line)))
                .map(|s| s.name.clone())
                .filter(|name| self.vias.contains(name));
            let net = variant.column(via.column).net.clone();
            joins.push((thing.range, cuts, net, station.into_iter().collect()));
        }
        // Each gate join's heads that its `head_cuts` states keep one cut,
        // a statement of single cuts at their pins, as at vias.
        joins.extend(self.head_cuts());
        joins.sort_by_key(|(range, ..)| (range.start, range.end));
        // A via that two joins name, a column's and its contacts', takes one
        // `cuts`: two that differ are refused at both places, rather than
        // one of them taken.
        let mut stated: BTreeMap<&str, (Cuts, Span)> = BTreeMap::new();
        let mut differ = Vec::new();
        for (range, cuts, _, vias) in &joins {
            for via in vias {
                match stated.get(via.as_str()) {
                    Some(&(other, at)) if other != *cuts => differ.push((via.clone(), at, *range)),
                    Some(_) => {}
                    None => {
                        stated.insert(via, (*cuts, *range));
                    }
                }
            }
        }
        for (via, first, second) in differ {
            let message = format!(
                "this join and another state the via {via} two ways in their `cuts`: \
                 state one, on either"
            );
            self.fail(first, message.clone());
            self.fail(second, message);
        }
        // The vias of each statement, by its net where it states one cut,
        // else by its axis, in the order of their first joins.
        let mut groups: Vec<(Cuts, String, Vec<String>)> = Vec::new();
        for (_, cuts, net, vias) in joins {
            if vias.is_empty() {
                continue;
            }
            let net = if cuts == Cuts::One {
                net
            } else {
                String::new()
            };
            match groups.iter_mut().find(|(c, n, _)| *c == cuts && *n == net) {
                Some(group) => group.2.extend(vias),
                None => groups.push((cuts, net, vias)),
            }
        }
        let mut found = Vec::new();
        for (cuts, net, mut vias) in groups {
            vias.sort();
            vias.dedup();
            let kind = match cuts {
                Cuts::One => statement::Kind::SingleCuts(Box::new(SingleCuts {
                    nets: vec![net],
                    why: Some(SINGLE_CUTS_WHY.to_string()),
                    at: vias,
                    ..Default::default()
                })),
                Cuts::TwoX | Cuts::TwoY => statement::Kind::TwoCuts(Box::new(TwoCuts {
                    at: vias,
                    along: EnumValue::from(if cuts == Cuts::TwoY {
                        two_cuts::Axis::Y
                    } else {
                        two_cuts::Axis::X
                    }),
                    ..Default::default()
                })),
            };
            found.push(Statement {
                kind: Some(kind),
                ..Default::default()
            });
        }
        found
    }
}

impl Expander<'_> {
    /// The heads that the gate joins state keep one cut (`head_cuts`), each
    /// join's by its place, with its net and its heads' pins, in the order
    /// of the text; refused at each of two joins that land on one head
    /// where one states `head_cuts` and the other doesn't, as a choice about
    /// one head is written on every join that lands on it, alike
    /// (stick_format.md, "Stating a choice").
    fn head_cuts(&mut self) -> Vec<(Span, Cuts, String, Vec<String>)> {
        let mut gates = gate_joins(self.variant);
        gates.sort_by_key(|g| (g.range.start, g.range.end));
        // Each head, by its pin, the joins that land on it, by their
        // places, and whether each states its cuts.
        let mut landings: BTreeMap<&str, Vec<(Span, bool)>> = BTreeMap::new();
        for g in &gates {
            for head in self.join_heads.get(&g.range).into_iter().flatten() {
                landings
                    .entry(head)
                    .or_default()
                    .push((g.range, g.head_cuts.is_some()));
            }
        }
        let mut refused: Vec<(Span, String)> = Vec::new();
        for (head, joins) in &landings {
            if joins.iter().all(|(_, stated)| *stated) || joins.iter().all(|(_, stated)| !stated) {
                continue;
            }
            for (range, _) in joins {
                refused.push((
                    *range,
                    format!(
                        "this join and another land on the head {head}, and only one of them \
                         states `head_cuts`: write it on each join that lands on the head, alike"
                    ),
                ));
            }
        }
        refused.sort_by_key(|(range, _)| (range.start, range.end));
        refused.dedup();
        for (range, words) in refused {
            self.fail(range, words);
        }
        gates
            .into_iter()
            .filter(|g| g.head_cuts.is_some())
            .map(|g| {
                let heads = self.join_heads.get(&g.range).cloned().unwrap_or_default();
                (g.range, Cuts::One, g.net.clone(), heads)
            })
            .collect()
    }
}

/// The vias that a join made, by the join's place, which its `cuts` names.
pub(super) type JoinVias = BTreeMap<Span, Vec<String>>;

/// Every gate join of `variant`, a wire's, a rail's and a strap's, in the
/// order of its things.
pub(super) fn gate_joins(variant: &Variant) -> Vec<&Gate> {
    let mut gates: Vec<&Gate> = Vec::new();
    for thing in &variant.things {
        match &thing.def {
            Def::Wire(wire) => {
                gates.extend(
                    wire.joins
                        .iter()
                        .flat_map(Item::joins)
                        .filter_map(|j| match j {
                            Join::Gate(g) => Some(g),
                            _ => None,
                        }),
                );
            }
            Def::Rail(rail) => {
                gates.extend(rail.joins.iter().filter_map(|j| match j {
                    RailJoin::Gate(g) => Some(g),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    for strap in all_straps(variant) {
        gates.extend(
            strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .filter_map(|j| match j {
                    StrapJoin::Gate(g) => Some(g),
                    _ => None,
                }),
        );
    }
    gates
}
