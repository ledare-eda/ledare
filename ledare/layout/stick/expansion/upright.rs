// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A column that continues a cell's rail pin that stands upright, as a run
//! continues one that lies across ([`super::run`]; decisions/routing.md, "A
//! wire or a strap on a cell's rail pin's own layer continues the rail from
//! its ends, ...").
//!
//! A pin that spans its cell edge to edge, a contact of kind `RAIL`, which
//! a quarter turn stands upright (`Contact.upright`), that a column stands
//! on on its own metal ([`super::run::Flush`]), with no run's piece at its
//! station, is the rail that the lowering continues up or down ("A wire
//! that continues a rail continues a tap row's rail or a row of cells' rail
//! pin, ..."): each piece of the column above it runs upward from a pin at
//! its top end, `<column>/<contact>.top_end`, and each below it downward
//! from one at its bottom end, `.bottom_end`, each marked `continues`, as
//! far as the column's end, the next such rail pin that it stands on, a
//! piece between two continuing the lower one up to a pin at the upper
//! one's bottom end, or a pin on its own metal that it doesn't continue,
//! which the lowering would take for the rail's at the start of a piece
//! that continues one. The station, a pin on the rail's contact, becomes
//! the pin at the first of those ends, and the other is made beside it.
//!
//! A column is made before the runs that make its stations (`stations`),
//! so the continuation is made after them, on the column's pieces as made:
//! renamed in their direction, turned down below the rail, and marked.
//! `pin = True` exports each of its straight runs as the lowering finds
//! them, which the rail parts, as a wire's.

use std::collections::{BTreeMap, BTreeSet};

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{Export, Segment, node, segment};
use stick_frontend::Span;
use stick_frontend::variant::{Id, Pin};

use super::Expander;
use super::run::straight;

/// A column's station on a cell's rail pin that stands upright, on the
/// column's own metal.
pub(super) struct Stand {
    column: Id,
    station: String,
    contact: String,
    /// The rail's or strip's width across, in x.
    across: i64,
    /// The rail pin's set, in the diagram's words.
    set: String,
    /// True when the join explicitly requested `continues = True`.
    explicit_continues: bool,
    /// Source span of the join for diagnostics.
    range: Span,
}

/// What a piece of a continuing column becomes.
struct Rewritten {
    name: String,
    start: String,
    end: String,
    direction: segment::Direction,
    /// The station of the rail that it continues, if it does.
    rail: Option<usize>,
    /// True when at least one endpoint of this piece is an explicit
    /// `Pin.continues` request (so `Segment.continues` stays false).
    explicit: bool,
}

impl Expander<'_> {
    /// The columns' stations on cells' rail pins that stand upright, on
    /// their own metal, which [`Expander::continue_upright`] may continue.
    pub(super) fn upright_stands(&self) -> Vec<Stand> {
        self.flush
            .iter()
            .filter(|f| f.upright)
            .map(|f| {
                let across = f
                    .checked_strip
                    .as_ref()
                    .map_or(f.window.x1 - f.window.x0, |s| s.x1 - s.x0);
                Stand {
                    column: f.column,
                    station: f.station.clone(),
                    contact: f.contact.clone(),
                    across,
                    set: f.set.clone(),
                    explicit_continues: f.explicit_continues,
                    range: f.range,
                }
            })
            .collect()
    }

    /// Continues each upright rail pin of `stands` that its column alone
    /// takes there, at no other station of it on the same pin and with no
    /// run's piece at its station, from its ends (the module's
    /// documentation); refuses a column that takes one alone, with nothing
    /// above or below it, and a column with a `width` of its own that
    /// continues one.
    pub(super) fn continue_upright(&mut self, stands: Vec<Stand>) {
        let mut by_column: BTreeMap<Id, Vec<Stand>> = BTreeMap::new();
        for stand in stands {
            by_column.entry(stand.column).or_default().push(stand);
        }
        for (column, stands) in by_column {
            self.continue_column(column, stands);
        }
    }

    fn continue_column(&mut self, id: Id, stands: Vec<Stand>) {
        let variant = self.variant;
        let column = variant.column(id);
        let name = self.label(id);
        let range = variant.thing(id).range;
        let Some(made) = self.columns_made.get(&id) else {
            return;
        };
        let chain: Vec<String> = made.chain.iter().map(|(node, _)| node.clone()).collect();
        let keys = made.keys.clone();
        let pieces = made.pieces.clone();
        let own: BTreeSet<&str> = pieces.iter().map(|(p, _)| p.as_str()).collect();
        // The rail pins that the column continues, by their places in its
        // chain: one that it stands on at one station alone, which no run's
        // piece reaches, where it would cross the rail.
        let mut rails: BTreeMap<usize, &Stand> = BTreeMap::new();
        for stand in &stands {
            let Some(at) = chain.iter().position(|n| *n == stand.station) else {
                continue;
            };
            let twice = chain.iter().enumerate().any(|(i, n)| {
                i != at && self.flush_stations.get(n.as_str()) == Some(&stand.contact)
            });
            let crossed = self.graph.segments.iter().any(|s| {
                (s.start == stand.station || s.end == stand.station)
                    && !own.contains(s.name.as_str())
            });
            if twice {
                if stand.explicit_continues {
                    self.fail(
                        stand.range,
                        format!(
                            "{} requests `continues = True` on {}, but {} meets the same contact \
                             at more than one station",
                            stand.set,
                            stand.contact,
                            variant.name(id)
                        ),
                    );
                }
                continue;
            }
            if crossed {
                if stand.explicit_continues {
                    self.fail(
                        stand.range,
                        format!(
                            "{} requests vertical `continues = True` on {} through {}, but a \
                             perpendicular run meets the same station and obstructs upright \
                             departure: a perpendicular track or strap cannot stand in for a \
                             vertical continuation",
                            stand.set,
                            stand.contact,
                            variant.name(id)
                        ),
                    );
                }
                continue;
            }
            if chain.len() == 1 {
                self.fail(
                    range,
                    format!(
                        "{} stands on one of {}, a cell's rail pin that stands upright, alone, on \
                         its own metal, {}, so it continues the rail nowhere: a column that \
                         continues a rail runs on from it to a line above or below it or to an \
                         edge in its `to`",
                        variant.name(id),
                        stand.set,
                        column.layer
                    ),
                );
                continue;
            }
            rails.insert(at, stand);
        }
        if rails.is_empty() {
            return;
        }
        if let Some(width) = column.width {
            self.fail(
                range,
                format!(
                    "{} is {width} nm wide by its own width, but it continues {}, a cell's rail \
                     pin that stands upright, which it takes on as wide as the rail is across: \
                     leave the width out",
                    variant.name(id),
                    rails
                        .values()
                        .map(|s| format!("one of {}", s.set))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
            );
            return;
        }
        // A pin on the column's own metal that no continuation passes: a
        // pin that it stands on and doesn't continue.
        let blocks =
            |i: usize| self.flush_stations.contains_key(&chain[i]) && !rails.contains_key(&i);
        // The pins at the rails' ends, by the rail's place and the end.
        let end = |at: usize, top: bool| {
            let side = if top { "top" } else { "bottom" };
            format!("{}.{side}_end", rails[&at].contact)
        };
        let mut rewritten: Vec<Rewritten> = Vec::new();
        for &(_, k) in &pieces {
            let (upper, lower) = (k, k + 1);
            // The rail that the piece continues: the nearest at or below its
            // lower node, upward, where no pin stands between; else the
            // nearest at or above its upper node, downward, where none does.
            let upward = rails
                .keys()
                .copied()
                .find(|&r| r >= lower)
                .filter(|&r| (lower..r).all(|j| !blocks(j)));
            let downward = rails
                .keys()
                .rev()
                .copied()
                .find(|&r| r <= upper)
                .filter(|&r| (r + 1..=upper).all(|j| !blocks(j)));
            // A node's name and key, or the pin at a rail's end there.
            let node = |at: usize, top: bool| -> (String, String) {
                if rails.contains_key(&at) {
                    let key = end(at, top);
                    (format!("{name}/{key}"), key)
                } else {
                    (chain[at].clone(), keys[at].clone())
                }
            };
            let ((start, a), (stop, b), direction, rail) = match (upward, downward) {
                (Some(r), _) => (
                    node(lower, true),
                    node(upper, false),
                    segment::Direction::UP,
                    Some(r),
                ),
                (None, Some(r)) => (
                    node(upper, false),
                    node(lower, true),
                    segment::Direction::DOWN,
                    Some(r),
                ),
                (None, None) => (
                    (chain[lower].clone(), keys[lower].clone()),
                    (chain[upper].clone(), keys[upper].clone()),
                    segment::Direction::UP,
                    None,
                ),
            };
            let explicit = upward.is_some_and(|r| rails[&r].explicit_continues)
                || downward.is_some_and(|r| rails[&r].explicit_continues)
                || rails.get(&upper).is_some_and(|s| s.explicit_continues)
                || rails.get(&lower).is_some_and(|s| s.explicit_continues);
            rewritten.push(Rewritten {
                name: format!("{name}/{a}-{b}"),
                start,
                end: stop,
                direction,
                rail,
                explicit,
            });
        }
        // Each rail's station becomes the pin at its top end, or at its
        // bottom end where nothing stands above it; the other end's pin is
        // made beside it.
        let mut renamed: BTreeMap<String, String> = BTreeMap::new();
        // The pins at a rail's bottom end beside the one at its top, each
        // after its rail's place in the chain.
        let mut beside: Vec<(usize, String, String)> = Vec::new();
        for (&at, stand) in &rails {
            // Both pins are made at the join that stands the column on the
            // pin, the station's place, as a wire's are at its join.
            let join = self
                .nodes
                .iter()
                .find(|o| o.name == stand.station)
                .map_or(range, |o| Span {
                    start: o.start,
                    end: o.end,
                });
            let ends: Vec<bool> = [(at > 0, true), (at + 1 < chain.len(), false)]
                .into_iter()
                .filter(|&(needed, _)| needed)
                .map(|(_, top)| top)
                .collect();
            for (i, &top) in ends.iter().enumerate() {
                let pin = format!("{name}/{}", end(at, top));
                let what = format!(
                    "the pin at the {} end of one of {}, a cell's rail pin that stands upright, \
                     which {} continues",
                    if top { "top" } else { "bottom" },
                    stand.set,
                    variant.name(id)
                );
                self.rail_ends.insert(pin.clone(), stand.set.clone());
                if i == 0 {
                    if !self.claim(&pin, join) {
                        return;
                    }
                    self.rename_pin(&stand.station, &pin, what);
                    if stand.explicit_continues {
                        self.mark_pin_continues(&pin);
                    }
                    renamed.insert(stand.station.clone(), pin);
                } else {
                    if !self.rail_pin_with_continues(
                        &pin,
                        &stand.contact,
                        stand.explicit_continues,
                        join,
                        what,
                    ) {
                        return;
                    }
                    self.flush_stations
                        .insert(pin.clone(), stand.contact.clone());
                    beside.push((at, pin, end(at, top)));
                }
            }
        }
        // The pieces as rewritten, in place, and each renamed where its
        // name is used.
        let stated = self.stated_width(&column.net, &column.layer);
        let mut sized: Vec<Segment> = Vec::new();
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for ((old, _), new) in pieces.iter().zip(&rewritten) {
            if new.name != *old {
                if !self.claim(&new.name, range) {
                    return;
                }
                names.insert(old.clone(), new.name.clone());
            }
            let what = match new.rail {
                Some(r) => format!(
                    "a piece of {}, which continues one of {} {}",
                    variant.name(id),
                    rails[&r].set,
                    if new.direction == segment::Direction::UP {
                        "upward"
                    } else {
                        "downward"
                    }
                ),
                None => format!("a piece of {}", variant.name(id)),
            };
            let Some(s) = self.graph.segments.iter_mut().find(|s| s.name == *old) else {
                return;
            };
            {
                let seg_continues = new.rail.is_some() && !new.explicit;
                s.name = new.name.clone();
                s.start = new.start.clone();
                s.end = new.end.clone();
                s.direction = EnumValue::from(new.direction);
                s.continues = seg_continues;
                if new.rail.is_some() {
                    self.continued_segments.insert(new.name.clone());
                }
                sized.push(Segment {
                    width: match new.rail {
                        Some(r) => stated.unwrap_or(rails[&r].across),
                        None => stated.unwrap_or(s.width),
                    },
                    ..s.clone()
                });
            }
            if let Some(o) = self.segments.iter_mut().find(|o| o.name == *old) {
                o.name = new.name.clone();
                o.what = what;
            }
        }
        for export in &mut self.graph.exports {
            for at in std::iter::once(&mut export.segment).chain(export.parts.iter_mut()) {
                if let Some(new) = names.get(at.as_str()).or_else(|| renamed.get(at.as_str())) {
                    *at = new.clone();
                }
            }
        }
        // The column's straight runs as the lowering finds them, which the
        // rails part; and the pin at each rail's bottom end in its chain
        // after the one at its top, the pieces below it renumbered, so that
        // the chain holds every node of the column, top to bottom, which its
        // index gives (`ColumnIndex.nodes`).
        let found = straight(&sized);
        if let Some(made) = self.columns_made.get_mut(&id) {
            for ((piece, _), new) in made.pieces.iter_mut().zip(&rewritten) {
                *piece = new.name.clone();
            }
            made.runs = found.clone();
            for (at, pin, key) in beside.into_iter().rev() {
                let line = made.chain[at].1.clone();
                made.chain.insert(at + 1, (pin, line));
                made.keys.insert(at + 1, key);
                for (_, k) in &mut made.pieces {
                    if *k >= at {
                        *k += 1;
                    }
                }
            }
        }
        // `pin = True` exports each straight run whole, as the lowering
        // finds them: the rail parts the column.
        if matches!(column.pin, Some(Pin::Whole)) {
            let runs: Vec<String> = found.iter().map(|run| sized[run[0]].name.clone()).collect();
            let first = rewritten.first().map(|r| r.name.clone());
            if let Some(at) = self
                .graph
                .exports
                .iter()
                .position(|e| e.run && Some(&e.segment) == first.as_ref())
            {
                let net = self.graph.exports[at].net.clone();
                self.graph.exports.remove(at);
                for (i, piece) in runs.iter().enumerate() {
                    self.graph.exports.insert(
                        at + i,
                        Export {
                            net: net.clone(),
                            segment: piece.clone(),
                            run: true,
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    /// Renames the pin node `old`, a column's station on a rail pin that it
    /// continues, to `new`, the pin at one of the rail's ends, its
    /// provenance `what`, wherever the expansion holds its name.
    fn rename_pin(&mut self, old: &str, new: &str, what: String) {
        let swap = |name: &mut String| {
            if name == old {
                *name = new.to_string();
            }
        };
        for n in &mut self.graph.nodes {
            if let Some(node::Kind::Pin(p)) = &mut n.kind {
                swap(&mut p.name);
            }
        }
        for o in &mut self.nodes {
            if o.name == old {
                o.name = new.to_string();
                o.what = what.clone();
            }
        }
        for node in self.pin_nodes.values_mut() {
            swap(node);
        }
        if let Some(contact) = self.flush_stations.remove(old) {
            self.flush_stations.insert(new.to_string(), contact);
        }
        for station in self.stations.values_mut() {
            swap(&mut station.name);
        }
        for made in self.columns_made.values_mut() {
            for (node, _) in &mut made.chain {
                swap(node);
            }
        }
        let made = self
            .wires_made
            .values_mut()
            .chain(self.straps_made.iter_mut().map(|s| &mut s.made));
        for made in made {
            for stop in &mut made.stops {
                swap(stop);
            }
            if made.metal.remove(old) {
                made.metal.insert(new.to_string());
            }
            if let Some(band) = made.pins.remove(old) {
                made.pins.insert(new.to_string(), band);
            }
        }
        for (_, nodes) in &mut self.on_metal {
            if nodes.remove(old) {
                nodes.insert(new.to_string());
            }
        }
        if self.made.remove(old) {
            self.made.insert(new.to_string());
        }
    }
}
