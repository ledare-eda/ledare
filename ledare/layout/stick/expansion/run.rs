// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A run: a wire on its track, or a strap between things side by side, one
//! horizontal piece from its first join to its last through everything that
//! it lists (stick_format.md, "Wires and joins", "Straps").
//!
//! Its stops, left to right, are what it lists, as stick_format.md's "Where
//! the joins stand" places them: a column where the text writes it, and
//! between two columns the contacts, gate vias and terminals of the sets
//! written there, as the rows place them; an `end()` and the edges of its
//! `to` at its ends. A column in brackets with sets stands among them,
//! which no segment of the run says: it lands on the run between the
//! first and the last of their vias that stand right of every stop written
//! before the brackets and left of every one written after them (`Via.on`;
//! brackets.rs), as `Design.land` lands one, and where none does, the later
//! of two joins that the rows place against the text is refused.
//! A column whose `over` names one of those sets, or a part of one, stands
//! on the middle contact of what it names, whose via rises to the column's
//! layer, or between its middle two, landed on between their vias, as a
//! collector's spine (`Design.collect`); between two terminals on the run's
//! own metal, which no via stands on, by a via of the run between them.
//!
//! Two rows' joins that face each other share the upper one's via
//! (facing.rs); two rows' gate straps, or two rows' contacts but those that
//! the rule excepts, too near across for a via each, or in a second pass a
//! space past it, and too far off for one share one too, at one of the two,
//! which the other reaches by its escape turned along the track (reach.rs),
//! judged on the stops as they stand before that sharing
//! ([`Expander::seats`]).
//!
//! A run lands on what it takes by a via up from that thing's metal to the
//! run's layer, or on it where it is on the run's own layer, never by a via
//! down to it: the front end relies on it, as it doesn't know on which
//! layers a cell's pins stand, to read a landing on them as metal on the
//! run's layer for certain and on those below it maybe (frontend/checks.rs,
//! `Index::pinned`), and a landing from above would leave a net's and its
//! partner's widths on the pins' layers checked by nothing.
//!
//! A cell's rail pin that lies across, on the run's own layer, which no via
//! stands on, is continued (decisions/routing.md, "A wire that continues a
//! rail continues a tap row's rail or a row of cells' rail pin, ..."), as a
//! rail's metal is taken on beyond its ends (`super::joins`): each piece of
//! the run left of it continues it from a pin at its left end, leftward,
//! and each right of it from one at its right end, rightward, so that the
//! run is as wide as the rail is across and lies on its middle line, as far
//! as the run's end, the next rail pin that it takes, a piece between two
//! rail pins continuing the left one up to a pin of the right one, or a pin
//! on its own metal that it doesn't continue, a terminal's or an upright
//! rail pin's, which the lowering would take for the rail's at the start of
//! a piece that continues one: the pieces beyond such a pin are no
//! continuation, up to the next rail pin. The run's straight runs are the
//! lowering's, found by its own rule on the pieces as it sizes them
//! (`straight`): the rail parts the run, one run each side, and so does a
//! continuation's end at a pin that it doesn't continue, where the run goes
//! on at its own width; a column landed among the sets in its brackets
//! between two nodes that two of them hold is refused, as the lowering finds
//! a landing's run by its two nodes.

use std::collections::{BTreeMap, BTreeSet};

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use graph_rust_proto::ledare::routing::within::End;
use graph_rust_proto::ledare::routing::{
    Distance, Landing, NativeAccess, Segment, SpatialOrder, Via, Width, Within, native_access,
    node, segment, spatial_order,
};
use placed_rust_proto::ledare::rows::Contact;
use placed_rust_proto::ledare::rows::contact::Kind;
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Line, Of, Part as SetPart, Place, Point, Set, Side, StatementKind,
};

use expansion_rust_proto::ledare::stick::ApartJoins;

use super::brackets::{self, Stand, Written};
use super::facing::{self, Facing};
use super::reach;
use super::stations::node_junction;
use super::{Expander, Taken, origin};
use crate::contacts::{layer_of, window};

/// A join of a run, as the run reads it.
pub(super) enum Part {
    /// `contacts(of, net)`, or `gate(of, net)` where `gate`, or a part of
    /// one, of a wire's, by the part's words (`parts`).
    Set {
        of: Of,
        net: String,
        gate: bool,
        parts: Vec<SetPart>,
        range: Span,
    },
    /// A column: its via.
    Column(Id),
    /// `end()`.
    End(Span),
    /// A rail, which a strap lands on, the end that it lands on
    /// (`Strap::landing_end`), `None` where it has none, and the join's
    /// place, which its `cuts` names the landing's via by.
    Rail(Id, Option<Half>, Span),
}

/// A run to expand.
pub(super) struct Run {
    /// Its name, which its pieces' names start with.
    pub name: String,
    pub layer: String,
    /// Its net, which a `width` statement may size it by.
    pub net: String,
    /// A wire's track, which its transistors' contacts and gate straps
    /// escape to; `None` for a strap.
    pub track: Option<Id>,
    /// The wire, whose free ends are its points; `None` for a strap.
    pub wire: Option<Id>,
    /// The line that it stands on, where the columns that it lists join it.
    pub line: Id,
    /// Its joins, item by item, each with whether it is in brackets.
    pub items: Vec<(bool, Vec<Part>)>,
    pub to: Vec<Edge>,
    pub range: Span,
    /// It, in the diagram's words.
    pub words: String,
    /// A strap's own width, which each of its pieces takes as its
    /// `Segment.width`; `None` for its net's on its layer, and for a wire.
    pub width: Option<i64>,
}

/// A node on a run.
#[derive(Clone)]
struct Stop {
    /// The node.
    node: String,
    /// Its part of a piece's name.
    key: String,
    /// The middle of its contact's window, which orders the contacts
    /// between two columns; `None` for what the text places.
    x: Option<i64>,
    /// The place of what makes it.
    range: Span,
    /// Of a cell's rail pin that the run continues, its index among what
    /// the run takes: its node is a pin at its left end or its right end,
    /// as the piece beside it continues it, not its own (`node` is a
    /// placeholder until the pieces are made).
    rail: Option<usize>,
    /// Of a contact on the run's own layer, its band: the run lands on the
    /// row's pin there, on the pin's own metal, by its pin or by a via at
    /// it whose bottom is the run's layer (`Via.at`), which holds the run
    /// to the pin; `None` for a stop that lands on no pin of the run's
    /// layer.
    lands: Option<Id>,
    /// Whether its node is the contact's pin itself, on the run's own
    /// metal, which no continuation passes, as the lowering takes a pin at
    /// a continued piece's start for the rail's.
    pin: bool,
}

/// What a run made: its stops' nodes left to right, a continued rail pin's
/// by the pin at its left end, or at its right end where it has none; its
/// pieces left to right, each with its left node and its right node,
/// whatever its direction; the nodes on its metal, its stops, its landings
/// and its continued rails' end pins; and of those, the pins of a row's
/// contacts on its own metal, each with its band, which a piece of it
/// lands on, on a pin's metal, as no via does.
pub(super) struct Made {
    pub stops: Vec<String>,
    pub pieces: Vec<(String, String, String)>,
    /// Its straight runs, left to right, each its pieces' indices, as the
    /// lowering finds them ([`straight`]).
    pub runs: Vec<Vec<usize>>,
    pub metal: BTreeSet<String>,
    pub pins: BTreeMap<String, Id>,
    /// The columns landed among the sets in its brackets, each with the
    /// two stops that it lands between (`Via.on`).
    pub landed: Vec<(Id, String, String)>,
}

/// The straight runs of a run's pieces, `sized`, as the lowering sizes
/// them, each its pieces' indices, left to right: by the lowering's own
/// rule (the crate `straight_runs`), each piece chained to the next on its
/// layer, of its width and its direction, at the node where one ends and
/// the other starts. So a continued rail pin parts its run, its two sides
/// continuing it from two pins, and a continuation's end parts it too,
/// where the run goes on at its own width past a pin that it doesn't
/// continue, as the lowering sizes a continuation as wide as its rail.
pub(super) fn straight(sized: &[Segment]) -> Vec<Vec<usize>> {
    let nodes: BTreeSet<String> = sized
        .iter()
        .flat_map(|s| [s.start.clone(), s.end.clone()])
        .collect();
    let mut found = straight_runs::runs(sized, |node| nodes.get(node).map(String::as_str))
        .expect("a run's pieces chain left to right, never in a cycle, between nodes of theirs");
    for run in &mut found {
        run.sort_unstable();
    }
    found.sort();
    found
}

impl Made {
    /// Whether a piece of run `run` (its pieces' indices) lands on a pin of
    /// band `band`'s contacts on the run's own metal ([`Made::pins`]); of no
    /// piece, the run of its one stop, whether that stop does, as a via at
    /// a pin that a column rises from may be a wire's only stop.
    pub fn lands_on(&self, run: &[usize], band: Id) -> bool {
        if run.is_empty() {
            return self
                .stops
                .iter()
                .any(|n| self.pins.get(n.as_str()) == Some(&band));
        }
        run.iter().any(|&k| {
            let (_, left, right) = &self.pieces[k];
            [left, right]
                .iter()
                .any(|n| self.pins.get(n.as_str()) == Some(&band))
        })
    }
}

/// A column that stands on a cell's pin on its own metal: its station, the
/// pin's contact and window as placed, and its set in the diagram's words.
/// Over a cell, the column may go on from the pin on any of `m1` to `m5`,
/// where the cells' shapes are objects of their own, as a parent routes
/// over a block there.
pub(super) struct Flush {
    pub column: Id,
    pub station: String,
    pub contact: String,
    pub window: Rect,
    pub set: String,
    /// Whether the pin is a cell's rail pin that stands upright, which the
    /// column may continue ([`Expander::continue_upright`]).
    pub upright: bool,
}

/// A column over a set of the run: its via, and its middle contact, or its
/// middle two, by their indices among what the run takes.
enum Spine {
    Contact(Id, usize),
    Gap(Id, usize, usize),
}

/// The rail pin that `stop`, a continued rail's stop, continues, in the
/// diagram's words: "one of `stages`'s pins of \"vss\"".
fn rail_words(taken: &[Taken], stop: &Stop) -> String {
    stop.rail
        .map_or_else(String::new, |k| format!("one of {}", taken[k].set))
}

fn middle(contact: &Contact) -> i64 {
    let w = window(contact);
    (w.x0 + w.x1) / 2
}

impl<'a> Expander<'a> {
    /// The column, its label and its layer, of a column's via.
    fn column_of(&self, via: Id) -> (Id, String, String) {
        let column = self.variant.via(via).column;
        (
            column,
            self.label(column),
            self.variant.column(column).layer.clone(),
        )
    }

    /// Expands `run`; `None` where it is refused.
    pub(super) fn run(&mut self, run: &Run) -> Option<Made> {
        let name = &run.name;
        let words = &run.words;
        let wire_layer = run.layer.clone();
        let top = self.metal(&wire_layer);
        let mut taken: Vec<Taken<'a>> = Vec::new();
        // What asks for its joins' contacts, as a refusal of a region drawn
        // without a contact names it.
        let by = if run.wire.is_some() {
            "the wire"
        } else {
            "the strap"
        };
        // Where each set is first written in the run, which its parts'
        // contacts make one point of.
        let mut keys: BTreeMap<(Of, &str, bool), Span> = BTreeMap::new();
        for (i, (_, parts)) in run.items.iter().enumerate() {
            for (j, part) in parts.iter().enumerate() {
                if let Part::Set {
                    of,
                    net,
                    gate,
                    parts,
                    range,
                } = part
                {
                    let key = *keys.entry((*of, net.as_str(), *gate)).or_insert(*range);
                    let found = self.take(run.track, of, net, *gate, parts, *range, (i, j), by);
                    taken.extend(found.into_iter().map(|t| Taken { key, ..t }));
                }
            }
        }
        // Each set's contacts left to right, of its parts too, the sets in
        // the order first written.
        taken.sort_by_key(|t| (t.key.start, middle(t.contact)));
        // The contacts between two columns, by the sets' items and parts:
        // a column, an end or a rail that the run passes through starts
        // another group.
        let mut group: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut at = 0;
        for (i, (bracket, parts)) in run.items.iter().enumerate() {
            let among = *bracket && parts.iter().any(|p| matches!(p, Part::Set { .. }));
            for (j, part) in parts.iter().enumerate() {
                match part {
                    Part::Set { .. } => {
                        group.insert((i, j), at);
                    }
                    Part::Column(_) if among => {}
                    _ => at += 1,
                }
            }
        }
        let group_of = |t: &Taken| group.get(&(t.item, t.part)).copied();
        // A contact or gate strap on the frame's axis, which is in both
        // halves of its row (stick_format.md, "Halves"), that the joins of
        // both halves take in one group, is taken once, by the first: its
        // via is the other join's too.
        let mut twice: Vec<(Taken<'a>, usize)> = Vec::new();
        let mut once: Vec<Taken<'a>> = Vec::new();
        for t in taken {
            let first = once.iter().position(|u| {
                u.contact.name == t.contact.name
                    && group_of(u) == group_of(&t)
                    && u.of.band == t.of.band
                    && u.of.half.is_some()
                    && t.of.half.is_some()
                    && u.of.half != t.of.half
            });
            match first {
                Some(u) => twice.push((t, u)),
                None => once.push(t),
            }
        }
        let taken = once;
        // The columns over a set of the run, in brackets with it.
        let mut spines: Vec<Spine> = Vec::new();
        let mut spined: BTreeSet<Id> = BTreeSet::new();
        // Of a column that rises from a contact on the axis that another
        // half's join takes, the set that its `over` names, in the
        // diagram's words.
        let mut axis: BTreeMap<Id, String> = BTreeMap::new();
        for (i, (bracket, parts)) in run.items.iter().enumerate() {
            if !bracket {
                continue;
            }
            for part in parts {
                let Part::Column(via) = part else { continue };
                let column = self.variant.via(*via).column;
                // A column on the run's own layer, which `resolve` allows on
                // a row of cells' pins alone, stands on one of the pins in
                // its brackets, on its metal, or rises from the via at it
                // where the pin is below: of the set that its `over` names,
                // or with none, of every set in its brackets.
                let flush = self.metal(&self.variant.column(column).layer) == top;
                let over = self.variant.column(column).over.as_ref();
                if over.is_none() && !flush {
                    continue;
                }
                // The joins in the brackets of the set, or of parts of it.
                let sets: Vec<usize> = (0..parts.len())
                    .filter(|&j| match (&parts[j], over) {
                        (
                            Part::Set {
                                of,
                                net,
                                gate: false,
                                ..
                            },
                            Some(over),
                        ) => *of == over.of && *net == over.net,
                        (Part::Set { gate: false, .. }, None) => true,
                        _ => false,
                    })
                    .collect();
                if sets.is_empty() {
                    continue;
                }
                // Of a part, its contacts alone, which the spine stands over.
                let chosen = match over {
                    Some(over) if !over.parts.is_empty() => {
                        let Some(chosen) = self.contact_set(over, "the column") else {
                            continue;
                        };
                        Some(chosen)
                    }
                    _ => None,
                };
                // The set's contacts that the joins in the brackets take,
                // left to right, each with its set in the diagram's words: a
                // contact on the axis that the other half's join takes first
                // is these joins' too, by the via that the two share.
                let mut members: Vec<(usize, &str)> = (0..taken.len())
                    .filter(|&k| taken[k].item == i && sets.contains(&taken[k].part))
                    .map(|k| (k, taken[k].set.as_str()))
                    .chain(
                        twice
                            .iter()
                            .filter(|(t, _)| t.item == i && sets.contains(&t.part))
                            .map(|(t, u)| (*u, t.set.as_str())),
                    )
                    .collect();
                members.sort_by_key(|&(k, _)| middle(taken[k].contact));
                // A part's contacts that the brackets don't take, as
                // another of the set's joins does, where the column can't
                // stand: `resolve` refuses a whole set's on the text.
                if let (Some(chosen), Some(over)) = (&chosen, over) {
                    let outside: Vec<&str> = chosen
                        .iter()
                        .filter(|c| {
                            !members
                                .iter()
                                .any(|&(k, _)| taken[k].contact.name == c.name)
                        })
                        .map(|c| c.name.as_str())
                        .collect();
                    if !outside.is_empty() {
                        self.fail(
                            over.range,
                            format!(
                                "{}'s `over` names {}, which the joins in brackets with it \
                                 don't take: a column stands over contacts that its brackets \
                                 hold, so list it with the part's join that takes them, or \
                                 name in `over` contacts of the joins in its brackets",
                                self.variant.name(column),
                                outside.join(", ")
                            ),
                        );
                        continue;
                    }
                    members
                        .retain(|&(k, _)| chosen.iter().any(|c| c.name == taken[k].contact.name));
                }
                if members.is_empty() {
                    continue;
                }
                let n = members.len();
                // On its run's own layer it stands on one pin, as no metal of
                // the run's joins it between two.
                if flush && n != 1 {
                    spined.insert(*via);
                    self.fail(
                        self.variant.thing(*via).range,
                        format!(
                            "{} is on {wire_layer}, the layer of {words}, so it stands on one of \
                             the pins in its brackets, on its metal, but they are {n} as placed: \
                             name the one that it stands on by a part of its set in `over`",
                            self.variant.name(column)
                        ),
                    );
                    continue;
                }
                spines.push(if n % 2 == 1 {
                    let (k, set) = members[n / 2];
                    if set != taken[k].set {
                        axis.insert(*via, set.to_string());
                    }
                    Spine::Contact(*via, k)
                } else {
                    Spine::Gap(*via, members[n / 2 - 1].0, members[n / 2].0)
                });
                spined.insert(*via);
            }
        }
        // The contacts that a column stands over a part of a set of.
        let parted: BTreeSet<usize> = spines
            .iter()
            .filter_map(|s| match s {
                Spine::Contact(via, k) => Some((*via, *k)),
                Spine::Gap(..) => None,
            })
            .filter(|(via, _)| {
                let column = self.variant.via(*via).column;
                self.variant
                    .column(column)
                    .over
                    .as_ref()
                    .is_some_and(|over| !over.parts.is_empty())
            })
            .map(|(_, k)| k)
            .collect();
        // The column that rises from each contact, the first over it, and
        // the others over it too, each of which stands on its pin where all
        // of them are on its layer.
        let mut rises: BTreeMap<usize, Id> = BTreeMap::new();
        let mut also: BTreeMap<usize, Vec<Id>> = BTreeMap::new();
        for spine in &spines {
            if let Spine::Contact(via, k) = spine {
                if rises.contains_key(k) {
                    also.entry(*k).or_default().push(*via);
                } else {
                    rises.insert(*k, *via);
                }
            }
        }
        // Each contact of the row below that faces one of the row above,
        // with no column between them: its via is the upper one's. So too
        // each gate strap of the row below that faces one of the row above:
        // a contact shares with a contact, a gate strap with a gate strap,
        // never one with the other. Two face each other where one via can
        // stand on both, as their windows stand ([`facing`]).
        let pdk = self.pdk;
        let judged = |lower: &Taken, upper: &Taken| -> Option<Facing> {
            if !(upper.sd == lower.sd
                && upper.gate == lower.gate
                && upper.side == Some(Side::Down)
                && upper.band != lower.band
                && group_of(upper) == group_of(lower))
            {
                return None;
            }
            let (w, v) = (window(lower.contact), window(upper.contact));
            let layer = layer_of(lower.contact);
            if layer != layer_of(upper.contact) {
                return Some(if v.x0 < w.x1 && w.x0 < v.x1 {
                    Facing::Shared
                } else {
                    Facing::Apart(facing::Near {
                        most: 0,
                        overlap: 0,
                        escape: 0,
                    })
                });
            }
            // Each via's least pad is a matched device's where its own
            // join's contact is one's metal ([`facing`]).
            let lower = facing::Join {
                window: &w,
                matched: lower.contact.matched,
            };
            let upper = facing::Join {
                window: &v,
                matched: upper.contact.matched,
            };
            Some(facing::facing(pdk, layer, lower, upper))
        };
        let below = |lower: &Taken| (lower.sd || lower.gate) && lower.side == Some(Side::Up);
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, lower) in taken.iter().enumerate() {
            if !below(lower) {
                continue;
            }
            // Several of the row below may share one of the row above's.
            if let Some(u) = taken
                .iter()
                .position(|upper| judged(lower, upper) == Some(Facing::Shared))
            {
                shared.insert(k, u);
            }
        }
        // The row above's joins whose vias the row below's share, once.
        let sharing: BTreeSet<usize> = shared.values().copied().collect();
        // Two of the rest that stand too near across for a via each and
        // too far off for one, candidates of each other, of which the rule
        // takes those whose one via the other reaches by a piece along the
        // track ([`super::reach`]), and which keep their refusal else; then,
        // of those that still share no via, two that stand too near for the
        // hand-off, a space past what two vias need, by the same conditions
        // and those of the second pass, which keep a via each else. In one
        // pass with the wider figure a join could have a second candidate
        // within the margin, and a pair that reached would be refused.
        let candidates = |free: &dyn Fn(usize) -> bool, margin: bool| {
            let mut found: Vec<reach::Candidate> = Vec::new();
            for (k, lower) in taken.iter().enumerate() {
                if !below(lower) || !free(k) {
                    continue;
                }
                let layer = layer_of(lower.contact);
                let reaches = self
                    .metal(layer)
                    .is_some_and(|bottom| top.is_some_and(|top| top > bottom));
                for (u, upper) in taken.iter().enumerate() {
                    if !reaches || !free(u) {
                        continue;
                    }
                    let refusal = match judged(lower, upper) {
                        // What the pair keeps where the reach is undone, the
                        // regions without a contact in its rows among it.
                        Some(Facing::TooNear(n, two)) => Some(facing::too_near(
                            &upper.set,
                            &lower.set,
                            lower.gate,
                            words,
                            &run.net,
                            layer,
                            &n,
                            &two,
                            &self.gates_moved(lower, upper),
                        )),
                        Some(Facing::Apart(n))
                            if margin
                                && n.escape > 0
                                && facing::hand_off(
                                    pdk,
                                    layer,
                                    upper.contact.matched,
                                    lower.contact.matched,
                                )
                                .is_some_and(|h| i128::from(n.most) < h) =>
                        {
                            None
                        }
                        _ => continue,
                    };
                    found.push(reach::Candidate {
                        lower: k,
                        upper: u,
                        refusal,
                    });
                }
            }
            found
        };
        let unshared = |k: usize| !shared.contains_key(&k) && !sharing.contains(&k);
        let narrow = candidates(&unshared, false);
        let seats = self.seats(run, &taken, &shared, &spines, top);
        let mut pairs = if narrow.is_empty() {
            Vec::new()
        } else {
            self.reaching_pairs(run, &taken, &twice, &narrow, &seats, top, false)
        };
        let first: BTreeSet<usize> = pairs.iter().flat_map(|p| [p.keeping, p.reaching]).collect();
        let wide = candidates(&|k| unshared(k) && !first.contains(&k), true);
        if !wide.is_empty() {
            let more = self.reaching_pairs(run, &taken, &twice, &wide, &seats, top, true);
            pairs.extend(more);
        }
        // Each reaching join, with the join whose via it reaches.
        let reached: BTreeMap<usize, usize> =
            pairs.iter().map(|p| (p.reaching, p.keeping)).collect();
        let keeping: BTreeMap<usize, usize> =
            pairs.iter().map(|p| (p.keeping, p.reaching)).collect();
        // The reaching joins of the second pass, whose run keeps a stop at
        // each, a junction at its place, as it had its via there.
        let held: BTreeSet<usize> = pairs
            .iter()
            .filter(|p| p.margin)
            .map(|p| p.reaching)
            .collect();
        // Two of them that each take a via of their own, which can't share
        // one: refused where two vias can't stand that near either, which
        // the lowering would fail to draw, and else recorded, which a
        // lowering's failure to keep apart names (`Expanded.apart`). Not a
        // pair one of whose vias a third join shares: the shared via serves
        // both rows, so a track for each row, the remedy that the refusal
        // and the record say, leaves the row of the join that takes its own
        // with two landings as near on its track. Whether those draw there
        // the expansion can't tell: they fail alike where the two are too
        // near of their own, and draw where the shared via carried what
        // the other row's join asks, its `cuts` among it, or where the
        // tracks take other layers (decisions/routing.md, "Two rows'
        // contacts, or two rows' gate straps, ..."). So it says that
        // remedy of no such pair, and the lowering says its own words. A
        // pair that reaches shares its via so too, and so is neither
        // refused nor recorded, nor is either of its joins with a third.
        let mut near: Vec<(usize, usize, facing::Near)> = Vec::new();
        let mut said: BTreeSet<(u32, u32)> = BTreeSet::new();
        let paired = |k: usize| reached.contains_key(&k) || keeping.contains_key(&k);
        for (k, lower) in taken.iter().enumerate() {
            if !below(lower) || shared.contains_key(&k) || paired(k) {
                continue;
            }
            let layer = layer_of(lower.contact);
            let reaches = self
                .metal(layer)
                .is_some_and(|bottom| top.is_some_and(|top| top > bottom));
            for (u, upper) in taken.iter().enumerate() {
                if sharing.contains(&u) || paired(u) {
                    continue;
                }
                match judged(lower, upper) {
                    Some(Facing::TooNear(n, two)) if reaches => {
                        if !said.insert((lower.range.start, upper.range.start)) {
                            continue;
                        }
                        let moved = self.gates_moved(lower, upper);
                        let message = facing::too_near(
                            &upper.set, &lower.set, lower.gate, words, &run.net, layer, &n, &two,
                            &moved,
                        );
                        self.fail(upper.range, message.clone());
                        self.fail(lower.range, message);
                    }
                    Some(Facing::Apart(n)) if reaches && n.escape > 0 => near.push((k, u, n)),
                    _ => {}
                }
            }
        }
        // A column that rises from a contact that shares the via of the one
        // facing it rises from that via, the upper contact's.
        rises = rises
            .into_iter()
            .map(|(k, via)| (shared.get(&k).copied().unwrap_or(k), via))
            .collect();
        also = also
            .into_iter()
            .map(|(k, vias)| (shared.get(&k).copied().unwrap_or(k), vias))
            .collect();
        let parted: BTreeSet<usize> = parted
            .into_iter()
            .map(|k| shared.get(&k).copied().unwrap_or(k))
            .collect();
        // Each contact's stop, and the via that an escape reaches.
        let mut stop_of: Vec<Option<Stop>> = vec![None; taken.len()];
        let mut refused: BTreeSet<u32> = BTreeSet::new();
        let mut vias: Vec<Option<String>> = vec![None; taken.len()];
        // Each contact that shares the via of one facing it comes after it,
        // and so does each join that reaches another's.
        let order: Vec<usize> = (0..taken.len())
            .filter(|k| !shared.contains_key(k) && !reached.contains_key(k))
            .chain(shared.keys().copied())
            .chain(reached.keys().copied())
            .collect();
        for k in order {
            let t = &taken[k];
            let contact = &t.contact.name;
            let base = format!("{name}/{contact}");
            let layer = layer_of(t.contact).to_string();
            let x = Some(middle(t.contact));
            // A cell's rail pin that lies across, on the run's own metal,
            // with no column rising from it: the run continues it from
            // pins at its ends, made with the pieces, and its own pin
            // would be one that nothing meets.
            let continued = t.side.is_none()
                && t.contact.kind.as_known() == Some(Kind::RAIL)
                && !t.contact.upright
                && !rises.contains_key(&k)
                && top.is_some()
                && top == self.metal(&layer);
            // The column that rises from it, and the layer it rises to.
            // `resolve` refuses a column over a set that is below its run's
            // layer, and on it but over a row of cells' pins.
            let rise = match rises.get(&k) {
                Some(&via) => {
                    let (column, _, column_layer) = self.column_of(via);
                    let station = self.station_name(column, run.line)?;
                    self.made.insert(station.clone());
                    Some((station, column_layer, self.variant.name(column), column))
                }
                None => None,
            };
            // A column on the pin's own layer stands on it: its station is
            // the pin, which the contact's own would be.
            let flush = rise.as_ref().is_some_and(|(_, column_layer, ..)| {
                self.metal(column_layer) == self.metal(&layer)
            });
            if !continued && !flush {
                self.pin(t);
            }
            // Every other column over the contact stands on its pin too, its
            // station a pin of its own on the contact, joined to the others by
            // the pin's metal, where it and the first are on the pin's layer:
            // a via at the pin rises to one column alone.
            for &via in also.get(&k).into_iter().flatten() {
                let (column, _, column_layer) = self.column_of(via);
                let Some(station) = self.station_name(column, run.line) else {
                    continue;
                };
                self.made.insert(station.clone());
                if flush && self.metal(&column_layer) == self.metal(&layer) {
                    self.flush_station(column, &station, t);
                    continue;
                }
                let first = rise.as_ref().map_or(String::new(), |r| r.2.clone());
                self.fail(
                    self.variant.thing(via).range,
                    format!(
                        "{} stands over {contact}, one of {}, as {first} does, but a via at a \
                         contact rises to one column alone, and only on the pin's own layer, \
                         {layer}, does each of two stand on the pin: join it to {first}, or \
                         put both on {layer}",
                        self.variant.name(column),
                        t.set
                    ),
                );
            }
            if t.side.is_some() {
                if top.is_none_or(|top| Some(top) <= self.metal(&layer)) {
                    vias[k] = None;
                    stop_of[k] = None;
                    if !refused.insert(t.range.start) {
                        continue;
                    }
                    self.fail(
                        t.range,
                        format!(
                            "{} escape on {layer} to a via up to the wire's layer, which \
                             {wire_layer} isn't above",
                            t.set
                        ),
                    );
                    continue;
                }
                if let Some(&u) = shared.get(&k).or_else(|| reached.get(&k)) {
                    vias[k] = vias[u].clone();
                    stop_of[k] = None;
                    // The via that it shares, or reaches, is its join's too,
                    // which the join's `cuts` names.
                    if let Some(via) = &vias[u] {
                        self.join_vias.entry(t.range).or_default().push(via.clone());
                    }
                    // A reaching join of the second pass keeps its stop on
                    // the run, a junction on the wire's metal that its
                    // turn's place holds across (below), so that the run's
                    // pieces stand across as they would with its via there.
                    if held.contains(&k) {
                        let node = format!("{base}.stop");
                        if !self.claim(&node, t.range) {
                            continue;
                        }
                        let kind = node_junction(&node, &wire_layer);
                        self.node(
                            kind,
                            &node,
                            t.range,
                            format!(
                                "the stop of {words} over one of {}, whose escape reaches the \
                                 via of one of {} along the track",
                                t.set, taken[u].set
                            ),
                        );
                        stop_of[k] = Some(Stop {
                            node,
                            key: contact.clone(),
                            x,
                            range: t.range,
                            rail: None,
                            lands: None,
                            pin: false,
                        });
                    }
                    continue;
                }
                let (via, via_top) = match &rise {
                    Some((station, column_layer, ..)) => (station.clone(), column_layer.clone()),
                    None => (format!("{base}.via"), wire_layer.clone()),
                };
                if !self.claim(&via, t.range) {
                    vias[k] = None;
                    stop_of[k] = None;
                    continue;
                }
                let what = match (&rise, shared.iter().find(|&(_, &u)| u == k)) {
                    (Some((_, _, column, _)), _) => format!(
                        "the via of {words} over the middle one of {}{}, which {column} rises \
                         from",
                        if parted.contains(&k) {
                            "the part of "
                        } else {
                            ""
                        },
                        rises
                            .get(&k)
                            .and_then(|via| axis.get(via))
                            .unwrap_or(&t.set)
                    ),
                    (None, Some((&lower, _))) => format!(
                        "the via of {words} over one of {} and the one of {} that faces it",
                        t.set, taken[lower].set
                    ),
                    (None, None) if keeping.contains_key(&k) => format!(
                        "the via of {words} over one of {}, which one of {} reaches along the \
                         track",
                        t.set, taken[keeping[&k]].set
                    ),
                    (None, None) => format!("the via of {words} over one of {}", t.set),
                };
                let kind = self.via(&via, &layer, &via_top, None);
                self.node(kind, &via, t.range, what);
                stop_of[k] = Some(Stop {
                    node: via.clone(),
                    key: contact.clone(),
                    x,
                    range: t.range,
                    rail: None,
                    lands: None,
                    pin: false,
                });
                vias[k] = Some(via);
            } else {
                vias[k] = None;
                if refused.contains(&t.range.start) {
                    stop_of[k] = None;
                    continue;
                }
                let (Some(top), Some(bottom)) = (top, self.metal(&layer)) else {
                    refused.insert(t.range.start);
                    stop_of[k] = None;
                    self.fail(t.range, format!("{} are on {layer}, no metal", t.set));
                    continue;
                };
                // `resolve` refuses a strap above m1 over a transistor's contacts.
                // A column over an odd number of them rises from a via on the
                // middle one, which the placed fingers decide.
                if t.transistor && rise.is_some() {
                    refused.insert(t.range.start);
                    stop_of[k] = None;
                    self.fail(
                        t.range,
                        format!(
                            "a column stands over {}, which {words} takes on {layer}, and they \
                             are odd in number as placed, so it would rise from a via on the \
                             middle one, and no via stands on a transistor's contact, as its pad \
                             is wider than its window: a wire on a track takes them, with the \
                             column in brackets with them",
                            t.set
                        ),
                    );
                    continue;
                }
                // Up from the pin's metal, never down to it (the module's
                // documentation): the front end reads a landing so.
                if top < bottom {
                    refused.insert(t.range.start);
                    stop_of[k] = None;
                    self.fail(
                        t.range,
                        format!(
                            "{} are on {layer}, above the layer of {words}, {wire_layer}, \
                             which a via from their metal up to it can't reach",
                            t.set
                        ),
                    );
                    continue;
                }
                // A row of capacitor units' foot: a stub on its metal to a
                // via beyond the row's bound, which an order holds there,
                // never a via at the foot ([`Expander::foot`]).
                if let Some(legs) = t.foot {
                    let via = match self.foot(run, t, &base, legs, group_of(t)) {
                        None => {
                            refused.insert(t.range.start);
                            stop_of[k] = None;
                            continue;
                        }
                        // An aligned foot of another row's via, which is no
                        // stop of its own, as a shared contact's isn't.
                        Some(super::feet::FootVia::Shared(via)) => {
                            vias[k] = Some(via);
                            stop_of[k] = None;
                            continue;
                        }
                        Some(super::feet::FootVia::New(via)) => via,
                    };
                    stop_of[k] = Some(Stop {
                        node: via,
                        key: contact.clone(),
                        x,
                        range: t.range,
                        rail: None,
                        lands: None,
                        pin: false,
                    });
                    continue;
                }
                if top == bottom && rise.is_none() {
                    stop_of[k] = Some(Stop {
                        node: contact.clone(),
                        key: contact.clone(),
                        x,
                        range: t.range,
                        rail: continued.then_some(k),
                        lands: Some(t.band),
                        pin: true,
                    });
                    continue;
                }
                // A column on the pin's own layer, the run's, stands on the
                // pin, its station the pin itself, which the run stops on.
                if let (true, Some((station, _, _, column))) = (flush, &rise) {
                    if !self.flush_station(*column, station, t) {
                        stop_of[k] = None;
                        continue;
                    }
                    stop_of[k] = Some(Stop {
                        node: station.clone(),
                        key: contact.clone(),
                        x,
                        range: t.range,
                        rail: None,
                        lands: Some(t.band),
                        pin: true,
                    });
                    continue;
                }
                let (via, via_top, what) = match &rise {
                    Some((station, column_layer, column, _)) => (
                        station.clone(),
                        column_layer.clone(),
                        format!(
                            "the via of {words} on the middle one of {}, which {column} rises \
                             from",
                            t.set
                        ),
                    ),
                    None => (
                        format!("{base}.via"),
                        wire_layer.clone(),
                        format!("the via of {words} on one of {}", t.set),
                    ),
                };
                if !self.claim(&via, t.range) {
                    stop_of[k] = None;
                    continue;
                }
                let kind = self.via(&via, &layer, &via_top, Some(contact));
                self.node(kind, &via, t.range, what);
                stop_of[k] = Some(Stop {
                    node: via,
                    key: contact.clone(),
                    x,
                    range: t.range,
                    rail: None,
                    lands: (top == bottom).then_some(t.band),
                    pin: false,
                });
            }
        }
        // A contact's node on the run: its stop, or the via that it shares,
        // or reaches, which a reaching join's stop on the run stands for.
        let node_of = |k: usize| -> Option<String> {
            if reached.contains_key(&k) {
                return vias[k].clone();
            }
            stop_of[k]
                .as_ref()
                .map(|s| s.node.clone())
                .or_else(|| vias[k].clone())
        };
        // What a join makes of each contact of its set, a point of the
        // symmetry statements: its via, or none where its node is its pin on
        // its own metal, which the rows place. A wire's join is a point of
        // its track; a strap's, which takes no track, is its row's own, and
        // where it names a whole row with halves, each half's.
        let points = taken
            .iter()
            .enumerate()
            .chain(twice.iter().map(|(t, u)| (*u, t)));
        // The turn of a reach, named after its reaching strap or contact.
        let turn_of = |r: usize| format!("{name}/{}.turn", taken[r].contact.name);
        // Which of a reach's joins a contact's is, which the statements
        // map to the same of another's (`super::reach::unlike`).
        let role = |k: usize| -> Option<reach::Role> {
            match (keeping.get(&k), reached.contains_key(&k)) {
                (Some(&r), _) => Some(reach::Role {
                    turn: turn_of(r),
                    keeps: true,
                }),
                (None, true) => Some(reach::Role {
                    turn: turn_of(k),
                    keeps: false,
                }),
                (None, false) => None,
            }
        };
        for (k, t) in points {
            let node = node_of(k).filter(|n| self.vias.contains(n));
            if let Some(via) = &node
                && t.range != taken[k].range
            {
                // The via of a contact that another join takes too is its
                // join's, which the join's `cuts` names.
                self.join_vias.entry(t.range).or_default().push(via.clone());
            }
            for (line, of) in self.points_of(run.track, t) {
                let point = Point {
                    line: Line::Line(line),
                    place: Place::Set(Set {
                        of,
                        net: t.net.clone(),
                        gate: t.gate,
                    }),
                };
                let mut landed = super::symmetry::landed(node.clone(), t.contact);
                landed.reach = role(k);
                self.made_point(point, landed, t.key);
            }
        }
        // A column in brackets against the stops of its group written before
        // and after its brackets, each with a node (brackets.rs). Each
        // written occurrence counts, with the stop that it takes: what the
        // run takes, then each second occurrence of a contact on the frame's
        // axis (`twice`), whose stop is the first's. And each stop stands at
        // the contact whose stop its node is: a via that a facing join
        // shares, or that a join reaches, stands at the join that keeps it.
        let occurrences: Vec<(&Taken, usize)> = (taken.iter().enumerate())
            .map(|(k, t)| (t, k))
            .chain(twice.iter().map(|(t, u)| (t, *u)))
            .collect();
        let joins: Vec<&Taken> = occurrences.iter().map(|&(t, _)| t).collect();
        let keeper: BTreeMap<String, usize> = (0..taken.len())
            .filter_map(|k| stop_of[k].as_ref().map(|s| (s.node.clone(), k)))
            .collect();
        let place = |k: usize| -> i64 {
            let kept = node_of(k)
                .and_then(|n| keeper.get(&n).copied())
                .unwrap_or(k);
            middle(taken[kept].contact)
        };
        let written = |n: usize| {
            let (_, k) = occurrences[n];
            Written {
                index: n,
                stop: k,
                x: place(k),
            }
        };
        let outside = |i: usize| -> (Vec<Written>, Vec<Written>) {
            let group = (occurrences.iter())
                .find(|(t, _)| t.item == i)
                .and_then(|&(t, _)| group_of(t));
            let side = |before: bool| -> Vec<Written> {
                (0..occurrences.len())
                    .filter(|&n| {
                        let (t, k) = occurrences[n];
                        t.item != i
                            && (t.item < i) == before
                            && group_of(t) == group
                            && node_of(k).is_some()
                    })
                    .map(written)
                    .collect()
            };
            (side(true), side(false))
        };
        // The stops in the order written: the contacts between two columns
        // as placed, the rest where the text puts them; and the columns'
        // stops' nodes, each with its column in the diagram's words.
        enum Slot {
            Group(Vec<Stop>),
            Fixed(Stop),
        }
        let mut slots: Vec<Slot> = Vec::new();
        let mut named: BTreeMap<String, String> = BTreeMap::new();
        let count = run.items.len();
        let mut landings: Vec<(Id, usize, usize)> = Vec::new();
        for (i, (bracket, parts)) in run.items.iter().enumerate() {
            let among = *bracket && parts.iter().any(|p| matches!(p, Part::Set { .. }));
            for (j, part) in parts.iter().enumerate() {
                match part {
                    Part::Set { .. } => {
                        let stops: Vec<Stop> = (0..taken.len())
                            .filter(|&k| taken[k].item == i && taken[k].part == j)
                            .filter_map(|k| stop_of[k].clone())
                            .collect();
                        match slots.last_mut() {
                            Some(Slot::Group(group)) => group.extend(stops),
                            _ => slots.push(Slot::Group(stops)),
                        }
                    }
                    Part::Column(via) if among => {
                        let gap = spines.iter().find_map(|s| match s {
                            Spine::Gap(v, l, r) if v == via => Some((*l, *r)),
                            _ => None,
                        });
                        // The occurrences in the brackets, but those that a
                        // join refused, which have no node.
                        let members: Vec<usize> = (0..occurrences.len())
                            .filter(|&n| {
                                let (t, k) = occurrences[n];
                                t.item == i && node_of(k).is_some()
                            })
                            .collect();
                        let (before, after) = outside(i);
                        // A column over a set stands on what its `over` names,
                        // or between its middle two, each of which stands
                        // where the text puts the column.
                        let over: Vec<usize> = spines
                            .iter()
                            .filter_map(|s| match s {
                                Spine::Contact(v, k) if v == via => Some(vec![*k]),
                                Spine::Gap(v, l, r) if v == via => Some(vec![*l, *r]),
                                _ => None,
                            })
                            .flatten()
                            .collect();
                        let misplaced = over.iter().find_map(|&k| {
                            // Its occurrence in the brackets.
                            let n = (members.iter().copied())
                                .find(|&n| occurrences[n].1 == k)
                                .unwrap_or(k);
                            brackets::stand(&[written(n)], &before, &after)
                                .filter(|s| !matches!(s, Stand::Among(..)))
                        });
                        if let Some(stand) = misplaced {
                            self.refuse_bracket(run, &joins, *via, &members, &stand);
                            continue;
                        }
                        if spined.contains(via) && gap.is_none() {
                            continue;
                        }
                        let (first, last) = match gap {
                            Some(pair) => pair,
                            None => {
                                let own: Vec<Written> =
                                    members.iter().map(|&n| written(n)).collect();
                                match brackets::stand(&own, &before, &after) {
                                    Some(Stand::Among(first, last)) => (first, last),
                                    Some(stand) => {
                                        self.refuse_bracket(run, &joins, *via, &members, &stand);
                                        continue;
                                    }
                                    None => continue,
                                }
                            }
                        };
                        let on_pins = [first, last]
                            .iter()
                            .any(|&k| node_of(k).is_none_or(|n| !self.vias.contains(&n)));
                        if on_pins && gap.is_some() {
                            // Between two terminals on the run's own metal:
                            // a via of the run between them.
                            let (column, column_label, _) = self.column_of(*via);
                            let station = self.landing(run, *via, column, None)?;
                            let x =
                                (middle(taken[first].contact) + middle(taken[last].contact)) / 2;
                            if let Some(Slot::Group(group)) = slots.last_mut() {
                                group.push(Stop {
                                    node: station,
                                    key: column_label,
                                    x: Some(x),
                                    range: self.variant.thing(*via).range,
                                    rail: None,
                                    lands: None,
                                    pin: false,
                                });
                            }
                            continue;
                        }
                        if on_pins {
                            self.fail(
                                self.variant.thing(*via).range,
                                format!(
                                    "this column lands on {words} among the sets in its \
                                     brackets, between the vias of their first and last \
                                     contacts, but {} stand on the run's own metal, with no via",
                                    taken[first].set
                                ),
                            );
                            continue;
                        }
                        landings.push((*via, first, last));
                    }
                    Part::Column(via) => {
                        let (column, column_label, _) = self.column_of(*via);
                        let node = self.station_node(column, run.line)?;
                        named.insert(node.clone(), self.variant.name(column));
                        slots.push(Slot::Fixed(Stop {
                            node,
                            key: column_label,
                            x: None,
                            range: self.variant.thing(*via).range,
                            rail: None,
                            lands: None,
                            pin: false,
                        }));
                    }
                    Part::End(range) => {
                        let side = if i == 0 && count > 1 { "left" } else { "right" };
                        let end = format!("{name}.{side}");
                        if !self.claim(&end, *range) {
                            continue;
                        }
                        let mut kind = node_junction(&end, &wire_layer);
                        if let node::Kind::Junction(j) = &mut kind {
                            j.reaching = true;
                        }
                        self.node(kind, &end, *range, format!("the free end of {words}"));
                        if let (Some(track), Some(wire)) = (run.track, run.wire) {
                            let half = if i == 0 { Half::Left } else { Half::Right };
                            let point = Point {
                                line: Line::Line(track),
                                place: Place::End(wire, half),
                            };
                            self.made_point(point, super::symmetry::nowhere(end.clone()), *range);
                        }
                        slots.push(Slot::Fixed(Stop {
                            node: end,
                            key: side.to_string(),
                            x: None,
                            range: *range,
                            rail: None,
                            lands: None,
                            pin: false,
                        }));
                    }
                    Part::Rail(rail, end, join) => {
                        // A strap lands on a rail's end on the side where its
                        // other joins stand, there a point of the symmetry
                        // statements; `resolve` refuses a landing that has
                        // no such side.
                        let Some(half) = *end else {
                            let message = format!(
                                "{} lands on {} with no end on the one side where its other \
                                 joins stand",
                                run.words,
                                self.variant.name(*rail)
                            );
                            self.fail(run.range, message);
                            continue;
                        };
                        let stop = self.rail_landing(run, *rail, half)?;
                        // The landing's via is its join's, which the join's
                        // `cuts` names.
                        self.join_vias
                            .entry(*join)
                            .or_default()
                            .push(stop.node.clone());
                        let point = Point {
                            line: Line::Line(*rail),
                            place: Place::RailEnd(*rail, half),
                        };
                        self.made_point(
                            point,
                            super::symmetry::nowhere(stop.node.clone()),
                            run.range,
                        );
                        slots.push(Slot::Fixed(stop));
                    }
                }
            }
        }
        // The contacts between two columns stand as placed, and each group
        // of them right of the one before.
        let mut stops: Vec<Stop> = Vec::new();
        let mut before: Option<(i64, String)> = None;
        // The columns written since the last group, in the diagram's words.
        let mut between: Vec<String> = Vec::new();
        for slot in slots {
            match slot {
                Slot::Fixed(stop) => {
                    between.extend(named.get(&stop.node).cloned());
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
                            "the rows place {} at or left of {set}, which {words} writes \
                             before it with {parting} between",
                            taken
                                .iter()
                                .find(|t| t.range == first.range)
                                .map_or("these", |t| t.set.as_str())
                        );
                        self.fail(first.range, message);
                        return None;
                    }
                    between.clear();
                    if let Some(last) = group.last() {
                        let set = taken
                            .iter()
                            .find(|t| t.range == last.range)
                            .map_or(String::new(), |t| t.set.clone());
                        before = last.x.map(|x| (x, set));
                    }
                    stops.extend(group);
                }
            }
        }
        for edge in [Edge::Left, Edge::Right] {
            if !run.to.contains(&edge) {
                continue;
            }
            let end = format!("{name}.{edge}");
            let what = format!("the end of {words} at the cell's {edge} edge");
            if !self.boundary(&end, &wire_layer, edge, run.range, what) {
                continue;
            }
            let stop = Stop {
                node: end,
                key: edge.as_str().to_string(),
                x: None,
                range: run.range,
                rail: None,
                lands: None,
                pin: false,
            };
            match edge {
                Edge::Left => stops.insert(0, stop),
                _ => stops.push(stop),
            }
        }
        // A wire that takes one terminal alone, on the terminal's own
        // metal, would be its pin and nothing else: no via, escape or run,
        // which the lowering refuses as a terminal that nothing meets; and
        // one that takes a cell's rail pin alone so continues it nowhere.
        if let [stop] = &stops[..]
            && stop.node == stop.key
            && taken.len() == 1
        {
            let message = match stop.rail {
                None => format!(
                    "{words} takes one of {} alone, on its own metal, {wire_layer}, so it draws \
                     nothing beyond the terminal",
                    taken[0].set
                ),
                Some(_) => format!(
                    "{words} takes one of {}, a cell's rail pin, alone, on its own metal, \
                     {wire_layer}, so it continues the rail nowhere: a wire that continues a \
                     rail runs on from it to a column or to an edge in its `to`",
                    taken[0].set
                ),
            };
            self.fail(taken[0].range, message);
            return None;
        }
        // The landings among the sets in brackets.
        let mut on_metal: BTreeSet<String> = stops
            .iter()
            .filter(|s| s.rail.is_none())
            .map(|s| s.node.clone())
            .collect();
        let mut landed: Vec<(Id, String, String)> = Vec::new();
        for (via, first, last) in landings {
            let (Some(a), Some(b)) = (node_of(first), node_of(last)) else {
                continue;
            };
            let column = self.variant.via(via).column;
            on_metal.extend(self.landing(run, via, column, Some((a.clone(), b.clone()))));
            landed.push((via, a, b));
        }
        // The escapes, then the run. A reaching join's escape ends at its
        // turn, a junction marked as a joint's on the escape's metal, from
        // which its piece runs along the track to the via that it reaches,
        // towards the keeping join (graph.proto's `Junction.joint`).
        for (k, (t, via)) in taken.iter().zip(&vias).enumerate() {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            let escape = format!("{name}/{}.escape", t.contact.name);
            if !self.claim(&escape, t.range) {
                continue;
            }
            let direction = match side {
                Side::Up => segment::Direction::UP,
                Side::Down => segment::Direction::DOWN,
            };
            let layer = layer_of(t.contact);
            match reached.get(&k) {
                Some(&kept) => {
                    let turn = turn_of(k);
                    let piece = format!("{name}/{}.piece", t.contact.name);
                    if !self.claim(&turn, t.range) || !self.claim(&piece, t.range) {
                        continue;
                    }
                    let mut kind = node_junction(&turn, layer);
                    if let node::Kind::Junction(j) = &mut kind {
                        j.joint = true;
                    }
                    let other = &taken[kept];
                    self.node(
                        kind,
                        &turn,
                        t.range,
                        format!(
                            "the turn of the escape from one of {} to {words}, which reaches \
                             the via of one of {} along the track",
                            t.set, other.set
                        ),
                    );
                    self.segment(
                        &escape,
                        layer,
                        &t.contact.name,
                        &turn,
                        direction,
                        false,
                        t.range,
                        format!("the escape from one of {} to its turn on {words}", t.set),
                    );
                    let way = if middle(other.contact) > middle(t.contact) {
                        segment::Direction::RIGHT
                    } else {
                        segment::Direction::LEFT
                    };
                    self.segment(
                        &piece,
                        layer,
                        &turn,
                        via,
                        way,
                        false,
                        t.range,
                        format!(
                            "the piece of {words} along the track from the turn of one of {} to \
                             the via of one of {}",
                            t.set, other.set
                        ),
                    );
                    let (w, v) = (window(t.contact), window(other.contact));
                    let (upper, lower) = if t.side == Some(Side::Down) {
                        (t.range, other.range)
                    } else {
                        (other.range, t.range)
                    };
                    let refusal = pairs
                        .iter()
                        .find(|p| p.reaching == k)
                        .and_then(|p| p.refusal.clone());
                    if let Some(track) = run.track {
                        self.reaches.push(reach::Reach {
                            turn,
                            piece,
                            track,
                            net: run.net.clone(),
                            words: words.clone(),
                            layer: layer.to_string(),
                            span: (w.x0.min(v.x0), w.x1.max(v.x1)),
                            upper,
                            lower,
                            reaching: t.range,
                            keeping_set: other.set.clone(),
                            reaching_set: t.set.clone(),
                            refusal,
                            gate: t.gate,
                        });
                    }
                }
                None => {
                    self.segment(
                        &escape,
                        layer,
                        &t.contact.name,
                        via,
                        direction,
                        false,
                        t.range,
                        format!("the escape from one of {} to {words}", t.set),
                    );
                }
            }
            if let Some(track) = run.track {
                self.escapes.push(reach::Escape {
                    net: run.net.clone(),
                    layer: layer.to_string(),
                    band: t.band,
                    track,
                    window: window(t.contact),
                    set: t.set.clone(),
                    words: words.clone(),
                    range: t.range,
                });
            }
        }
        // Two rows' joins that take a via each, which their windows hold
        // too far off for one shared via: what a failure to keep their vias
        // and escapes apart says of them.
        for (k, u, n) in &near {
            let (Some(lower_via), Some(upper_via)) = (&vias[*k], &vias[*u]) else {
                continue;
            };
            if lower_via == upper_via {
                continue;
            }
            let (lower, upper) = (&taken[*k], &taken[*u]);
            let moved = self.gates_moved(lower, upper);
            let escape = |t: &Taken| format!("{name}/{}.escape", t.contact.name);
            // Below the wire's metal: the escapes' metal, each cut up from
            // it and each metal between. On the wire's own metal the two
            // vias' pads are the wire's.
            let bottom = layer_of(lower.contact);
            let (Some(from), Some(to)) = (self.metal(bottom), top) else {
                continue;
            };
            let layers = self.metals[from..to]
                .iter()
                .flat_map(|metal| {
                    std::iter::once(metal.clone())
                        .chain(self.pdk.cuts.get(metal).map(|(cut, ..)| cut.clone()))
                })
                .collect();
            self.apart.push(ApartJoins {
                upper: vec![upper_via.clone(), escape(upper)],
                lower: vec![lower_via.clone(), escape(lower)],
                layers,
                words: facing::apart(
                    &upper.set,
                    &lower.set,
                    lower.gate,
                    words,
                    &run.net,
                    layer_of(lower.contact),
                    n,
                    &moved,
                ),
                ..Default::default()
            });
        }
        let mut pieces = Vec::new();
        // The continued rail pins among the stops, by their places, and the
        // pins at their ends, each made once.
        let rails: Vec<usize> = (0..stops.len())
            .filter(|&i| stops[i].rail.is_some())
            .collect();
        // A pin on the run's own metal that no continuation passes: a
        // terminal's, or a rail pin that the run doesn't continue, as one
        // that stands upright, which the lowering would take for the rail's
        // own at the start of a piece that continues one.
        let blocks = |j: usize| stops[j].pin && stops[j].rail.is_none();
        let mut ends: BTreeMap<(usize, Edge), String> = BTreeMap::new();
        // Each piece's segment as the lowering sizes it: a continued
        // piece as wide as its rail is across, which parts its run from
        // the run's own width (`straight`), and every piece as wide as a
        // `width` statement of its net makes it on its layer, by the
        // lowering's own rule (`straight_runs::stated_width`).
        let stated = self.stated_width(&run.net, &wire_layer);
        let mut sized: Vec<Segment> = Vec::new();
        for i in 0..stops.len().saturating_sub(1) {
            let (a, b) = (&stops[i], &stops[i + 1]);
            // The rail that the piece continues: the nearest at or left of
            // its left stop, rightward, where no pin stands between; else
            // the nearest right of it, leftward, where none stands between.
            let rightward = rails
                .iter()
                .rev()
                .copied()
                .find(|&r| r <= i)
                .filter(|&r| (r + 1..=i).all(|j| !blocks(j)));
            let leftward = rails
                .iter()
                .copied()
                .find(|&r| r > i)
                .filter(|&r| (i + 1..r).all(|j| !blocks(j)));
            let (left, right) = match (rightward, leftward) {
                (Some(_), _) => (
                    self.continued_end(run, &taken, a, i, Edge::Right, &mut ends),
                    self.continued_end(run, &taken, b, i + 1, Edge::Left, &mut ends),
                ),
                (None, Some(_)) => (
                    (a.node.clone(), a.key.clone()),
                    self.continued_end(run, &taken, b, i + 1, Edge::Left, &mut ends),
                ),
                (None, None) => (
                    (a.node.clone(), a.key.clone()),
                    (b.node.clone(), b.key.clone()),
                ),
            };
            let (left_node, left_key) = left;
            let (right_node, right_key) = right;
            // A piece that continues a rail runs from the rail's end, or
            // from the end of the piece before it that continues it.
            let (start, end, keys, direction, continued, what) = match (rightward, leftward) {
                (Some(r), _) => (
                    &left_node,
                    &right_node,
                    (&left_key, &right_key),
                    segment::Direction::RIGHT,
                    true,
                    format!(
                        "a piece of {words}, which continues {} rightward",
                        rail_words(&taken, &stops[r])
                    ),
                ),
                (None, Some(r)) => (
                    &right_node,
                    &left_node,
                    (&right_key, &left_key),
                    segment::Direction::LEFT,
                    true,
                    format!(
                        "a piece of {words}, which continues {} leftward",
                        rail_words(&taken, &stops[r])
                    ),
                ),
                (None, None) => (
                    &left_node,
                    &right_node,
                    (&left_key, &right_key),
                    segment::Direction::RIGHT,
                    false,
                    format!("a piece of {words}"),
                ),
            };
            let piece = format!("{name}/{}-{}", keys.0, keys.1);
            if !self.claim(&piece, run.range) {
                continue;
            }
            self.segment(
                &piece,
                &wire_layer,
                start,
                end,
                direction,
                continued,
                run.range,
                what,
            );
            // A strap's own width sizes its piece, but one that continues
            // a cell's rail pin, which is as wide as the rail is across.
            if let Some(width) = run.width {
                if continued {
                    let message = format!(
                        "{words} is {width} nm wide by its own width, but its piece {piece} \
                         continues a cell's rail pin, which it takes on as wide as the rail is \
                         across: leave the width out, or join the rail by a column"
                    );
                    self.fail(run.range, message);
                } else {
                    self.size_last(width);
                }
            }
            let across = match rightward.or(leftward) {
                Some(r) if continued => stops[r].rail.map_or(0, |k| {
                    let w = window(taken[k].contact);
                    w.y1 - w.y0
                }),
                _ => 0,
            };
            // The net's width overrides the rail's, as the lowering sizes
            // the segments by the width statements after the
            // continuations (`widths`), and refuses a continuation that it
            // would size otherwise than its rail; a strap's own width, with
            // which the front end holds the net's to agree, sizes the rest.
            let across = stated
                .or(run.width.filter(|_| !continued))
                .unwrap_or(across);
            sized.push(Segment {
                name: piece.clone(),
                layer: wire_layer.clone(),
                start: start.clone(),
                end: end.clone(),
                direction: EnumValue::from(direction),
                width: across,
                continues: continued,
                ..Default::default()
            });
            pieces.push((piece, left_node.clone(), right_node.clone()));
        }
        on_metal.extend(ends.values().cloned());
        self.on_metal.push((wire_layer.clone(), on_metal.clone()));
        // The pins on its own metal that its pieces land on: its stops' on
        // a contact's pin, and its continued rails' end pins.
        let mut pins: BTreeMap<String, Id> = stops
            .iter()
            .filter(|s| s.rail.is_none())
            .filter_map(|s| Some((s.node.clone(), s.lands?)))
            .collect();
        for &(at, _) in ends.keys() {
            if let (Some(band), Some(pin)) = (stops[at].lands, ends.get(&(at, Edge::Left))) {
                pins.insert(pin.clone(), band);
            }
            if let (Some(band), Some(pin)) = (stops[at].lands, ends.get(&(at, Edge::Right))) {
                pins.insert(pin.clone(), band);
            }
        }
        let columns_landed = landed
            .iter()
            .map(|(via, a, b)| (self.variant.via(*via).column, a.clone(), b.clone()))
            .collect();
        let made = Made {
            stops: Vec::new(),
            runs: straight(&sized),
            pieces,
            metal: on_metal,
            pins,
            landed: columns_landed,
        };
        // Each landing among the sets in brackets stands on one straight
        // run of the run as made, which holds both nodes that it lands
        // between (`Via.on`): a continued rail pin between them parts the
        // run, and the lowering would find no run that holds both.
        let runs = &made.runs;
        let run_of = |node: &str| {
            runs.iter().position(|r| {
                r.iter().any(|&k| {
                    let (_, left, right) = &made.pieces[k];
                    left == node || right == node
                })
            })
        };
        for (via, a, b) in &landed {
            if a == b || run_of(a).is_some_and(|r| run_of(b) == Some(r)) {
                continue;
            }
            let column = self.variant.via(*via).column;
            let message = format!(
                "{} lands on {words} among the sets in its brackets, between {a} and {b}, but no \
                 straight run of it holds both, as the lowering finds them: a cell's rail pin \
                 that it continues parts it between them, or its continuation of one ends \
                 between them, where the run goes on at its own width: bracket the column with \
                 sets that one run holds",
                self.variant.name(column)
            );
            self.fail(self.variant.thing(*via).range, message);
        }
        // A continued rail's stop by its end pin, the left one where it
        // has one.
        for (i, stop) in stops.iter_mut().enumerate() {
            if stop.rail.is_some()
                && let Some(end) = ends
                    .get(&(i, Edge::Left))
                    .or_else(|| ends.get(&(i, Edge::Right)))
            {
                stop.node = end.clone();
            }
        }
        // The accesses: a contact's envelope the vias of every contact
        // that the wire takes, a gate strap's none.
        let mut envelope: Vec<String> = Vec::new();
        for (t, via) in taken.iter().zip(&vias) {
            if let (true, Some(via)) = (t.sd, via)
                && !envelope.contains(via)
            {
                envelope.push(via.clone());
            }
        }
        // Each reach's turn stands between the via that it reaches and the
        // wire's next stop beyond it, as the wire lists its joins: an order
        // holds that stop beyond the turn, as the run's pieces hold the
        // stops that the run passes, where it is no edge of the cell, which
        // stands beyond everything.
        for (&r, &kept) in &reached {
            // The second pass's stop stands at the turn's place: the run's
            // pieces hold the stop beyond it, as they held it beyond the
            // reaching join's via.
            if held.contains(&r) {
                let stop = format!("{name}/{}.stop", taken[r].contact.name);
                let turn = turn_of(r);
                let distance = format!("{stop}/{turn}");
                if !self.claim(&distance, taken[r].range) {
                    continue;
                }
                self.graph.distances.push(Distance {
                    name: distance.clone(),
                    first: stop.clone(),
                    second: turn,
                    most: 0,
                    ..Default::default()
                });
                let what = format!(
                    "the distance that holds {stop}, the stop of {words} over one of {}, at the \
                     turn of its escape, which reaches the via of one of {}",
                    taken[r].set, taken[kept].set
                );
                self.distances.push(origin(&distance, taken[r].range, what));
                continue;
            }
            let Some(via) = &vias[kept] else {
                continue;
            };
            let Some(at) = stops.iter().position(|s| &s.node == via) else {
                continue;
            };
            let left = middle(taken[r].contact) < middle(taken[kept].contact);
            let beyond = if left {
                at.checked_sub(1).and_then(|i| stops.get(i))
            } else {
                stops.get(at + 1)
            };
            let Some(beyond) = beyond else {
                continue;
            };
            let edge = run
                .to
                .iter()
                .any(|edge| beyond.node == format!("{name}.{edge}"));
            if edge {
                continue;
            }
            let turn = turn_of(r);
            let items = if left {
                [beyond.node.clone(), turn]
            } else {
                [turn, beyond.node.clone()]
            };
            let order = format!("{}/{}", items[0], items[1]);
            if !self.claim(&order, taken[r].range) {
                continue;
            }
            self.graph.orders.push(SpatialOrder {
                direction: EnumValue::from(spatial_order::Direction::LEFT_TO_RIGHT),
                items: items.to_vec(),
                name: order.clone(),
                ..Default::default()
            });
            let what = format!(
                "the order that holds {}, the next stop of {words} beyond one of {}, beyond the \
                 turn of its escape, which reaches the via of one of {}, as the wire lists them",
                beyond.node, taken[r].set, taken[kept].set
            );
            self.orders.push(origin(&order, taken[r].range, what));
        }
        for (k, (t, via)) in taken.iter().zip(&vias).enumerate() {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            // A reaching join has no access: its escape ends at its turn.
            if reached.contains_key(&k) {
                continue;
            }
            let access = format!("{name}/{}", t.contact.name);
            if !self.claim(&access, t.range) {
                continue;
            }
            self.graph.accesses.push(NativeAccess {
                name: access.clone(),
                pin: t.contact.name.clone(),
                landing: via.clone(),
                side: EnumValue::from(match side {
                    Side::Up => native_access::Side::UP,
                    Side::Down => native_access::Side::DOWN,
                }),
                envelope: if t.sd { envelope.clone() } else { Vec::new() },
                ..Default::default()
            });
            self.accesses.push(origin(
                &access,
                t.range,
                format!("the access from {words} to one of {}", t.set),
            ));
        }
        Some(Made {
            stops: stops.into_iter().map(|s| s.node).collect(),
            ..made
        })
    }

    /// The stops of `run` as they stand before the reaching pairs share
    /// their vias, once two written joins of one placed terminal are one
    /// stop and aligned joins share theirs (`shared`), as the run makes them
    /// on the metal `top`: an edge of its `to` at each end, what the text
    /// places where it writes it, and between two of those the contacts and
    /// gate straps that `taken` takes, left to right as placed, with a
    /// column over two terminals on the run's own metal among them
    /// ([`reach::Seat`]).
    fn seats(
        &self,
        run: &Run,
        taken: &[Taken],
        shared: &BTreeMap<usize, usize>,
        spines: &[Spine],
        top: Option<usize>,
    ) -> Vec<reach::Seat> {
        let placed = |x: Option<i64>| reach::Seat { contact: None, x };
        let mut seats: Vec<reach::Seat> = Vec::new();
        if run.to.contains(&Edge::Left) {
            seats.push(placed(None));
        }
        let mut group: Vec<reach::Seat> = Vec::new();
        let flush = |group: &mut Vec<reach::Seat>, seats: &mut Vec<reach::Seat>| {
            group.sort_by_key(|s| s.x);
            seats.append(group);
        };
        let on_pins =
            |k: usize| taken[k].side.is_none() && self.metal(layer_of(taken[k].contact)) == top;
        for (i, (bracket, parts)) in run.items.iter().enumerate() {
            let among = *bracket && parts.iter().any(|p| matches!(p, Part::Set { .. }));
            for (j, part) in parts.iter().enumerate() {
                match part {
                    Part::Set { .. } => group.extend(
                        (0..taken.len())
                            .filter(|&k| {
                                taken[k].item == i && taken[k].part == j && !shared.contains_key(&k)
                            })
                            .map(|k| reach::Seat {
                                contact: Some(k),
                                x: Some(middle(taken[k].contact)),
                            }),
                    ),
                    Part::Column(via) if among => {
                        let gap = spines.iter().find_map(|s| match s {
                            Spine::Gap(v, l, r) if v == via => Some((*l, *r)),
                            _ => None,
                        });
                        if let Some((l, r)) = gap
                            && (on_pins(l) || on_pins(r))
                        {
                            let x = (middle(taken[l].contact) + middle(taken[r].contact)) / 2;
                            group.push(placed(Some(x)));
                        }
                    }
                    _ => {
                        flush(&mut group, &mut seats);
                        seats.push(placed(None));
                    }
                }
            }
        }
        flush(&mut group, &mut seats);
        if run.to.contains(&Edge::Right) {
            seats.push(placed(None));
        }
        seats
    }

    /// The width that a `width` statement of `net` gives its segments on
    /// `layer`, by the lowering's own rule
    /// (`straight_runs::stated_width`), or `None`.
    pub(super) fn stated_width(&self, net: &str, layer: &str) -> Option<i64> {
        self.variant
            .statements
            .iter()
            .find_map(|statement| match &statement.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } if nets.iter().any(|n| n == net) => Some(Width {
                    nets: nets.clone(),
                    nm: *value,
                    layers: layers.clone().unwrap_or_default(),
                    ..Default::default()
                }),
                _ => None,
            })
            .and_then(|width| straight_runs::stated_width(&width, layer, self.metals))
    }

    /// The points of the symmetry statements that `t`'s join is at: on a
    /// wire's `track`, its set's; on a strap's line, its row's own, each
    /// half's that holds its contact where it names a whole row with halves,
    /// as the front end's points are.
    pub(super) fn points_of(&self, track: Option<Id>, t: &Taken) -> Vec<(Id, Of)> {
        if let Some(track) = track {
            return vec![(track, t.of)];
        }
        let variant = self.variant;
        let def = &variant.thing(t.of.band).def;
        let halves = match def {
            Def::Row(row) => row.pattern.right.is_some(),
            Def::Resistors(row) => row.pattern.right.is_some(),
            Def::CapacitorUnits(row) => row.pattern.right.is_some(),
            Def::Cells(row) => row.pattern.right.is_some(),
            _ => false,
        };
        if t.of.half.is_some() || !halves {
            return vec![(t.of.band, t.of)];
        }
        let (kinds, _) = super::kinds(def, &t.net, t.gate);
        let name = variant.thing(t.of.band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Vec::new();
        };
        [Half::Left, Half::Right]
            .into_iter()
            .filter(|&half| {
                self.placed
                    .select(row, kinds, &t.net, Some(half))
                    .iter()
                    .any(|c| c.name == t.contact.name)
            })
            .map(|half| {
                (
                    t.of.band,
                    Of {
                        band: t.of.band,
                        half: Some(half),
                    },
                )
            })
            .collect()
    }

    /// Of two rows' gate straps, `lower`'s and `upper`'s, that one wire
    /// takes, what each of their rows' regions drawn without a contact says,
    /// which stand the row's gates nearer than its contacts would, each with
    /// the `.` that keeps its contact (`rows::uncontacted::gates_moved`):
    /// none of two contacts, nor of rows that draw every region contacted.
    fn gates_moved(&self, lower: &Taken, upper: &Taken) -> Vec<String> {
        if !lower.gate {
            return Vec::new();
        }
        let mut found: Vec<String> = Vec::new();
        for t in [upper, lower] {
            let band = self.lines.band(t.band);
            let name = self.variant.thing(band).label.clone().unwrap_or_default();
            if let Some(words) = (self.placed.row(&name)).and_then(rows::uncontacted::gates_moved)
                && !found.contains(&words)
            {
                found.push(words);
            }
        }
        found
    }

    /// The node and the key of `stop`, the run's stop at place `at`, on
    /// the side `edge` of it: where it is a cell's rail pin that the run
    /// continues, the pin at that end of the rail, its source the rail's
    /// contact, made once (`ends`), named after the run, the contact and
    /// the end, as a rail's metal taken on beyond its ends starts at a pin
    /// at that end (`super::joins`); else its own node and key.
    fn continued_end(
        &mut self,
        run: &Run,
        taken: &[Taken],
        stop: &Stop,
        at: usize,
        edge: Edge,
        ends: &mut BTreeMap<(usize, Edge), String>,
    ) -> (String, String) {
        let Some(k) = stop.rail else {
            return (stop.node.clone(), stop.key.clone());
        };
        let t = &taken[k];
        let key = format!("{}.{edge}_end", t.contact.name);
        if let Some(pin) = ends.get(&(at, edge)) {
            return (pin.clone(), key);
        }
        let pin = format!("{}/{key}", run.name);
        let what = format!(
            "the pin at the {edge} end of one of {}, a cell's rail pin, which {} continues",
            t.set, run.words
        );
        // A name that another thing has is refused at both places, and the
        // pieces from it would name no node: refused with them.
        self.rail_pin(&pin, &t.contact.name, t.range, what);
        ends.insert((at, edge), pin.clone());
        (pin, key)
    }

    /// Makes `station`, where `column` stands on `t`'s pin on its own metal,
    /// a pin of the graph's on the contact ([`Expander::station_pin`]), and
    /// keeps it among the columns' stations on pins ([`Flush`]). Whether it
    /// made it.
    fn flush_station(&mut self, column: Id, station: &str, t: &Taken) -> bool {
        let layer = self.variant.column(column).layer.clone();
        let what = format!(
            "the pin of {} on one of {}, which it stands on on its own metal, {layer}",
            self.variant.name(column),
            t.set
        );
        if !self.station_pin(station, t.contact, t.range, what) {
            return false;
        }
        self.flush_stations
            .insert(station.to_string(), t.contact.name.clone());
        self.flush.push(Flush {
            column,
            station: station.to_string(),
            contact: t.contact.name.clone(),
            window: window(t.contact),
            set: t.set.clone(),
            upright: t.contact.kind.as_known() == Some(Kind::RAIL) && t.contact.upright,
        });
        true
    }

    /// The name of the station where `column` joins `line`.
    fn station_name(&mut self, column: Id, line: Id) -> Option<String> {
        self.stations.get(&(column, line)).map(|s| s.name.clone())
    }

    /// The landing of column `column`, through its via `via`, on `run`:
    /// between the nodes `on`, or, with none, a via of the run that the
    /// run's segments join. Its name.
    fn landing(
        &mut self,
        run: &Run,
        via: Id,
        column: Id,
        on: Option<(String, String)>,
    ) -> Option<String> {
        let station = self.station_name(column, run.line)?;
        let range = self.variant.thing(via).range;
        let column_layer = self.variant.column(column).layer.clone();
        // `resolve` refuses a landing that isn't above its run's layer.
        self.made.insert(station.clone());
        if !self.claim(&station, range) {
            return None;
        }
        let what = match &on {
            Some(_) => format!(
                "the landing of {} on {} among the sets in its brackets",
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
        let kind = node::Kind::Via(Box::new(Via {
            name: station.clone(),
            bottom: run.layer.clone(),
            top: column_layer,
            on: match on {
                Some((first, second)) => buffa::MessageField::some(Landing {
                    first,
                    second,
                    ..Default::default()
                }),
                None => buffa::MessageField::none(),
            },
            ..Default::default()
        }));
        self.node(kind, &station, range, what);
        Some(station)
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
        Some(Stop {
            node: via,
            key: rail_label,
            x: None,
            range,
            rail: None,
            lands: None,
            pin: false,
        })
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
}
