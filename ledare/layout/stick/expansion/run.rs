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
//! Two rows' joins that face each other, each the other's nearest across,
//! are joined as the construction catalogue offers (opposing.rs): no stop of
//! the run, their vias land on it between its nearest stops beyond the two,
//! or a free end of it, or of a wire of the two alone, the whole connection
//! is the construction's and the run makes nothing.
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
    Distance, Landing, NativeAccess, Segment, Via, Width, Within, native_access, node, segment,
};
use placed_rust_proto::ledare::rows::Contact;
use placed_rust_proto::ledare::rows::contact::Kind;
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Line, Of, Part as SetPart, PinFilter, Place, Point, Set, Side,
    StatementKind,
};

use super::brackets::{self, Stand, Written};
use super::opposing;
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
        pins: Option<PinFilter>,
        continues: bool,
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
    /// Of a mark where a pair's vias stand, no stop of the run's own, the
    /// pair's place and whether it is the mark of its left edge, which
    /// finds the run's nodes that its vias land between.
    mark: Option<(usize, bool)>,
}

/// A stepped via stack's via slots on a run: `low_via`, which joins
/// `bottom` to `mid`, and `high_via`, which joins `mid` to the run's metal.
#[derive(Clone)]
pub(super) struct SteppedSlots {
    pub low: String,
    pub high: String,
    pub bottom: String,
    pub mid: String,
}

/// What a run made: its stops' nodes left to right, a continued rail pin's
/// by the pin at its left end, or at its right end where it has none; its
/// pieces left to right, each with its left node and its right node,
/// whatever its direction; the nodes on its metal, its stops, its landings
/// and its continued rails' end pins; and of those, the pins of a row's
/// contacts on its own metal, each with its band, which a piece of it
/// lands on, on a pin's metal, as no via does.
#[derive(Clone)]
pub(super) struct Made {
    pub name: String,
    pub stops: Vec<String>,
    /// Text spans of every join that produced or shares each stop in `stops`.
    pub stop_ranges: Vec<Vec<Span>>,
    /// Piece-name keys of every join that produced or shares each stop in `stops`
    /// (`Contact.name` for contact and gate stops, or `<contact>.left_end`/`.right_end`
    /// for continued rails).
    pub stop_keys: Vec<Vec<String>>,
    pub pieces: Vec<(String, String, String)>,
    /// Its straight runs, left to right, each its pieces' indices, as the
    /// lowering finds them ([`straight`]).
    pub runs: Vec<Vec<usize>>,
    pub metal: BTreeSet<String>,
    /// The via slots of stepped via stacks on this run, each with the
    /// metals of its lower via, so authored horizontal or layer-specific
    /// orders include `low_via` on both its metals and unlayered `above`
    /// preserves track order via `high_via` without pinning `low_via`
    /// vertically against a crossing wire (`orders.rs`).
    pub stepped_vias: Vec<SteppedSlots>,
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
    /// True when the join explicitly requested `continues = True`.
    pub explicit_continues: bool,
    /// Designated strip for a checked continuable child site, if any.
    pub checked_strip: Option<Rect>,
    /// Source span of the join for diagnostics.
    pub range: Span,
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
                    pins,
                    continues,
                    range,
                } = part
                {
                    let key = *keys.entry((*of, net.as_str(), *gate)).or_insert(*range);
                    let found = self.take(
                        run.track,
                        of,
                        net,
                        *gate,
                        parts,
                        pins.as_ref(),
                        *continues,
                        *range,
                        (i, j),
                        by,
                    );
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
        // via is the other join's too, provided both joins agree on
        // `continues`. Conflicting `continues` requests and other duplicate
        // contacts across joins of one wire or strap are refused.
        let mut twice: Vec<(Taken<'a>, usize)> = Vec::new();
        let mut once: Vec<Taken<'a>> = Vec::new();
        for t in taken {
            let duplicate = once
                .iter()
                .enumerate()
                .find(|(_, u)| {
                    u.contact.name == t.contact.name
                        && group_of(u) == group_of(&t)
                        && u.of.band == t.of.band
                        && u.of.half.is_some()
                        && t.of.half.is_some()
                        && u.of.half != t.of.half
                })
                .map(|(u, _)| (u, true))
                .or_else(|| {
                    once.iter()
                        .position(|u| u.contact.name == t.contact.name)
                        .map(|u| (u, false))
                });
            if let Some((u, opposite_halves)) = duplicate {
                let earlier = &once[u];
                match super::classify_duplicate_contact(
                    &run.words,
                    t.contact,
                    earlier.range,
                    &earlier.set,
                    earlier.filtered,
                    earlier.contact.checked_site,
                    earlier.continues,
                    t.range,
                    &t.set,
                    t.filtered,
                    t.continues,
                    opposite_halves,
                ) {
                    super::DuplicateContact::DeduplicateAxis => {
                        twice.push((t, u));
                        continue;
                    }
                    super::DuplicateContact::ConflictingContinues { span, message }
                    | super::DuplicateContact::Overlapping { span, message } => {
                        self.fail(span, message);
                        continue;
                    }
                    super::DuplicateContact::KeepSeparate => {}
                }
            }
            once.push(t);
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
                // Resolve the complete contact set named by `over` (including
                // unfiltered default-site sets when bracketed joins use site
                // filters) so expansion checks exact membership and places the
                // spine over the requested contacts alone.
                let chosen = match over {
                    Some(over) => {
                        let Some(chosen) = self.contact_set(over, "the column") else {
                            continue;
                        };
                        Some(chosen)
                    }
                    None => None,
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
                    let distinct_pins: BTreeSet<(&str, &str)> = members
                        .iter()
                        .map(|&(k, _)| {
                            let c = taken[k].contact;
                            (c.device.as_str(), c.terminal.as_str())
                        })
                        .filter(|(d, t)| !d.is_empty() && !t.is_empty())
                        .collect();
                    let filterable = distinct_pins.len() > 1
                        && members.iter().all(|&(k, _)| {
                            !matches!(
                                &self.variant.thing(taken[k].band).def,
                                Def::Cells(c) if c.subcell.is_some()
                            )
                        });
                    let how = if filterable {
                        "by `only`/`without` or a part of its set"
                    } else {
                        "by a part of its set"
                    };
                    self.fail(
                        self.variant.thing(*via).range,
                        format!(
                            "{} is on {wire_layer}, the layer of {words}, so it stands on one of \
                             the pins in its brackets, on its metal, but they are {n} as placed: \
                             name the one that it stands on {how} in `over`",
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
                    .is_some_and(|over| !over.parts.is_empty() || over.pins.is_some())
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
        // Two rows' joins that face each other across the wire, of one kind
        // (a contact with a contact, a gate strap with a gate strap, never
        // one with the other) and in one group: aligned for one via over
        // both, they share it (below), but where a pair of them opens as a
        // site (`promoted`, below); else, each the other's nearest of its
        // row, on one layer below the wire's and in the same brackets with
        // a column (or neither in such brackets), the construction catalogue
        // joins them (opposing.rs), the lowering choosing how.
        if run.wire.is_some() {
            self.find_escaping_once();
        }
        let bracket_of = |t: &Taken| {
            let (bracket, parts) = &run.items[t.item];
            (*bracket && parts.iter().any(|p| matches!(p, Part::Column(_)))).then_some(t.item)
        };
        let in_brackets = |k: usize| {
            bracket_of(&taken[k]).is_some()
                || twice
                    .iter()
                    .any(|(t, u)| *u == k && bracket_of(t).is_some())
        };
        // The brackets-with-column item that `k` stands in (`Some(Some(i))`),
        // `Some(None)` where it stands in no such brackets, or `None` where a
        // second occurrence on the frame's axis (`twice`) puts it in two
        // different brackets (or in brackets once and outside once), so it
        // pairs with none.
        let bracket_slot = |k: usize| -> Option<Option<usize>> {
            let first = bracket_of(&taken[k]);
            let consistent = twice
                .iter()
                .filter(|(_, u)| *u == k)
                .all(|(t, _)| bracket_of(t) == first);
            consistent.then_some(first)
        };
        // A degenerate `Spine::Gap` whose two contacts stand at the same x
        // (for example one axis contact taken twice by `over`): keep its
        // join plain so no landing collapses onto a single junction.
        let zero_gap: BTreeSet<usize> = spines
            .iter()
            .filter_map(|s| match s {
                Spine::Gap(_, l, r)
                    if *l == *r || middle(taken[*l].contact) == middle(taken[*r].contact) =>
                {
                    Some(*l)
                }
                _ => None,
            })
            .collect();
        // A pair inside brackets with a column must not straddle a join of
        // the same group written outside those brackets: otherwise
        // `brackets::stand` could keep only one of the pair as eligible
        // (`first == last`), leaving a landing with a single junction end.
        // Precompute sorted outside x positions per bracket item so the check
        // is O(1) when a bracket has no outside joins in its group and
        // O(log K) otherwise.
        let mut bracket_outside: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
        for (item, (bracket, parts)) in run.items.iter().enumerate() {
            if !(*bracket && parts.iter().any(|p| matches!(p, Part::Column(_)))) {
                continue;
            }
            let Some(group) = taken
                .iter()
                .chain(twice.iter().map(|(t, _)| t))
                .find(|t| t.item == item)
                .map(group_of)
            else {
                continue;
            };
            let mut xs: Vec<i64> = taken
                .iter()
                .enumerate()
                .filter(|(_, t)| t.item != item && group_of(t) == group)
                .map(|(k, _)| middle(taken[k].contact))
                .chain(
                    twice
                        .iter()
                        .filter(|(t, _)| t.item != item && group_of(t) == group)
                        .map(|(_, u)| middle(taken[*u].contact)),
                )
                .collect();
            xs.sort_unstable();
            xs.dedup();
            if !xs.is_empty() {
                bracket_outside.insert(item, xs);
            }
        }
        let bracket_straddles = |lower_k: usize, upper_k: usize| -> bool {
            let Some(Some(item)) = bracket_slot(lower_k) else {
                return false;
            };
            let Some(outside) = bracket_outside.get(&item) else {
                return false;
            };
            let (a, b) = (
                middle(taken[lower_k].contact),
                middle(taken[upper_k].contact),
            );
            let (lo, hi) = (a.min(b), a.max(b));
            let idx = outside.partition_point(|&x| x < lo);
            outside.get(idx).is_some_and(|&x| x <= hi)
        };
        let below_wire = |t: &Taken| {
            self.metal(layer_of(t.contact))
                .is_some_and(|bottom| top.is_some_and(|top| top > bottom))
        };
        let facing = |lower: &Taken, upper: &Taken| {
            lower.side == Some(Side::Up)
                && upper.side == Some(Side::Down)
                && (lower.sd || lower.gate)
                && upper.sd == lower.sd
                && upper.gate == lower.gate
                && upper.band != lower.band
                && group_of(upper) == group_of(lower)
        };
        // The joins of two that stand aligned, which are no candidates but
        // where a pair of them opens (below); and of each, the joins of the
        // other row that it stands aligned with.
        let mut aligned: BTreeSet<usize> = BTreeSet::new();
        let mut partners: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, lower) in taken.iter().enumerate() {
            for (u, upper) in taken.iter().enumerate() {
                if facing(lower, upper) && opposing::aligned(self.pdk, lower.contact, upper.contact)
                {
                    aligned.insert(k);
                    aligned.insert(u);
                    partners.entry(k).or_default().push(u);
                    partners.entry(u).or_default().push(k);
                }
            }
        }
        // A group that holds a terminal on the wire's own metal (which enters
        // the run as a `Pin` stop, not a via, junction or boundary): `Via.on`
        // cannot name a `Pin` endpoint (`proofs.rs`), so pairs in such a group
        // keep ordinary vias rather than landing via a construction site.
        let pin_groups: BTreeSet<Option<usize>> = taken
            .iter()
            .enumerate()
            .filter(|&(k, t)| {
                if t.side.is_some() || t.foot.is_some() {
                    return false;
                }
                let bottom = self.metal(layer_of(t.contact));
                match rises.get(&k) {
                    None => top.is_some() && top == bottom,
                    Some(&via) => {
                        let column = self.variant.via(via).column;
                        bottom.is_some() && self.metal(&self.variant.column(column).layer) == bottom
                    }
                }
            })
            .map(|(_, t)| group_of(t))
            .collect();
        // A wire of the two joins `k` and `u` alone, with no column, end,
        // edge, pin or width, no statement that names their vias and no
        // order that holds its run (`Expander::run_ordered`): the whole
        // connection is the construction's, and the run makes nothing.
        let alone_of = |k: usize, u: usize| match run.wire {
            Some(wire) => {
                taken.len() == 2
                    && twice.is_empty()
                    && run.to.is_empty()
                    && self.variant.wire(wire).pin.is_none()
                    && !self.variant.is_interface_exported(wire)
                    && self.stated_width(&run.net, &wire_layer).is_none()
                    && run
                        .items
                        .iter()
                        .all(|(_, parts)| parts.iter().all(|p| matches!(p, Part::Set { .. })))
                    && ![k, u].iter().any(|&j| self.names_via(wire, taken[j].range))
                    && !self.run_ordered(wire)
            }
            None => false,
        };
        // Of two joins that stand aligned, each with the other alone, that
        // could pair as any two do, the construction's name and whether it
        // opens as a site rather than sharing one plain via
        // (decisions/routing.md, "Two rows' contacts, or two rows' gate
        // straps, that face each other on one wire are joined as the
        // construction catalogue offers, ..."): where a pass opens it for
        // its symmetry's sake (`opposing::Aligned`), unless one keeps it
        // plain; where the statements ask its two vias two ways
        // (`Expander::asks_apart`); or where another net's escape crowds
        // the via (`Expander::crowded`) and the windows differ across, so
        // that a via each, or one reached, may stand outside where they
        // overlap, or the wire is the two alone, whose direct construction
        // may join them on their own metal with no via. Uncrowded aligned
        // pairs of one window keep one plain via, which their site's
        // `aligned` would draw as well.
        let mut promoted: Vec<(usize, usize)> = Vec::new();
        let mut plain: Vec<(String, Option<String>)> = Vec::new();
        if let Some(wire) = run.wire {
            let ranges_of = |j: usize| -> Vec<Span> {
                std::iter::once(taken[j].range)
                    .chain(
                        twice
                            .iter()
                            .filter(|(_, idx)| *idx == j)
                            .map(|(t, _)| t.range),
                    )
                    .collect()
            };
            for (&k, us) in &partners {
                let &[u] = us.as_slice() else { continue };
                let lower = &taken[k];
                let upper = &taken[u];
                if lower.side != Some(Side::Up) || partners.get(&u).is_none_or(|ks| ks.len() != 1) {
                    continue;
                }
                let via = format!("{name}/{}.via", upper.contact.name);
                let site = format!("{name}/{}-{}", upper.contact.name, lower.contact.name);
                let eligible = [k, u]
                    .iter()
                    .all(|&j| !in_brackets(j) && !rises.contains_key(&j))
                    && !pin_groups.contains(&group_of(lower))
                    && below_wire(lower)
                    && layer_of(upper.contact) == layer_of(lower.contact)
                    && !self.aligned.demote.contains(&site);
                if !eligible {
                    plain.push((via, None));
                    continue;
                }
                let (w, v) = (window(lower.contact), window(upper.contact));
                let (lower_ranges, upper_ranges) = (ranges_of(k), ranges_of(u));
                let opens = self.aligned.promote.contains(&site)
                    || self.asks_apart(
                        wire,
                        &lower_ranges,
                        &upper_ranges,
                        &run.net,
                        layer_of(lower.contact),
                        &wire_layer,
                    )
                    || (self.crowded(lower, upper)
                        && ((w.x0, w.x1) != (v.x0, v.x1) || alone_of(k, u)));
                if opens {
                    promoted.push((k, u));
                } else {
                    plain.push((via, Some(site)));
                }
            }
            // A many-to-one aligned upper join's via, which no pair opens.
            for (&u, ks) in &partners {
                if taken[u].side == Some(Side::Down) && ks.len() != 1 {
                    let via = format!("{name}/{}.via", taken[u].contact.name);
                    plain.push((via, None));
                }
            }
        }
        // Two rows of capacitor units' feet that face each other across the
        // wire, the upper row's legs leaving down and the lower one's up, on
        // one metal and in one group (decisions/routing.md, "Two rows of
        // capacitor units' feet that face each other on one wire are joined
        // as the construction catalogue offers, ..."): two feet in the same
        // brackets with a column (or neither in such brackets), under no
        // column, below the wire's layer and in no group that holds a terminal
        // on the wire's own metal may pair. Two whose windows overlap, each
        // with the other alone, share one plain via, the first written's
        // (feet.rs), but where neither is in brackets with a column and their
        // windows differ across, so that the one via may not fit where they
        // overlap, where their statements ask their vias two ways, or where a
        // pass opens them for their symmetry's sake, when they pair as any
        // two do; else, each the other's nearest across, they pair within the
        // family's envelope, a site of `facing_feet_on_track`, and beyond it
        // each keeps a via of its own, a stop of the run, as it did before
        // the catalogue.
        let facing_feet = |lower: &Taken, upper: &Taken| {
            lower.foot == Some(Side::Up)
                && upper.foot == Some(Side::Down)
                && upper.band != lower.band
                && group_of(upper) == group_of(lower)
                && layer_of(upper.contact) == layer_of(lower.contact)
        };
        let overlapping = |a: &Taken, b: &Taken| {
            let (w, v) = (window(a.contact), window(b.contact));
            w.x0 < v.x1 && v.x0 < w.x1
        };
        let foot_can_pair = |k: usize| {
            run.track.is_some()
                && bracket_slot(k).is_some()
                && !rises.contains_key(&k)
                && !zero_gap.contains(&k)
                && below_wire(&taken[k])
                && !pin_groups.contains(&group_of(&taken[k]))
        };
        let foot_free = |k: usize| foot_can_pair(k) && !in_brackets(k);
        let mut feet_partners: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if run.wire.is_some() {
            for (k, lower) in taken.iter().enumerate() {
                for (u, upper) in taken.iter().enumerate() {
                    if facing_feet(lower, upper) && overlapping(lower, upper) {
                        feet_partners.entry(k).or_default().push(u);
                        feet_partners.entry(u).or_default().push(k);
                    }
                }
            }
        }
        let mut promoted_feet: Vec<(usize, usize)> = Vec::new();
        if let Some(wire) = run.wire {
            for (&k, us) in &feet_partners {
                let &[u] = us.as_slice() else { continue };
                if taken[k].foot != Some(Side::Up)
                    || feet_partners.get(&u).is_none_or(|ks| ks.len() != 1)
                {
                    continue;
                }
                let (lower, upper) = (&taken[k], &taken[u]);
                // The via that the two share, the first written's.
                let first = &taken[k.min(u)];
                let via = format!("{name}/{}.via", first.contact.name);
                let site = format!("{name}/{}-{}", upper.contact.name, lower.contact.name);
                if !(foot_free(k) && foot_free(u)) || self.aligned.demote.contains(&site) {
                    plain.push((via, None));
                    continue;
                }
                let ranges_of = |j: usize| -> Vec<Span> {
                    std::iter::once(taken[j].range)
                        .chain(
                            twice
                                .iter()
                                .filter(|(_, idx)| *idx == j)
                                .map(|(t, _)| t.range),
                        )
                        .collect()
                };
                let (w, v) = (window(lower.contact), window(upper.contact));
                let opens = self.aligned.promote.contains(&site)
                    || (w.x0, w.x1) != (v.x0, v.x1)
                    || self.asks_apart(
                        wire,
                        &ranges_of(k),
                        &ranges_of(u),
                        &run.net,
                        layer_of(lower.contact),
                        &wire_layer,
                    );
                if opens {
                    promoted_feet.push((k, u));
                } else {
                    plain.push((via, Some(site)));
                }
            }
        }
        let mut candidates: Vec<(usize, usize, i64)> = Vec::new();
        if run.wire.is_some() {
            let free = |k: usize| {
                bracket_slot(k).is_some()
                    && !rises.contains_key(&k)
                    && !zero_gap.contains(&k)
                    && !aligned.contains(&k)
                    && !pin_groups.contains(&group_of(&taken[k]))
            };
            // An opened aligned pair is a candidate of its two joins alone,
            // so that each is the other's nearest.
            for &(k, u) in &promoted {
                let apart = (middle(taken[u].contact) - middle(taken[k].contact)).abs();
                candidates.push((k, u, apart));
            }
            for (k, lower) in taken.iter().enumerate() {
                if !free(k) || !below_wire(lower) {
                    continue;
                }
                for (u, upper) in taken.iter().enumerate() {
                    if !free(u)
                        || !facing(lower, upper)
                        || bracket_slot(k) != bracket_slot(u)
                        || layer_of(upper.contact) != layer_of(lower.contact)
                    {
                        continue;
                    }
                    let apart = (middle(upper.contact) - middle(lower.contact)).abs();
                    if in_brackets(k) && (apart == 0 || bracket_straddles(k, u)) {
                        continue;
                    }
                    candidates.push((k, u, apart));
                }
            }
            // Feet: an opened aligned pair of its two alone, and two that
            // face each other apart, each free and of no aligned pair.
            for &(k, u) in &promoted_feet {
                let apart = (middle(taken[u].contact) - middle(taken[k].contact)).abs();
                candidates.push((k, u, apart));
            }
            let lone = |k: usize| foot_can_pair(k) && !feet_partners.contains_key(&k);
            for (k, lower) in taken.iter().enumerate() {
                if !lone(k) {
                    continue;
                }
                for (u, upper) in taken.iter().enumerate() {
                    if lone(u) && facing_feet(lower, upper) && bracket_slot(k) == bracket_slot(u) {
                        let apart = (middle(upper.contact) - middle(lower.contact)).abs();
                        if in_brackets(k) && (apart == 0 || bracket_straddles(k, u)) {
                            continue;
                        }
                        candidates.push((k, u, apart));
                    }
                }
            }
        }
        let mut pairs = opposing::nearest(&candidates);
        // Two feet that pair stand within the feet's family's envelope, its
        // pitch the plates' metal's; beyond it each keeps its own via.
        // Likewise two contacts or gate straps in brackets with a column:
        // beyond `opposing_joins_on_track`'s envelope, each keeps its own
        // plain via as a stop of the run, so distant bracketed joins need
        // neither anchor junctions nor fallback sites.
        let feet_family = constructions::family(constructions::FEET_ON_TRACK);
        let on_track_family = constructions::family(constructions::ON_TRACK);
        pairs.retain(|&(k, u)| {
            if taken[k].foot.is_some() {
                promoted_feet.contains(&(k, u))
                    || feet_family.as_ref().is_ok_and(|f| {
                        let apart = middle(taken[u].contact) - middle(taken[k].contact);
                        constructions::opens(f, self.pitch(layer_of(taken[k].contact)), apart)
                    })
            } else if in_brackets(k) {
                on_track_family.as_ref().is_ok_and(|f| {
                    let apart = middle(taken[u].contact) - middle(taken[k].contact);
                    constructions::opens(f, self.pitch(layer_of(taken[k].contact)), apart)
                })
            } else {
                true
            }
        });
        let joins: Vec<(usize, usize)> = (pairs.iter().copied())
            .filter(|&(k, _)| taken[k].foot.is_none())
            .collect();
        let alone = match joins.as_slice() {
            [(k, u)] => alone_of(*k, *u),
            _ => false,
        };
        self.aligned_plain.extend(plain);
        // Each pair's family: the feet's, else of a wire of the two alone
        // the direct one, else the on-track one.
        let families: Vec<&'static str> = pairs
            .iter()
            .map(|&(k, _)| {
                if taken[k].foot.is_some() {
                    constructions::FEET_ON_TRACK
                } else if alone {
                    constructions::DIRECT
                } else {
                    constructions::ON_TRACK
                }
            })
            .collect();
        // Each paired join, with its pair's place among `pairs` and whether
        // it is the upper one.
        let mut sited: BTreeMap<usize, (usize, bool)> = BTreeMap::new();
        // Of each pair, its construction's name, or `None` where it is
        // refused.
        let mut site_names: Vec<Option<String>> = Vec::new();
        for (p, &(k, u)) in pairs.iter().enumerate() {
            let site = format!("{name}/{}-{}", taken[u].contact.name, taken[k].contact.name);
            let claimed = self.claim(&site, taken[u].range)
                && (families[p] == constructions::DIRECT
                    || (self.claim(
                        &constructions::slot_name(&site, "upper_via"),
                        taken[u].range,
                    ) && self.claim(
                        &constructions::slot_name(&site, "lower_via"),
                        taken[k].range,
                    )));
            site_names.push(claimed.then_some(site));
            sited.insert(u, (p, true));
            sited.insert(k, (p, false));
        }
        // A paired join's via: its construction's slot, which the statements
        // and the symmetry statements name; none of a wire of the two alone.
        let slot_of = |k: usize| -> Option<String> {
            let &(p, upper) = sited.get(&k)?;
            let site = site_names[p].as_ref()?;
            (families[p] != constructions::DIRECT).then(|| {
                constructions::slot_name(site, if upper { "upper_via" } else { "lower_via" })
            })
        };
        // Each join that escapes from its row to a track two metals or more
        // above its contact's metal, of no pair and taken once by the run,
        // that opens as a stepped via stack (stepped.rs): where another net's
        // wire on the contact's metal crosses its escape, or a pass opens it
        // for its symmetry's sake, but where one keeps it plain; its index
        // and its construction's name. One that could open but doesn't keeps
        // its plain via, whose name maps to its construction's.
        let mut stacks: Vec<(usize, String)> = Vec::new();
        let has_fixed_stop = !run.to.is_empty()
            || run
                .items
                .iter()
                .flat_map(|(_, ps)| ps)
                .any(|p| matches!(p, Part::Column(_) | Part::End(_) | Part::Rail(..)));
        if let (Some(_), Some(track)) = (run.wire, run.track) {
            for (k, t) in taken.iter().enumerate() {
                let layer = layer_of(t.contact);
                let has_run_span = has_fixed_stop
                    || taken
                        .iter()
                        .enumerate()
                        .any(|(j, other)| j != k && middle(other.contact) != middle(t.contact));
                let eligible = has_run_span
                    && t.side.is_some()
                    && t.foot.is_none()
                    && !sited.contains_key(&k)
                    && !aligned.contains(&k)
                    && !in_brackets(k)
                    && !rises.contains_key(&k)
                    && !pin_groups.contains(&group_of(t))
                    && !twice.iter().any(|(_, u)| *u == k)
                    && self.stack_mid(layer, &wire_layer).is_some()
                    && !self.facts.resistance_critical.contains(&t.net)
                    && (t.gate || !self.excepted(t));
                if !eligible {
                    continue;
                }
                let site = super::stepped::site_name(name, &t.contact.name);
                let opens = !self.aligned.demote.contains(&site)
                    && (self.aligned.promote.contains(&site)
                        || self.stack_crowded(t.band, track, &run.net, layer));
                if !opens {
                    let via = format!("{name}/{}.via", t.contact.name);
                    self.stepped_plain.insert(via, Some(site));
                    continue;
                }
                if self.claim(&site, t.range)
                    && self.claim(&constructions::slot_name(&site, "low_via"), t.range)
                    && self.claim(&constructions::slot_name(&site, "high_via"), t.range)
                {
                    stacks.push((k, site));
                }
            }
        }
        let stack_of = |k: usize| stacks.iter().position(|(j, _)| *j == k);
        // Each of the row below that faces one of the row above aligned for
        // one via over both shares the upper one's (`opposing::aligned`):
        // several of the row below may share one of the row above's.
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, lower) in taken.iter().enumerate() {
            if sited.contains_key(&k) {
                continue;
            }
            let found = taken.iter().enumerate().position(|(u, upper)| {
                facing(lower, upper)
                    && !sited.contains_key(&u)
                    && opposing::aligned(self.pdk, lower.contact, upper.contact)
            });
            if let Some(u) = found {
                shared.insert(k, u);
            }
        }
        // A column that rises from a contact that shares the via of the one
        // facing it rises from that via, the upper contact's.
        let rises: BTreeMap<usize, Id> = rises
            .into_iter()
            .map(|(k, via)| (shared.get(&k).copied().unwrap_or(k), via))
            .collect();
        let also: BTreeMap<usize, Vec<Id>> = also
            .into_iter()
            .map(|(k, vias)| (shared.get(&k).copied().unwrap_or(k), vias))
            .collect();
        let parted: BTreeSet<usize> = parted
            .into_iter()
            .map(|k| shared.get(&k).copied().unwrap_or(k))
            .collect();
        // Each contact's stop, and the via that it shares or its
        // construction's.
        let mut stop_of: Vec<Option<Stop>> = vec![None; taken.len()];
        let mut refused: BTreeSet<u32> = BTreeSet::new();
        let mut vias: Vec<Option<String>> = vec![None; taken.len()];
        // Additional `(contact_key, join_span)` contributors that share a stop's
        // node (aligned opposite-row vias, shared capacitor-foot vias, duplicate
        // axis-contact joins, and strap rail-landing join spans).
        let mut shared_contributors: BTreeMap<String, (Vec<String>, Vec<Span>)> = BTreeMap::new();
        // Each contact that shares the via of one facing it comes after it.
        let order: Vec<usize> = (0..taken.len())
            .filter(|k| !shared.contains_key(k))
            .chain(shared.keys().copied())
            .collect();
        for k in order {
            let t = &taken[k];
            let contact = &t.contact.name;
            let base = format!("{name}/{contact}");
            let layer = layer_of(t.contact).to_string();
            let x = Some(middle(t.contact));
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
            // Continuation handling: explicit `continues = True` validates
            // against checked `continuable` offers (or legacy rail pins);
            // checked sites never auto-continue without `continues = True`,
            // while unmigrated legacy horizontal rail pins preserve existing
            // automatic continuation until retirement.
            let same_layer = top.is_some() && top == self.metal(&layer);
            let checked_offer = super::checked_continuable_strip(t.contact);
            let legacy_rail =
                !t.contact.checked_site && t.contact.kind.as_known() == Some(Kind::RAIL);
            let continued = if t.continues {
                let offer_upright = if t.contact.checked_site {
                    match checked_offer {
                        Some((_, upright)) => upright,
                        None => {
                            refused.insert(t.range.start);
                            stop_of[k] = None;
                            self.fail(
                                t.range,
                                format!(
                                    "{} requests `continues = True` on {}, which does not offer a \
                                     `continuable` strip",
                                    t.set, contact
                                ),
                            );
                            continue;
                        }
                    }
                } else if legacy_rail {
                    t.contact.upright
                } else {
                    refused.insert(t.range.start);
                    stop_of[k] = None;
                    self.fail(
                        t.range,
                        format!(
                            "{} requests `continues = True` on {}, which is not a continuable \
                             rail pin",
                            t.set, contact
                        ),
                    );
                    continue;
                };
                if t.side.is_some() || !same_layer {
                    refused.insert(t.range.start);
                    stop_of[k] = None;
                    self.fail(
                        t.range,
                        format!(
                            "{} requests `continues = True` on {} (layer {layer}), which does not \
                             match {words}'s layer {wire_layer}",
                            t.set, contact
                        ),
                    );
                    continue;
                }
                if offer_upright {
                    if !flush {
                        refused.insert(t.range.start);
                        stop_of[k] = None;
                        self.fail(
                            t.range,
                            if rise.is_some() {
                                format!(
                                    "{} requests `continues = True` on {}, which offers a \
                                     vertical continuation on {layer}, but the rising column is \
                                     not on {layer}",
                                    t.set, contact
                                )
                            } else {
                                format!(
                                    "{} requests `continues = True` on {}, which offers a \
                                     vertical continuation on {layer}, not a horizontal one on \
                                     {words}: use a flush column on {layer} in brackets with it \
                                     or a vertical strap between rows",
                                    t.set, contact
                                )
                            },
                        );
                        continue;
                    }
                    false
                } else {
                    if rise.is_some() {
                        refused.insert(t.range.start);
                        stop_of[k] = None;
                        self.fail(
                            t.range,
                            format!(
                                "{} requests `continues = True` on {}, which offers a horizontal \
                                 continuation on {layer}, so a column cannot rise directly from \
                                 the pin: continue it horizontally on {words} and join the column \
                                 at another stop",
                                t.set, contact
                            ),
                        );
                        continue;
                    }
                    true
                }
            } else {
                t.side.is_none()
                    && legacy_rail
                    && !t.contact.upright
                    && rise.is_none()
                    && same_layer
            };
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
                if let Some(&u) = shared.get(&k) {
                    vias[k] = vias[u].clone();
                    stop_of[k] = None;
                    // The via that it shares is its join's too, which the
                    // join's `cuts` names.
                    if let Some(via) = &vias[u] {
                        self.join_vias.entry(t.range).or_default().push(via.clone());
                        let entry = shared_contributors.entry(via.clone()).or_default();
                        entry.0.push(t.contact.name.clone());
                        entry.1.push(t.range);
                    }
                    continue;
                }
                // A stepped via stack's join lands on its upper via, its
                // construction's, which the join's `cuts` names with its
                // lower one.
                if let Some(s) = stack_of(k) {
                    let site = &stacks[s].1;
                    let (low, high) = (
                        constructions::slot_name(site, "low_via"),
                        constructions::slot_name(site, "high_via"),
                    );
                    stop_of[k] = None;
                    self.vias.insert(low.clone());
                    self.vias.insert(high.clone());
                    self.join_vias
                        .entry(t.range)
                        .or_default()
                        .extend([low, high.clone()]);
                    vias[k] = Some(high);
                    continue;
                }
                // A paired join's via is its construction's, whatever the
                // lowering chooses: its slot, which the join's `cuts` names.
                if sited.contains_key(&k) {
                    stop_of[k] = None;
                    vias[k] = slot_of(k);
                    if let Some(slot) = &vias[k] {
                        self.vias.insert(slot.clone());
                        self.join_vias
                            .entry(t.range)
                            .or_default()
                            .push(slot.clone());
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
                    (None, None) => format!("the via of {words} over one of {}", t.set),
                };
                let kind = self.via(&via, &layer, &via_top, None);
                let pin = self.origin_pin(t);
                self.node_on_pin(kind, &via, t.range, what, pin);
                stop_of[k] = Some(Stop {
                    node: via.clone(),
                    key: contact.clone(),
                    x,
                    range: t.range,
                    rail: None,
                    lands: None,
                    pin: false,
                    mark: None,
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
                    // A paired foot's via is its construction's, whatever
                    // the lowering chooses: its slot, which an order holds
                    // beyond the row's bound and the join's `cuts` names.
                    if sited.contains_key(&k) {
                        stop_of[k] = None;
                        vias[k] = slot_of(k);
                        if let Some(slot) = &vias[k] {
                            self.foot_sited(run, t, slot, legs, group_of(t));
                            self.vias.insert(slot.clone());
                            self.join_vias
                                .entry(t.range)
                                .or_default()
                                .push(slot.clone());
                        }
                        continue;
                    }
                    let via = match self.foot(run, t, &base, legs, group_of(t)) {
                        None => {
                            refused.insert(t.range.start);
                            stop_of[k] = None;
                            continue;
                        }
                        // An aligned foot of another row's via, which is no
                        // stop of its own, as a shared contact's isn't.
                        Some(super::feet::FootVia::Shared(via)) => {
                            let entry = shared_contributors.entry(via.clone()).or_default();
                            entry.0.push(t.contact.name.clone());
                            entry.1.push(t.range);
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
                        mark: None,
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
                        mark: None,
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
                        mark: None,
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
                let pin = self.origin_pin(t);
                self.node_on_pin(kind, &via, t.range, what, pin);
                stop_of[k] = Some(Stop {
                    node: via,
                    key: contact.clone(),
                    x,
                    range: t.range,
                    rail: None,
                    lands: (top == bottom).then_some(t.band),
                    pin: false,
                    mark: None,
                });
            }
        }
        // A contact's node on the run: its stop, or its via, a paired join's
        // its construction's slot.
        let node_of = |k: usize| -> Option<String> {
            stop_of[k]
                .as_ref()
                .map(|s| s.node.clone())
                .or_else(|| vias[k].clone())
        };
        for (t, u) in &twice {
            if let Some(node) = node_of(*u) {
                let entry = shared_contributors.entry(node).or_default();
                entry.0.push(t.contact.name.clone());
                entry.1.push(t.range);
            }
        }
        // What a join makes of each contact of its set, a point of the
        // symmetry statements: its via, or none where its node is its pin on
        // its own metal, which the rows place. A wire's join is a point of
        // its track; a strap's, which takes no track, is its row's own, and
        // where it names a whole row with halves, each half's.
        let points = taken
            .iter()
            .enumerate()
            .chain(twice.iter().map(|(t, u)| (*u, t)));
        // Which of a pair's joins a contact's is, which a symmetry
        // statement's images make an orbit of (`super::opposing`).
        let site_end = |k: usize| -> Option<super::opposing::SiteEnd> {
            if let Some(s) = stack_of(k) {
                return Some(super::opposing::SiteEnd {
                    site: stacks[s].1.clone(),
                    upper: taken[k].side == Some(Side::Down),
                });
            }
            let &(p, upper) = sited.get(&k)?;
            Some(super::opposing::SiteEnd {
                site: site_names[p].clone()?,
                upper,
            })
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
                landed.site = site_end(k);
                self.made_point(point, landed, t.key, t.filtered);
            }
        }
        // A column in brackets against the stops of its group written before
        // and after its brackets, each with a node (brackets.rs). Each
        // written occurrence counts, with the stop that it takes: what the
        // run takes, then each second occurrence of a contact on the frame's
        // axis (`twice`), whose stop is the first's.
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
                        let mut stops: Vec<Stop> = (0..taken.len())
                            .filter(|&k| taken[k].item == i && taken[k].part == j)
                            .filter_map(|k| stop_of[k].clone())
                            .collect();
                        // Of each stepped via stack of this join, the marks
                        // of its upper via's place, after the pairs'.
                        for (s, &(k, _)) in stacks.iter().enumerate() {
                            let t = &taken[k];
                            if t.item != i || t.part != j {
                                continue;
                            }
                            for left in [true, false] {
                                stops.push(Stop {
                                    node: String::new(),
                                    key: String::new(),
                                    x: Some(middle(t.contact)),
                                    range: t.range,
                                    rail: None,
                                    lands: None,
                                    pin: false,
                                    mark: Some((pairs.len() + s, left)),
                                });
                            }
                        }
                        // Of each pair on a track whose upper join this is,
                        // the marks of its vias' left and right edges.
                        for (p, &(lower, upper)) in pairs.iter().enumerate() {
                            let t = &taken[upper];
                            if families[p] == constructions::DIRECT
                                || site_names[p].is_none()
                                || t.item != i
                                || t.part != j
                            {
                                continue;
                            }
                            let (a, b) = (middle(t.contact), middle(taken[lower].contact));
                            for (left, x) in [(true, a.min(b)), (false, a.max(b))] {
                                stops.push(Stop {
                                    node: String::new(),
                                    key: String::new(),
                                    x: Some(x),
                                    range: t.range,
                                    rail: None,
                                    lands: None,
                                    pin: false,
                                    mark: Some((p, left)),
                                });
                            }
                        }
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
                                    mark: None,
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
                            mark: None,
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
                            self.made_point(
                                point,
                                super::symmetry::nowhere(end.clone()),
                                *range,
                                false,
                            );
                        }
                        slots.push(Slot::Fixed(Stop {
                            node: end,
                            key: side.to_string(),
                            x: None,
                            range: *range,
                            rail: None,
                            lands: None,
                            pin: false,
                            mark: None,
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
                        shared_contributors
                            .entry(stop.node.clone())
                            .or_default()
                            .1
                            .push(*join);
                        let point = Point {
                            line: Line::Line(*rail),
                            place: Place::RailEnd(*rail, half),
                        };
                        self.made_point(
                            point,
                            super::symmetry::nowhere(stop.node.clone()),
                            run.range,
                            false,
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
                mark: None,
            };
            match edge {
                Edge::Left => stops.insert(0, stop),
                _ => stops.push(stop),
            }
        }
        // Each pair's vias land on the run between its nearest stops beyond
        // the two, its marks' neighbours, or an end of the run where it has
        // none on a side, made once for every pair that needs it: a junction
        // on the wire's metal, held at the place across of the outermost of
        // those pairs' joins by a distance of 0 to its pin, so that the run
        // spans what the wire lists, whichever construction the lowering
        // takes, and from which the lowering may draw the run on as far as
        // its least area needs (`Segment.start_overhang`, `end_overhang`).
        let real = |i: usize, step: isize| -> Option<usize> {
            let mut at = i as isize + step;
            while at >= 0 && (at as usize) < stops.len() {
                if stops[at as usize].mark.is_none() {
                    return Some(at as usize);
                }
                at += step;
            }
            None
        };
        let marked: Vec<(usize, bool, usize)> = (0..stops.len())
            .filter_map(|i| stops[i].mark.map(|(p, left)| (p, left, i)))
            .collect();
        let mut beside: BTreeMap<usize, (Option<String>, Option<String>)> = BTreeMap::new();
        let mut free: [bool; 2] = [false; 2];
        // Of each end, the outermost join of the pairs whose vias land at
        // it, by its index among what the run takes.
        let mut outermost: [Option<usize>; 2] = [None; 2];
        for &(p, left, i) in &marked {
            let neighbour = if left { real(i, -1) } else { real(i, 1) };
            let node = neighbour.map(|j| stops[j].node.clone());
            if node.is_none() {
                let side = usize::from(!left);
                let joins = match pairs.get(p) {
                    Some(&(lower, upper)) => vec![lower, upper],
                    None => vec![stacks[p - pairs.len()].0],
                };
                for k in joins {
                    let x = middle(taken[k].contact);
                    let beyond = outermost[side].is_none_or(|o| {
                        let at = middle(taken[o].contact);
                        if left { x < at } else { x > at }
                    });
                    if beyond {
                        outermost[side] = Some(k);
                    }
                }
            }
            free[usize::from(!left)] |= node.is_none();
            let entry = beside.entry(p).or_default();
            if left {
                entry.0 = node;
            } else {
                entry.1 = node;
            }
        }
        // The free ends made, the left one and the right one, past which the
        // run may stand.
        let mut overhang: [Option<String>; 2] = [None, None];
        let mut free_end: [Option<(usize, String)>; 2] = [None, None];
        for (k, side) in [(0, "left"), (1, "right")] {
            if !free[k] {
                continue;
            }
            let end = format!("{name}.{side}");
            if !self.claim(&end, run.range) {
                continue;
            }
            let kind = node_junction(&end, &wire_layer);
            self.node(
                kind,
                &end,
                run.range,
                format!(
                    "the {side} end of {words}, which its pairs' vias land within, held at the \
                     outermost of their joins"
                ),
            );
            if let Some(o) = outermost[k] {
                let pin = taken[o].contact.name.clone();
                let distance = format!("{end}/{pin}");
                if self.claim(&distance, taken[o].range) {
                    self.graph.distances.push(Distance {
                        name: distance.clone(),
                        first: end.clone(),
                        second: pin,
                        most: 0,
                        ..Default::default()
                    });
                    let what = format!(
                        "the distance that holds the {side} end of {words} at one of {}, the \
                         outermost of the joins whose vias land at it",
                        taken[o].set
                    );
                    self.distances.push(origin(&distance, taken[o].range, what));
                }
            }
            let stop = Stop {
                node: end.clone(),
                key: side.to_string(),
                x: None,
                range: run.range,
                rail: None,
                lands: None,
                pin: false,
                mark: None,
            };
            if let Some(o) = outermost[k] {
                overhang[k] = Some(end.clone());
                free_end[k] = Some((o, end.clone()));
            }
            if k == 0 {
                stops.insert(0, stop);
            } else {
                stops.push(stop);
            }
            for entry in beside.values_mut() {
                let at = if k == 0 { &mut entry.0 } else { &mut entry.1 };
                at.get_or_insert_with(|| end.clone());
            }
        }
        // A column in brackets with a paired join lands between base nodes of
        // the straight run (never a site's via slot, which `sites.rs` forbids
        // in base `Via.on`). Reuse a free end or an existing stop in the same
        // group at the same x, or insert an interior anchor junction at the
        // join's mark held at the join's pin by a distance of 0.
        let mut anchors: BTreeMap<usize, String> = BTreeMap::new();
        for &(_, first, last) in &landings {
            for k in [first, last] {
                if !sited.contains_key(&k) || anchors.contains_key(&k) {
                    continue;
                }
                let &(p, upper) = &sited[&k];
                let (lower_k, upper_k) = pairs[p];
                let other = if upper { lower_k } else { upper_k };
                let x = middle(taken[k].contact);
                let is_left = x < middle(taken[other].contact);
                let Some(mark_idx) = stops.iter().position(|s| s.mark == Some((p, is_left))) else {
                    continue;
                };
                if let Some((o, ref end)) = free_end[0]
                    && middle(taken[o].contact) == x
                    && stops[1..mark_idx].iter().all(|s| s.mark.is_some())
                {
                    anchors.insert(k, end.clone());
                    continue;
                }
                if let Some((o, ref end)) = free_end[1]
                    && middle(taken[o].contact) == x
                    && stops[mark_idx + 1..stops.len() - 1]
                        .iter()
                        .all(|s| s.mark.is_some())
                {
                    anchors.insert(k, end.clone());
                    continue;
                }
                let group_lo = (0..mark_idx)
                    .rev()
                    .take_while(|&j| stops[j].x.is_some())
                    .last()
                    .unwrap_or(mark_idx);
                let group_hi = (mark_idx + 1..stops.len())
                    .take_while(|&j| stops[j].x.is_some())
                    .last()
                    .unwrap_or(mark_idx);
                if let Some(existing) = stops[group_lo..=group_hi]
                    .iter()
                    .find(|s| s.mark.is_none() && s.x == Some(x))
                {
                    anchors.insert(k, existing.node.clone());
                    continue;
                }
                let contact = &taken[k].contact.name;
                let anchor = format!("{name}/{contact}.anchor");
                if !self.claim(&anchor, taken[k].range) {
                    continue;
                }
                let kind = node_junction(&anchor, &wire_layer);
                self.node(
                    kind,
                    &anchor,
                    taken[k].range,
                    format!(
                        "the place of one of {} on {words}, which a column in brackets with it \
                         lands within",
                        taken[k].set
                    ),
                );
                let distance = format!("{anchor}/{contact}");
                if self.claim(&distance, taken[k].range) {
                    self.graph.distances.push(Distance {
                        name: distance.clone(),
                        first: anchor.clone(),
                        second: contact.clone(),
                        most: 0,
                        ..Default::default()
                    });
                    self.distances.push(origin(
                        &distance,
                        taken[k].range,
                        format!(
                            "the distance that holds the place of one of {} on {words} at its pin",
                            taken[k].set
                        ),
                    ));
                }
                stops[mark_idx] = Stop {
                    node: anchor.clone(),
                    key: format!("{contact}.anchor"),
                    x: Some(x),
                    range: taken[k].range,
                    rail: None,
                    lands: None,
                    pin: false,
                    mark: None,
                };
                anchors.insert(k, anchor);
            }
        }
        stops.retain(|s| s.mark.is_none());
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
        // The landings among the sets in brackets, and the via slots of any
        // `ON_TRACK` opposing pairs on this run, which carry metal on their
        // via stacks for authored orders (`orders.rs`) and capacitor-foot
        // orders (`feet.rs`).
        let mut on_metal: BTreeSet<String> = stops
            .iter()
            .filter(|s| s.rail.is_none())
            .map(|s| s.node.clone())
            .collect();
        for (k, via) in vias.iter().enumerate() {
            if (sited.contains_key(&k) || stack_of(k).is_some())
                && let Some(slot) = via
            {
                on_metal.insert(slot.clone());
            }
        }
        let mut landed: Vec<(Id, String, String)> = Vec::new();
        for (via, first, last) in landings {
            let landing_node = |k: usize| anchors.get(&k).cloned().or_else(|| node_of(k));
            let (Some(a), Some(b)) = (landing_node(first), landing_node(last)) else {
                continue;
            };
            let column = self.variant.via(via).column;
            on_metal.extend(self.landing(run, via, column, Some((a.clone(), b.clone()))));
            landed.push((via, a, b));
        }
        // The escapes, then the run: a paired join's is its construction's.
        for (k, (t, via)) in taken.iter().zip(&vias).enumerate() {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            if sited.contains_key(&k) || stack_of(k).is_some() {
                continue;
            }
            let escape = format!("{name}/{}.escape", t.contact.name);
            if !self.claim(&escape, t.range) {
                continue;
            }
            let direction = match side {
                Side::Up => segment::Direction::UP,
                Side::Down => segment::Direction::DOWN,
            };
            self.segment(
                &escape,
                layer_of(t.contact),
                &t.contact.name,
                via,
                direction,
                false,
                t.range,
                format!("the escape from one of {} to {words}", t.set),
            );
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
            let any_explicit = rightward
                .and_then(|r| stops[r].rail)
                .is_some_and(|k| taken[k].continues)
                || leftward
                    .and_then(|r| stops[r].rail)
                    .is_some_and(|k| taken[k].continues)
                || a.rail.is_some_and(|k| taken[k].continues)
                || b.rail.is_some_and(|k| taken[k].continues);
            let seg_continues = continued && !any_explicit;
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
                seg_continues,
                run.range,
                what,
            );
            if continued {
                self.continued_segments.insert(piece.clone());
            }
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
                    if let Some((strip, _)) = super::checked_continuable_strip(taken[k].contact) {
                        strip.y1 - strip.y0
                    } else {
                        let w = window(taken[k].contact);
                        w.y1 - w.y0
                    }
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
                continues: seg_continues,
                ..Default::default()
            });
            pieces.push((piece, left_node.clone(), right_node.clone()));
        }
        for (at, stop) in stops.iter().enumerate() {
            if let Some(k) = stop.rail
                && taken[k].continues
                && !ends.contains_key(&(at, Edge::Left))
                && !ends.contains_key(&(at, Edge::Right))
            {
                self.fail(
                    taken[k].range,
                    format!(
                        "{} requests `continues = True` on {}, but {words} emits no outward \
                         segment from it: add another stop or an edge in `to`",
                        taken[k].set, taken[k].contact.name
                    ),
                );
            }
        }
        // The run may stand past a free end that holds a pair's vias.
        for segment in self.graph.segments.iter_mut().rev().take(pieces.len()) {
            if overhang[0].as_ref() == Some(&segment.start) {
                segment.start_overhang = true;
            }
            if overhang[1].as_ref() == Some(&segment.end) {
                segment.end_overhang = true;
            }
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
        let stepped_vias: Vec<SteppedSlots> = stacks
            .iter()
            .map(|(k, site)| {
                let bottom = layer_of(taken[*k].contact).to_string();
                let mid = self
                    .stack_mid(&bottom, &wire_layer)
                    .expect("an eligible stack has a middle metal");
                SteppedSlots {
                    low: constructions::slot_name(site, "low_via"),
                    high: constructions::slot_name(site, "high_via"),
                    bottom,
                    mid,
                }
            })
            .collect();
        let made = Made {
            name: run.name.clone(),
            stops: Vec::new(),
            stop_ranges: Vec::new(),
            stop_keys: Vec::new(),
            runs: straight(&sized),
            pieces,
            metal: on_metal,
            stepped_vias,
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
        // Collect every stop's contributing keys and spans before continued
        // rails rewrite `stop.node` to an end pin.
        let stop_ranges: Vec<Vec<Span>> = stops
            .iter()
            .map(|s| {
                let mut ranges = vec![s.range];
                if let Some((_, extra)) = shared_contributors.get(&s.node) {
                    for &r in extra {
                        if !ranges.contains(&r) {
                            ranges.push(r);
                        }
                    }
                }
                ranges
            })
            .collect();
        let stop_keys: Vec<Vec<String>> = stops
            .iter()
            .map(|s| {
                let mut keys = vec![s.key.clone()];
                if let Some((extra, _)) = shared_contributors.get(&s.node) {
                    for k in extra {
                        if !k.is_empty() && !keys.contains(k) {
                            keys.push(k.clone());
                        }
                    }
                }
                keys
            })
            .collect();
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
        // that the wire takes, a gate strap's none. A paired join's is its
        // construction's, its envelope the wire's other vias and its own.
        let mut envelope: Vec<String> = Vec::new();
        for (k, (t, via)) in taken.iter().zip(&vias).enumerate() {
            if let (true, Some(via)) = (t.sd, via)
                && !sited.contains_key(&k)
                && stack_of(k).is_none()
                && !envelope.contains(via)
            {
                envelope.push(via.clone());
            }
        }
        for (k, (t, via)) in taken.iter().zip(&vias).enumerate() {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            if sited.contains_key(&k) || stack_of(k).is_some() {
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
        // Each pair, which the constructions make a site of the graph or
        // its family's fallback once every statement is written: on a
        // track, its vias land between two nodes of one straight run.
        for (p, &(lower, upper)) in pairs.iter().enumerate() {
            let Some(site) = site_names[p].clone() else {
                continue;
            };
            let family = families[p];
            let track = if family != constructions::DIRECT {
                let Some((Some(left), Some(right))) = beside.get(&p).cloned() else {
                    continue;
                };
                if run_of(&left).is_none_or(|r| run_of(&right) != Some(r)) {
                    let message = format!(
                        "the vias of one of {} and one of {} land on {words} between {left} and \
                         {right}, but no straight run of it holds both, as the lowering finds \
                         them: a fault of the expansion's",
                        taken[upper].set, taken[lower].set
                    );
                    self.fail(taken[upper].range, message);
                    continue;
                }
                Some((left, right))
            } else {
                None
            };
            let end = |k: usize| super::opposing::End {
                pin: taken[k].contact.name.clone(),
                origin_pin: self.origin_pin(&taken[k]),
                joins: std::iter::once(taken[k].range)
                    .chain(twice.iter().filter(|(_, u)| *u == k).map(|(t, _)| t.range))
                    .collect(),
                set: taken[k].set.clone(),
            };
            let escape = layer_of(taken[upper].contact).to_string();
            let feet = family == constructions::FEET_ON_TRACK;
            let access = |t: &Taken| {
                if t.sd && !feet {
                    constructions::Access {
                        envelope: envelope.clone(),
                        own_vias: true,
                    }
                } else {
                    constructions::Access::default()
                }
            };
            self.opposing.push(super::opposing::Opposing {
                site,
                family,
                net: run.net.clone(),
                upper: end(upper),
                lower: end(lower),
                pitch: self.pitch(&escape),
                escape,
                wire: wire_layer.clone(),
                track,
                offset: middle(taken[upper].contact) - middle(taken[lower].contact),
                allowed: if feet {
                    self.feet_allowed(&taken[upper], &taken[lower])
                } else {
                    self.allowed(&taken[upper], &taken[lower])
                },
                accesses: if feet {
                    BTreeMap::new()
                } else {
                    [
                        ("upper_pin".to_string(), access(&taken[upper])),
                        ("lower_pin".to_string(), access(&taken[lower])),
                    ]
                    .into()
                },
                words: words.clone(),
                promoted: promoted.contains(&(lower, upper))
                    || promoted_feet.contains(&(lower, upper)),
            });
        }
        // Each stepped via stack, which the constructions make a site of
        // the graph once every statement is written: its upper via lands
        // between two nodes of one straight run.
        for (s, (k, site)) in stacks.iter().enumerate() {
            let t = &taken[*k];
            let Some((Some(left), Some(right))) = beside.get(&(pairs.len() + s)).cloned() else {
                continue;
            };
            if run_of(&left).is_none_or(|r| run_of(&right) != Some(r)) {
                let message = format!(
                    "the stack of vias of one of {} lands on {words} between {left} and {right}, \
                     but no straight run of it holds both, as the lowering finds them: a fault \
                     of the expansion's",
                    t.set
                );
                self.fail(t.range, message);
                continue;
            }
            let layer = layer_of(t.contact).to_string();
            let Some(mid) = self.stack_mid(&layer, &wire_layer) else {
                continue;
            };
            self.stepped.push(super::stepped::Stepped {
                site: site.clone(),
                net: run.net.clone(),
                pin: t.contact.name.clone(),
                origin_pin: self.origin_pin(t),
                range: t.range,
                set: t.set.clone(),
                bottom: layer,
                mid,
                top: wire_layer.clone(),
                track: (left, right),
                below: t.side == Some(Side::Up),
                access: if t.sd {
                    constructions::Access {
                        envelope: envelope.clone(),
                        own_vias: true,
                    }
                } else {
                    constructions::Access::default()
                },
                words: words.clone(),
            });
        }
        Some(Made {
            stops: stops.into_iter().map(|s| s.node).collect(),
            stop_ranges,
            stop_keys,
            ..made
        })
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
        let name = variant.thing(t.of.band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Vec::new();
        };
        let axis = self.placed.axis(row);
        let w = window(t.contact);
        [Half::Left, Half::Right]
            .into_iter()
            .filter(|&half| match half {
                Half::Left => w.x0 <= axis,
                Half::Right => w.x1 >= axis,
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
        self.rail_pin_with_continues(&pin, &t.contact.name, t.continues, t.range, what);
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
        let checked_offer = super::checked_continuable_strip(t.contact);
        let (upright, checked_strip) = if t.contact.checked_site {
            if t.continues {
                match checked_offer {
                    Some((strip, true)) => (true, Some(strip)),
                    _ => (false, None),
                }
            } else {
                (false, None)
            }
        } else {
            (
                t.contact.kind.as_known() == Some(Kind::RAIL) && t.contact.upright,
                None,
            )
        };
        self.flush.push(Flush {
            column,
            station: station.to_string(),
            contact: t.contact.name.clone(),
            window: window(t.contact),
            set: t.set.clone(),
            upright,
            explicit_continues: t.continues,
            checked_strip,
            range: t.range,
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
            mark: None,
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
