// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the expansion makes of each wire, column, rail and strap, and of
//! each `pin`: the wires' and the side-by-side straps' runs are
//! [`super::run`]'s, which this gives their joins.
//!
//! - **A column** is a segment up from each place where something joins it
//!   to the next above, top to bottom by the lines' heights
//!   ([`crate::lines`]), and on to a boundary at each edge of its `to`
//!   (`Design.boundary`); its pieces on a cell's rail pin that stands
//!   upright, which it continues, are rewritten once the runs are made
//!   ([`super::upright`]).
//! - **A rail** straps each contact of a `contacts` join on metal 1 to a
//!   pin of its own on the rail, straight up or down, as a picture's rail
//!   straps are (`_rail_straps`); lands each column within its ends by a
//!   via at a pin of the rail (`_landings`); and takes its metal 1 on from
//!   an end, from a pin there, to each column beyond it in turn and on to
//!   the edge of its `to` on that side, each piece continuing the rail
//!   (`Design.wire`'s `continues`, `_beyond`, `_rails_to_edges`).
//! - **A strap between things one above the other** pairs each contact of
//!   the lower set with the one of the upper that faces it, their windows
//!   overlapping across x, or the only two there are, and joins each pair
//!   by one piece up on the strap's layer (`_join`, `_facing_pairs`).
//! - **A diode** joins each contact on metal 1 to the gate strap that
//!   overlaps it across x, or else to a joint at the gate straps' height,
//!   and the gate straps and joints by one bus on metal 1, left to right
//!   (`_diode`).
//! - **A pin**: `pin = True` exports the whole straight run of a column or
//!   a wire, each of a wire's runs either side of a cell's rail pin that it
//!   continues, a rail to both edges as one pin from edge to edge, its
//!   pieces beyond its ends and its metal between (`Export.parts`), a
//!   rail's piece to its one edge, or the rail itself where it runs to
//!   none; `pin = edge` the piece that ends at that edge;
//!   and `pin = [a, b]` each piece between the two things
//!   (`Design.export`, `_exports`, `_rail_exports`). A strap's `pin = True`
//!   exports each straight run of a strap side by side and each piece of a
//!   strap one above the other or of a diode, and on one terminal alone the
//!   terminal's own pin, with no segment (`Expander::lone_pin`).

use std::collections::BTreeMap;

use graph_rust_proto::ledare::routing::{Junction, node, segment};
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Id, Item, Join, Landing, Line, Of, Pin, Place, Point, RailJoin, Set, Strap,
    StrapJoin,
};

use super::run::{Made, Part, Run};
use super::stations::{StrapKind, strap_kind};
use super::{Expander, StrapMade, Taken};
use crate::contacts::{layer_of, window};

/// A node of a column's or a rail's chain: its name, its part of a piece's
/// name, and the line or the column where it joins.
type Link = (String, String, Option<Id>);

/// Whether two contacts' windows overlap across x.
fn facing(
    a: &placed_rust_proto::ledare::rows::Contact,
    b: &placed_rust_proto::ledare::rows::Contact,
) -> bool {
    let (v, w) = (window(a), window(b));
    v.x0 < w.x1 && w.x0 < v.x1
}

impl<'a> Expander<'a> {
    /// Expands wire `id`.
    pub(super) fn wire(&mut self, id: Id) {
        let variant = self.variant;
        let wire = variant.wire(id);
        let name = self.wire_name(id);
        let range = variant.thing(id).range;
        if !self.claim(&name, range) {
            return;
        }
        let items = wire
            .joins
            .iter()
            .map(|item| {
                let parts = item
                    .joins()
                    .iter()
                    .map(|join| match join {
                        Join::Contacts(c) => Part::Set {
                            of: c.of,
                            net: c.net.clone(),
                            gate: false,
                            parts: c.parts.clone(),
                            pins: c.pins.clone(),
                            continues: c.continues,
                            range: c.range,
                        },
                        Join::Gate(g) => Part::Set {
                            of: g.of,
                            net: g.net.clone(),
                            gate: true,
                            parts: g.parts.clone(),
                            pins: None,
                            continues: false,
                            range: g.range,
                        },
                        Join::Via(via) => Part::Column(*via),
                        Join::End(range) => Part::End(*range),
                    })
                    .collect();
                (matches!(item, Item::Group(_)), parts)
            })
            .collect();
        let run = Run {
            name,
            layer: wire.layer.clone(),
            net: wire.net.clone(),
            track: Some(wire.track),
            wire: Some(id),
            line: wire.track,
            items,
            to: wire.to.clone(),
            range,
            words: format!("the wire of {:?} on {}", wire.net, variant.name(wire.track)),
            width: None,
        };
        let Some(made) = self.run(&run) else {
            return;
        };
        if let Some(pin) = &wire.pin {
            let range = variant.thing(id).range;
            self.run_pin(range, variant.name(id), &wire.net, pin, &run, &made);
        }
        self.wires_made.insert(id, made);
    }

    /// Exports the piece of a wire's run, `made`, that `pin` makes its pin:
    /// `pin = True` each of its straight runs whole, as the lowering finds
    /// them, one where it continues no cell's rail pin, and on each side of
    /// one that it continues, and past a continuation's end, as a rail's two
    /// sides taken on are two (`Made.runs`).
    /// `range` and `who` are the wire's or the strap's place and name.
    fn run_pin(&mut self, range: Span, who: String, net: &str, pin: &Pin, run: &Run, made: &Made) {
        let pieces = match pin {
            Pin::Whole => {
                let runs: Vec<String> = made
                    .runs
                    .iter()
                    .map(|run| made.pieces[run[0]].0.clone())
                    .collect();
                for piece in &runs {
                    self.export(net, piece, true);
                }
                if !runs.is_empty() {
                    return;
                }
                Vec::new()
            }
            Pin::Edge(edge) => {
                let end = format!("{}.{edge}", run.name);
                made.pieces
                    .iter()
                    .filter(|(_, a, b)| *a == end || *b == end)
                    .map(|(p, ..)| p.clone())
                    .collect()
            }
            Pin::Between(a, b) => {
                // Each column's stops on the run: its own, or of one landed
                // among the sets in its brackets, the two that it lands
                // between, as the lowering may stand it anywhere between
                // them.
                let at = |this: &mut Self, column: Id| -> Option<(usize, usize)> {
                    let stop = |node: &str| made.stops.iter().position(|s| s == node);
                    if let Some(station) = this.stations.get(&(column, run.line))
                        && let Some(i) = stop(&station.name)
                    {
                        return Some((i, i));
                    }
                    let (_, first, last) = made.landed.iter().find(|(c, ..)| *c == column)?;
                    let (i, j) = (stop(first)?, stop(last)?);
                    Some((i.min(j), i.max(j)))
                };
                // Of a column landed among the sets in its brackets, the
                // pin is the run's own pieces between the stops that it
                // lands between, which hold the landing wherever it stands:
                // no metal of its own over the run, which the separation
                // proof would hold apart from the pads at the run's stops,
                // as shapes of one net that the routing doesn't join on
                // that layer.
                match (at(self, *a), at(self, *b)) {
                    (Some((i0, i1)), Some((j0, j1))) => {
                        let (i, j) = (i0.min(j0), i1.max(j1));
                        let names: Vec<String> =
                            made.pieces[i..j].iter().map(|(p, ..)| p.clone()).collect();
                        // Pieces of one straight run are one pin, the
                        // rectangle that they cover (`Export.parts`), as a
                        // parent takes a port's pin: one rectangle. Not
                        // pieces that continue a cell's rail pin, whose
                        // parts the lowering holds to a pin of the rail,
                        // which a pin between two columns beyond the rail
                        // doesn't take: each is a pin of its own, as before.
                        let continuing = names.iter().any(|n| {
                            self.continued_segments.contains(n)
                                || self
                                    .graph
                                    .segments
                                    .iter()
                                    .any(|s| s.name == *n && s.continues)
                        });
                        if names.len() > 1
                            && !continuing
                            && made.runs.iter().any(|r| (i..j).all(|k| r.contains(&k)))
                        {
                            self.export_parts(net, &names[0], names[1..].to_vec());
                            return;
                        }
                        names
                    }
                    _ => Vec::new(),
                }
            }
        };
        if pieces.is_empty() {
            self.fail(
                range,
                format!("{who}'s pin is no piece of its run as the expansion draws it"),
            );
        }
        for piece in pieces {
            self.export(net, &piece, false);
        }
    }

    /// Expands column `id`: its segments, its boundaries and its pin.
    pub(super) fn column(&mut self, id: Id) {
        let variant = self.variant;
        let column = variant.column(id);
        let name = self.label(id);
        let range = variant.thing(id).range;
        // Its joins, top to bottom: each node, its part of a piece's name
        // and its lines (more than one where aligned rails share one station).
        let Some(order) = self.column_order(id) else {
            return;
        };
        let mut chain: Vec<(String, String, Vec<Id>)> = order;
        for edge in [Edge::Top, Edge::Bottom] {
            if !column.to.contains(&edge) {
                continue;
            }
            let end = format!("{name}.{edge}");
            let what = format!("the end of {} at the cell's {edge} edge", variant.name(id));
            if !self.boundary(&end, &column.layer, edge, range, what) {
                continue;
            }
            let entry = (end, edge.as_str().to_string(), Vec::new());
            match edge {
                Edge::Top => chain.insert(0, entry),
                _ => chain.push(entry),
            }
        }
        // Each piece up from a node to the next above.
        let mut pieces: Vec<(String, usize)> = Vec::new();
        for k in 0..chain.len().saturating_sub(1) {
            let (upper, lower) = (&chain[k], &chain[k + 1]);
            let piece = format!("{name}/{}-{}", lower.1, upper.1);
            if !self.claim(&piece, range) {
                continue;
            }
            let (start, end) = (lower.0.clone(), upper.0.clone());
            self.segment(
                &piece,
                &column.layer,
                &start,
                &end,
                segment::Direction::UP,
                false,
                range,
                format!("a piece of {}", variant.name(id)),
            );
            // Its `width`, or 0 for the layer's least.
            if let Some(segment) = self.graph.segments.last_mut() {
                segment.width = column.width.unwrap_or(0);
            }
            pieces.push((piece, k));
        }
        self.columns_made.insert(
            id,
            super::ColumnMade {
                chain: chain
                    .iter()
                    .map(|(node, _, lines)| (node.clone(), lines.clone()))
                    .collect(),
                keys: chain.iter().map(|(_, key, _)| key.clone()).collect(),
                pieces: pieces.clone(),
                runs: if pieces.is_empty() {
                    Vec::new()
                } else {
                    vec![(0..pieces.len()).collect()]
                },
            },
        );
        let Some(pin) = &column.pin else {
            return;
        };
        let exported: Vec<(String, bool)> = match pin {
            Pin::Whole => pieces
                .first()
                .map(|(p, _)| (p.clone(), true))
                .into_iter()
                .collect(),
            Pin::Edge(edge) => {
                let at = if *edge == Edge::Top {
                    0
                } else {
                    chain.len().saturating_sub(2)
                };
                pieces
                    .iter()
                    .filter(|(_, k)| *k == at)
                    .map(|(p, _)| (p.clone(), false))
                    .collect()
            }
            Pin::Between(a, b) => {
                let at = |line: Id| chain.iter().position(|(.., lines)| lines.contains(&line));
                match (at(*a), at(*b)) {
                    (Some(i), Some(j)) => {
                        let (i, j) = (i.min(j), i.max(j));
                        pieces
                            .iter()
                            .filter(|(_, k)| i <= *k && *k < j)
                            .map(|(p, _)| (p.clone(), false))
                            .collect()
                    }
                    _ => Vec::new(),
                }
            }
        };
        // `resolve` refuses a pin that is no piece: all of a column that
        // has no height, or between things that don't join it.
        for (piece, run) in exported {
            self.export(&column.net, &piece, run);
        }
    }

    /// Expands rail `id`: its straps to contacts, its landings, the metal
    /// that it takes on beyond its ends, and its pin.
    pub(super) fn rail(&mut self, id: Id) {
        let variant = self.variant;
        let rail = variant.rail(id);
        let name = self.label(id);
        let range = variant.thing(id).range;
        let Some(source) = self.rail_contact(id, range).map(|c| c.name.clone()) else {
            return;
        };
        // Its pins on the rail, which its pin may export.
        let mut pins: Vec<String> = Vec::new();
        for join in &rail.joins {
            match join {
                RailJoin::Contacts(_) | RailJoin::Gate(_) => {
                    let (of, net, gate, range) = match join {
                        RailJoin::Contacts(c) => (c.of, &c.net, false, c.range),
                        RailJoin::Gate(g) => (g.of, &g.net, true, g.range),
                        RailJoin::Via(_) => unreachable!("matched above"),
                    };
                    let below = match (self.lines.height(id), self.lines.height(of.band)) {
                        (Some((_, r, rs)), Some((_, b, bs))) => (r, rs) > (b, bs),
                        _ => true,
                    };
                    let found = self.take(
                        None,
                        &of,
                        net,
                        gate,
                        &[],
                        None,
                        false,
                        range,
                        (0, 0),
                        "the rail",
                    );
                    for t in &found {
                        self.pin(t);
                        let contact = &t.contact.name;
                        let at = format!("{name}/{contact}");
                        let words = format!(
                            "{} where one of {} is strapped to it",
                            variant.name(id),
                            t.set
                        );
                        if !self.rail_pin(&at, &source, range, format!("the pin of {words}")) {
                            continue;
                        }
                        pins.push(at.clone());
                        let point = Point {
                            line: Line::Line(id),
                            place: Place::Set(Set {
                                of,
                                net: net.clone(),
                                gate,
                            }),
                        };
                        self.made_point(
                            point,
                            super::symmetry::landed(Some(at.clone()), t.contact),
                            range,
                            false,
                        );
                        let strap = format!("{at}.strap");
                        if !self.claim(&strap, range) {
                            continue;
                        }
                        self.segment(
                            &strap,
                            "m1",
                            contact,
                            &at,
                            if below {
                                segment::Direction::DOWN
                            } else {
                                segment::Direction::UP
                            },
                            false,
                            range,
                            format!(
                                "the strap on m1 from one of {} to {}",
                                t.set,
                                variant.name(id)
                            ),
                        );
                    }
                }
                RailJoin::Via(via) => {
                    let column = variant.via(*via).column;
                    if let Some(node) = self.station_node(column, id)
                        && self
                            .stations
                            .get(&(column, id))
                            .is_some_and(|s| s.rail.is_some_and(|(_, b)| b.is_none()))
                    {
                        pins.push(format!("{node}.pin"));
                    }
                }
            }
        }
        // Its metal taken on beyond each end.
        let mut edges: Vec<(Edge, String, bool)> = Vec::new();
        let mut beyond_pieces: BTreeMap<Edge, Vec<(String, Option<Id>)>> = BTreeMap::new();
        let mut ends: BTreeMap<Edge, String> = BTreeMap::new();
        for edge in [Edge::Left, Edge::Right] {
            let mut beyond: Vec<(crate::lines::X, Id, String)> = self
                .stations
                .iter()
                .filter(|(_, s)| s.rail == Some((id, Some(edge))))
                .map(|(&(column, _), s)| {
                    (
                        self.lines.column.get(&column).copied().unwrap_or_default(),
                        column,
                        s.name.clone(),
                    )
                })
                .collect();
            beyond.sort();
            if edge == Edge::Left {
                beyond.reverse();
            }
            let to = rail.to.contains(&edge);
            if beyond.is_empty() && !to {
                continue;
            }
            let end = format!("{name}.{edge}_end");
            let words = format!("{}'s {edge} end", variant.name(id));
            if !self.rail_pin(&end, &source, range, format!("the pin at {words}")) {
                continue;
            }
            ends.insert(edge, end.clone());
            let mut chain: Vec<Link> = vec![(end, format!("{edge}_end"), None)];
            for (_, column, node) in beyond {
                chain.push((node, self.label(column), Some(column)));
            }
            if to {
                let boundary = format!("{name}.{edge}");
                let what = format!(
                    "the end of {}'s metal at the cell's {edge} edge",
                    variant.name(id)
                );
                if self.boundary(&boundary, "m1", edge, range, what) {
                    chain.push((boundary, edge.as_str().to_string(), None));
                }
            }
            let direction = if edge == Edge::Left {
                segment::Direction::LEFT
            } else {
                segment::Direction::RIGHT
            };
            let mut made = Vec::new();
            for pair in chain.windows(2) {
                let piece = format!("{name}/{}-{}", pair[0].1, pair[1].1);
                if !self.claim(&piece, range) {
                    continue;
                }
                self.segment(
                    &piece,
                    "m1",
                    &pair[0].0,
                    &pair[1].0,
                    direction,
                    true,
                    range,
                    format!(
                        "{}'s metal taken on beyond its {edge} end",
                        variant.name(id)
                    ),
                );
                made.push((piece.clone(), pair[1].2));
                if to && pair[1].2.is_none() {
                    edges.push((edge, piece, made.len() > 1));
                }
            }
            self.rail_beyond.insert(
                (id, edge),
                super::rail_end::Beyond {
                    end: ends[&edge].clone(),
                    pieces: made.clone(),
                    to,
                },
            );
            beyond_pieces.insert(edge, made);
        }
        // The nodes on its metal: its pins and the joins beyond its ends.
        let mut on_metal: std::collections::BTreeSet<String> = pins.iter().cloned().collect();
        for (column, s) in self.stations.iter() {
            if column.1 == id {
                on_metal.insert(s.name.clone());
            }
        }
        self.on_metal.push(("m1".to_string(), on_metal));
        self.rails_made.insert(
            id,
            super::RailMade {
                row_name: self.label(self.lines.band(id)),
                source_contact: source.clone(),
                pins: pins.clone(),
                edges: edges.clone(),
                beyond_pieces: beyond_pieces.clone(),
                ends: ends.clone(),
            },
        );
        let Some(pin) = &rail.pin else {
            return;
        };
        let mut exported: Vec<(String, bool)> = Vec::new();
        let both = [Edge::Left, Edge::Right].map(|e| edges.iter().any(|(at, ..)| *at == e));
        match pin {
            // To both edges, the rail is one pin from edge to edge, at its
            // height and as wide as it is across: its pieces beyond each
            // end and the rail's metal between, which a parent's rows read
            // as a rail and continue at its width.
            Pin::Whole if both == [true, true] => {
                let pieces = |edge: Edge| -> Vec<String> {
                    beyond_pieces
                        .get(&edge)
                        .map(|made| made.iter().map(|(p, _)| p.clone()).collect())
                        .unwrap_or_default()
                };
                let (mut left, right) = (pieces(Edge::Left), pieces(Edge::Right));
                // The piece at the left edge, which the export names, and
                // the rest, its parts.
                left.reverse();
                let first = left.remove(0);
                let parts: Vec<String> = left
                    .into_iter()
                    .chain(ends.get(&Edge::Left).cloned())
                    .chain(right)
                    .collect();
                self.export_parts(&rail.net, &first, parts);
                return;
            }
            Pin::Whole if !edges.is_empty() => {
                exported = edges.iter().map(|(_, p, run)| (p.clone(), *run)).collect();
            }
            // Any pin of the rail is all of its metal, which the export
            // makes the port's; a rail with none gets one of its own.
            Pin::Whole => match pins.first() {
                Some(pin) => exported.push((pin.clone(), false)),
                None => {
                    let pin = format!("{name}.pin");
                    let what = format!("the pin of {}, the port's", variant.name(id));
                    if self.rail_pin(&pin, &source, range, what) {
                        exported.push((pin, false));
                    }
                }
            },
            Pin::Edge(edge) => {
                exported = edges
                    .iter()
                    .filter(|(e, ..)| e == edge)
                    .map(|(_, p, _)| (p.clone(), false))
                    .collect();
            }
            Pin::Between(a, b) => {
                for made in beyond_pieces.values() {
                    let at = |column: Id| made.iter().position(|(_, c)| *c == Some(column));
                    if let (Some(i), Some(j)) = (at(*a), at(*b)) {
                        let (i, j) = (i.min(j), i.max(j));
                        exported.extend(made[i + 1..=j].iter().map(|(p, _)| (p.clone(), false)));
                    }
                }
            }
        }
        // `resolve` refuses a pin between two columns that don't both stand
        // beyond one of the rail's ends.
        for (at, run) in exported {
            self.export(&rail.net, &at, run);
        }
    }

    /// Expands `strap`; a `width` on one that makes no segment, whose
    /// joins its vias alone join, is refused, as it sizes nothing, but
    /// where the strap is refused already, as where a via can't reach its
    /// layer, which says why it makes none.
    pub(super) fn strap(&mut self, strap: &Strap) {
        let before = self.graph.segments.len();
        let refused = self.diagnostics.len();
        if self.strap_made(strap) {
            return;
        }
        if let Some(width) = strap.width
            && self.graph.segments.len() == before
            && self.diagnostics.len() == refused
        {
            let message = format!(
                "the strap {} is {width} nm wide, but makes no piece that its width sizes: its \
                 joins meet at vias alone, so leave its width out",
                self.strap_name(strap)
            );
            self.fail(strap.range, message);
        }
    }

    /// Expands `strap`; whether it is judged whole already: a strap on one
    /// terminal alone, its pin, which `lone_pin` judges, or one whose run
    /// is refused.
    fn strap_made(&mut self, strap: &Strap) -> bool {
        let name = self.strap_name(strap);
        let strap_id = self.variant.strap_id(strap);
        if !self.claim(&name, strap.range) {
            return true;
        }
        let iface_exported = self.variant.is_interface_strap_exported(strap);
        if (strap.pin.is_some() || iface_exported)
            && let Some(lone) = self.lone_pin(strap, strap.pin.is_some())
        {
            if let (Some(id), Some(node)) = (strap_id, lone) {
                self.labelled_straps
                    .insert(id, super::StrapExpanded::LonePin { node });
            }
            return true;
        }
        let who = format!("the strap {name}");
        let pieces = match strap_kind(self.variant, strap) {
            StrapKind::Diode => {
                let pieces = self.diode(strap, &name);
                if let Some(id) = strap_id {
                    self.labelled_straps.insert(
                        id,
                        super::StrapExpanded::Diode {
                            pieces: pieces.clone(),
                        },
                    );
                }
                pieces
            }
            StrapKind::Rows => {
                let links = self.rows_strap_links(strap, &name);
                let pieces: Vec<String> = links.iter().map(|(p, ..)| p.clone()).collect();
                if let Some(id) = strap_id {
                    self.labelled_straps
                        .insert(id, super::StrapExpanded::Rows { links });
                }
                pieces
            }
            StrapKind::Beside(line) => {
                let Some(line) = line else {
                    // Refused with the stations.
                    return true;
                };
                // Each join's place among the strap's joins, one after
                // another, which gives a rail's landing its end.
                let mut k = 0;
                let items = strap
                    .joins
                    .iter()
                    .map(|item| {
                        let parts = item
                            .joins()
                            .iter()
                            .map(|join| {
                                k += 1;
                                match join {
                                    StrapJoin::Contacts(c) => Part::Set {
                                        of: c.of,
                                        net: c.net.clone(),
                                        gate: false,
                                        parts: Vec::new(),
                                        pins: c.pins.clone(),
                                        continues: c.continues,
                                        range: c.range,
                                    },
                                    StrapJoin::Gate(g) => Part::Set {
                                        of: g.of,
                                        net: g.net.clone(),
                                        gate: true,
                                        parts: Vec::new(),
                                        pins: None,
                                        continues: false,
                                        range: g.range,
                                    },
                                    StrapJoin::Via(via) => Part::Column(*via),
                                    StrapJoin::Rail(Landing { rail, range, .. }) => {
                                        Part::Rail(*rail, strap.landing_end(k - 1), *range)
                                    }
                                }
                            })
                            .collect();
                        (matches!(item, Item::Group(_)), parts)
                    })
                    .collect();
                let run = Run {
                    name: name.clone(),
                    layer: strap.layer.clone(),
                    net: strap.net.clone(),
                    track: None,
                    wire: None,
                    line,
                    items,
                    to: Vec::new(),
                    range: strap.range,
                    words: format!("the strap {name}"),
                    width: strap.width,
                };
                // The bands on whose lines it stands: each rail that it
                // lands on, and each row whose terminals it takes.
                let mut bands: Vec<Id> = Vec::new();
                for join in strap.joins.iter().flat_map(Item::joins) {
                    let band = match join {
                        StrapJoin::Rail(Landing { rail, .. }) => *rail,
                        StrapJoin::Contacts(c) => c.of.band,
                        StrapJoin::Gate(g) => g.of.band,
                        StrapJoin::Via(_) => continue,
                    };
                    if !bands.contains(&band) {
                        bands.push(band);
                    }
                }
                if let Some(made) = self.run(&run) {
                    self.rail_landings(strap, &name, &made);
                    if let Some(pin) = &strap.pin {
                        self.run_pin(strap.range, who, &strap.net, pin, &run, &made);
                    }
                    if let Some(id) = strap_id {
                        self.labelled_straps.insert(
                            id,
                            super::StrapExpanded::Beside {
                                line,
                                made: Box::new(made.clone()),
                            },
                        );
                    }
                    self.straps_made.push(StrapMade { name, bands, made });
                    return false;
                }
                // Refused, with its diagnostics, as it draws nothing.
                return true;
            }
        };
        // A strap between things one above the other, or a diode: each of
        // its pieces a pin of its own, as `pin = True` makes them, its pin
        // between two columns, which `resolve` refuses on a strap that joins
        // none.
        if let Some(pin) = &strap.pin {
            if pieces.is_empty() {
                self.fail(
                    strap.range,
                    format!("{who}'s pin is no piece of it as the expansion draws it"),
                );
            }
            if matches!(pin, Pin::Whole) {
                for piece in &pieces {
                    self.export(&strap.net, piece, false);
                }
            }
        }
        false
    }

    /// Where `strap`, a pin, takes one terminal alone, one contact or gate
    /// strap of one set, and nothing else: the terminal's pin, on its own
    /// metal, is the strap's pin, with no segment, as a pin of the graph
    /// that an export names (decisions/routing.md, "A strap's `pin` ...").
    /// Only a terminal whose metal holds the pad of a via from the metal
    /// above, by the PDK's cut and enclosures (`PdkLayers::pads`), as a
    /// resistor's terminals do; one that holds none, as a transistor's
    /// contact window or sky130A's MIM capacitor's bottom terminal, is
    /// refused, and so is a cell's pin, which draws nothing of the block's
    /// own and is its pin by `pass_through`. A layer written otherwise than the terminal's is
    /// refused. Whether it was such a strap, which it then expands whole.
    fn lone_pin(&mut self, strap: &Strap, emit_export: bool) -> Option<Option<String>> {
        let [join] = strap.joins.iter().flat_map(Item::joins).collect::<Vec<_>>()[..] else {
            return None;
        };
        let (of, net, gate, pins, continues, range) = match join {
            StrapJoin::Contacts(c) => (c.of, &c.net, false, c.pins.as_ref(), c.continues, c.range),
            StrapJoin::Gate(g) => (g.of, &g.net, true, None, false, g.range),
            _ => return None,
        };
        if continues {
            self.fail(
                range,
                "`continues = True` cannot be used on a lone-terminal strap with no outward \
                 extension",
            );
            return Some(None);
        }
        let taken = self.take(
            None,
            &of,
            net,
            gate,
            &[],
            pins,
            false,
            range,
            (0, 0),
            "the strap",
        );
        let [t] = &taken[..] else {
            return None;
        };
        let refusal = match &self.variant.thing(of.band).def {
            Def::Cells(_) => Some(format!(
                "{} are a child's pin, which a strap on it alone draws nothing of the block's own \
                 around: make it the block's pin by `pass_through({})`",
                t.set,
                self.variant.name(of.band).trim_matches('`')
            )),
            // Its metal holds a parent's via from the metal above only where
            // it holds that via's pad, either way round: by the PDK's cut
            // and enclosures, not by the kind of device.
            _ => {
                let own = layer_of(t.contact);
                let w = window(t.contact);
                let (across, along) = (w.x1 - w.x0, w.y1 - w.y0);
                match self.pads.get(own) {
                    Some(&(a, b))
                        if !((across >= a && along >= b) || (across >= b && along >= a)) =>
                    {
                        Some(format!(
                            "{} are {across} by {along} nm of {own}, which holds no pad of a via \
                             from the metal above, {a} by {b} nm: make the pin a piece of its \
                             own, a strap on a layer above it to a column, or a pin column",
                            t.set
                        ))
                    }
                    _ => None,
                }
            }
        };
        let refusal = refusal.or_else(|| {
            strap.width.map(|width| {
                format!(
                    "its pin is the terminal's own metal, which it draws no piece of, so its \
                     width, {width} nm, sizes nothing: leave it out"
                )
            })
        });
        if let Some(why) = refusal {
            let name = self.strap_name(strap);
            self.fail(
                strap.range,
                format!("the strap {name} takes one terminal alone as its pin, and {why}"),
            );
            return Some(None);
        }
        let own = layer_of(t.contact).to_string();
        if strap.layer_written && strap.layer != own {
            self.fail(
                strap.range,
                format!(
                    "the strap {} takes one of {} alone, its pin, which stands on the terminal's \
                     own metal, {own}, not on {}: leave its `layer` out, or write {own:?}",
                    self.strap_name(strap),
                    t.set,
                    strap.layer
                ),
            );
            return Some(None);
        }
        self.pin(t);
        let node = t.contact.name.clone();
        if emit_export {
            self.export(&strap.net, &node, false);
        }
        Some(Some(node))
    }

    /// What a strap takes of each of its sets, by its band, in the order
    /// written.
    fn strap_sets(&mut self, strap: &Strap) -> Vec<(Id, Vec<Taken<'a>>)> {
        let mut bands: Vec<(Id, Vec<Taken<'a>>)> = Vec::new();
        let mut keys: BTreeMap<(Of, &str, bool), Span> = BTreeMap::new();
        let mut seen: BTreeMap<String, (Span, String, Of, bool, bool)> = BTreeMap::new();
        let strap_name = self.strap_name(strap);
        for join in strap.joins.iter().flat_map(Item::joins) {
            let (of, net, gate, pins, continues, range) = match join {
                StrapJoin::Contacts(c) => (
                    c.of,
                    c.net.as_str(),
                    false,
                    c.pins.as_ref(),
                    c.continues,
                    c.range,
                ),
                StrapJoin::Gate(g) => (g.of, g.net.as_str(), true, None, false, g.range),
                _ => continue,
            };
            let key = *keys.entry((of, net, gate)).or_insert(range);
            let found = self.take(
                None,
                &of,
                net,
                gate,
                &[],
                pins,
                continues,
                range,
                (0, 0),
                "the strap",
            );
            let mut kept = Vec::new();
            for t in found {
                if let Some((_prev_range, prev_set, prev_of, prev_filtered, prev_checked)) =
                    seen.get(&t.contact.name)
                {
                    let opposite_halves = prev_of.band == t.of.band
                        && prev_of.half.is_some()
                        && t.of.half.is_some()
                        && prev_of.half != t.of.half;
                    let check_overlap =
                        t.filtered || *prev_filtered || t.contact.checked_site || *prev_checked;
                    if !opposite_halves && check_overlap {
                        let target =
                            if !t.contact.device.is_empty() && !t.contact.terminal.is_empty() {
                                if t.contact.site_key.is_empty() {
                                    format!("`{}.{}`", t.contact.device, t.contact.terminal)
                                } else {
                                    format!(
                                        "`site(\"{}.{}\", {:?})`",
                                        t.contact.device, t.contact.terminal, t.contact.site_key
                                    )
                                }
                            } else {
                                format!("contact `{}`", t.contact.name)
                            };
                        self.fail(
                            t.range,
                            format!(
                                "overlapping selections on strap {strap_name}: {target} is \
                                 selected by both {prev_set} and {}",
                                t.set
                            ),
                        );
                        continue;
                    }
                } else {
                    seen.insert(
                        t.contact.name.clone(),
                        (
                            t.range,
                            t.set.clone(),
                            t.of,
                            t.filtered,
                            t.contact.checked_site,
                        ),
                    );
                }
                kept.push(Taken { key, ..t });
            }
            match bands.last_mut() {
                Some((band, taken)) if *band == of.band => taken.extend(kept),
                _ => bands.push((of.band, kept)),
            }
        }
        for (_, taken) in &mut bands {
            taken.sort_by_key(|t| {
                let w = window(t.contact);
                w.x0 + w.x1
            });
        }
        bands
    }

    /// The node of `taken` on a strap of `layer`: its pin where it is on
    /// that metal, else a via from its metal up to it at the pin, made once;
    /// never a via down to it, which the front end relies on, as a run's
    /// landing (`super::run`'s documentation).
    fn strap_end(&mut self, strap: &str, layer: &str, taken: &Taken) -> Option<String> {
        self.pin(taken);
        let contact = &taken.contact.name;
        let own = layer_of(taken.contact);
        if own == layer {
            return Some(contact.clone());
        }
        if self.metal(own) >= self.metal(layer) {
            self.fail(
                taken.range,
                format!(
                    "{} are on {own}, which a via up to the strap's layer, {layer}, can't \
                     reach",
                    taken.set
                ),
            );
            return None;
        }
        let via = format!("{strap}/{contact}.via");
        if self.names.contains_key(&via) {
            return Some(via);
        }
        if !self.claim(&via, taken.range) {
            return None;
        }
        let kind = self.via(&via, own, layer, Some(contact));
        let pin = self.origin_pin(taken);
        self.node_on_pin(
            kind,
            &via,
            taken.range,
            format!("the via of the strap {strap} on one of {}", taken.set),
            pin,
        );
        Some(via)
    }

    /// A strap between things one above the other: each contact of a set
    /// joined to the one of the next set below that faces it.
    /// Joins a strap's things one above the other, each pair of facing
    /// contacts by a piece up: returns `(piece_name, lower_contact, upper_contact)`.
    fn rows_strap_links(&mut self, strap: &Strap, name: &str) -> Vec<(String, String, String)> {
        let mut made: Vec<(String, String, String)> = Vec::new();
        let bands = self.strap_sets(strap);
        for pair in bands.windows(2) {
            let (upper, lower) = (&pair[0].1, &pair[1].1);
            if upper.is_empty() || lower.is_empty() {
                continue;
            }
            let mut pairs: Vec<(usize, usize)> = Vec::new();
            if upper.len() == 1 && lower.len() == 1 {
                pairs.push((0, 0));
            } else {
                for (l, low) in lower.iter().enumerate() {
                    let faced: Vec<usize> = (0..upper.len())
                        .filter(|&u| facing(upper[u].contact, low.contact))
                        .collect();
                    match faced[..] {
                        [u] => pairs.push((u, l)),
                        _ => self.fail(
                            low.range,
                            format!(
                                "{} of {} faces {} of {} as the rows are placed, where a strap \
                                 between rows joins each to the one that faces it",
                                low.contact.name,
                                low.set,
                                if faced.is_empty() {
                                    "none"
                                } else {
                                    "more than one"
                                },
                                upper[0].set
                            ),
                        ),
                    }
                }
                for (u, high) in upper.iter().enumerate() {
                    if !pairs.iter().any(|&(p, _)| p == u) {
                        self.fail(
                            high.range,
                            format!(
                                "{} of {} faces none of {} as the rows are placed, where a \
                                 strap between rows joins each to the one that faces it",
                                high.contact.name, high.set, lower[0].set
                            ),
                        );
                    }
                }
            }
            for (u, l) in pairs {
                let (high, low) = (&upper[u], &lower[l]);
                let strap_end_side = |this: &mut Self, taken: &Taken, end_suffix: &str| {
                    if taken.continues {
                        let own = layer_of(taken.contact);
                        if own != strap.layer {
                            this.fail(
                                taken.range,
                                format!(
                                    "`continues = True` on {} requires the strap to be on {own}, \
                                     not {}",
                                    taken.set, strap.layer
                                ),
                            );
                            return None;
                        }
                        let pin_name = format!("{name}/{}.{end_suffix}", taken.contact.name);
                        let what = format!(
                            "the pin at the {end_suffix} of one of {}, which the strap {name} \
                             continues",
                            taken.set
                        );
                        if !this.rail_pin_with_continues(
                            &pin_name,
                            &taken.contact.name,
                            true,
                            taken.range,
                            what,
                        ) {
                            return None;
                        }
                        Some(pin_name)
                    } else {
                        this.strap_end(name, &strap.layer, taken)
                    }
                };
                let (Some(top), Some(bottom)) = (
                    strap_end_side(self, high, "bottom_end"),
                    strap_end_side(self, low, "top_end"),
                ) else {
                    continue;
                };
                if (high.continues || low.continues)
                    && let Some(width) = strap.width
                {
                    self.fail(
                        strap.range,
                        format!(
                            "the strap {name} is {width} nm wide by its own width, but continues \
                             an offered strip: leave the width out"
                        ),
                    );
                }
                // Each landing is a point of its row's own, as a strap
                // beside things takes it: its via, or none where the strap
                // stands on the contact's own metal, with the contact's
                // window and layer, which the symmetry statements pair by.
                for (t, node) in [(high, &top), (low, &bottom)] {
                    let node = Some(node.clone()).filter(|n| self.vias.contains(n));
                    for (line, of) in self.points_of(None, t) {
                        let point = Point {
                            line: Line::Line(line),
                            place: Place::Set(Set {
                                of,
                                net: t.net.clone(),
                                gate: t.gate,
                            }),
                        };
                        self.made_point(
                            point,
                            super::symmetry::landed(node.clone(), t.contact),
                            t.key,
                            t.filtered,
                        );
                    }
                }
                let piece = format!("{name}/{}-{}", low.contact.name, high.contact.name);
                if !self.claim(&piece, strap.range) {
                    continue;
                }
                self.segment(
                    &piece,
                    &strap.layer,
                    &bottom,
                    &top,
                    segment::Direction::UP,
                    false,
                    strap.range,
                    format!(
                        "the piece of the strap {name} from one of {} up to the one of {} that \
                         faces it",
                        low.set, high.set
                    ),
                );
                if high.continues || low.continues {
                    self.continued_segments.insert(piece.clone());
                } else if let Some(width) = strap.width {
                    self.size_last(width);
                }
                made.push((piece, low.contact.name.clone(), high.contact.name.clone()));
            }
        }
        made
    }

    /// A diode: each contact of the row joined on metal 1 to the gate strap
    /// beside it, or to a joint where none overlaps it, and the straps and
    /// joints by one bus: the pieces made.
    fn diode(&mut self, strap: &Strap, name: &str) -> Vec<String> {
        let mut made: Vec<String> = Vec::new();
        let bands = self.strap_sets(strap);
        let Some((_, taken)) = bands.first() else {
            return made;
        };
        let (sd, gates): (Vec<&Taken>, Vec<&Taken>) = taken.iter().partition(|t| t.sd);
        let (Some(first_sd), Some(first_gate)) = (sd.first(), gates.first()) else {
            return made;
        };
        let y = |t: &Taken| {
            let w = window(t.contact);
            w.y0 + w.y1
        };
        let up = y(first_gate) > y(first_sd);
        for t in sd.iter().chain(&gates) {
            self.pin(t);
        }
        // The bus's points by x: the gate straps, then the joints.
        let mut points: Vec<(i64, String, String)> = gates
            .iter()
            .map(|g| {
                let w = window(g.contact);
                (w.x0 + w.x1, g.contact.name.clone(), g.contact.name.clone())
            })
            .collect();
        for t in &sd {
            let contact = &t.contact.name;
            let target = match gates.iter().find(|g| facing(g.contact, t.contact)) {
                Some(g) => g.contact.name.clone(),
                None => {
                    let joint = format!("{name}/{contact}.joint");
                    if !self.claim(&joint, t.range) {
                        continue;
                    }
                    let kind = node::Kind::Junction(Box::new(Junction {
                        name: joint.clone(),
                        layer: "m1".to_string(),
                        ..Default::default()
                    }));
                    self.node(
                        kind,
                        &joint,
                        t.range,
                        format!(
                            "the joint of the diode {name} beside one of {}, at its gate \
                             straps' height",
                            t.set
                        ),
                    );
                    let w = window(t.contact);
                    points.push((w.x0 + w.x1, joint.clone(), contact.clone()));
                    joint
                }
            };
            let piece = format!("{name}/{contact}");
            if !self.claim(&piece, t.range) {
                continue;
            }
            self.segment(
                &piece,
                "m1",
                contact,
                &target,
                if up {
                    segment::Direction::UP
                } else {
                    segment::Direction::DOWN
                },
                false,
                t.range,
                format!(
                    "the diode {name}'s strap from one of {} to its gate straps",
                    t.set
                ),
            );
            if let Some(width) = strap.width {
                self.size_last(width);
            }
            made.push(piece);
        }
        points.sort();
        for pair in points.windows(2) {
            let piece = format!("{name}/{}-{}", pair[0].2, pair[1].2);
            if !self.claim(&piece, strap.range) {
                continue;
            }
            self.segment(
                &piece,
                "m1",
                &pair[0].1,
                &pair[1].1,
                segment::Direction::RIGHT,
                false,
                strap.range,
                format!("a piece of the diode {name}'s bus"),
            );
            if let Some(width) = strap.width {
                self.size_last(width);
            }
            made.push(piece);
        }
        made
    }
}
