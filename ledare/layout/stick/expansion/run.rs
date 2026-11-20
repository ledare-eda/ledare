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
//! first and the last of their vias (`Via.on`), as `Design.land` lands one.
//! A column whose `over` names one of those sets, or a part of one, stands
//! on the middle contact of what it names, whose via rises to the column's
//! layer, or between its middle two, landed on between their vias, as a
//! collector's spine (`Design.collect`); between two terminals on the run's
//! own metal, which no via stands on, by a via of the run between them.

use std::collections::{BTreeMap, BTreeSet};

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use graph_rust_proto::ledare::routing::within::End;
use graph_rust_proto::ledare::routing::{
    Landing, NativeAccess, Via, Within, native_access, node, segment,
};
use placed_rust_proto::ledare::rows::Contact;
use placed_rust_proto::ledare::rows::contact::Kind;
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Line, Of, Part as SetPart, Place, Point, Set, Side,
};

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
}

/// What a run made: its stops' nodes left to right, its pieces, and the
/// nodes on its metal, its stops and its landings.
pub(super) struct Made {
    pub stops: Vec<String>,
    pub pieces: Vec<(String, String, String)>,
    pub metal: BTreeSet<String>,
}

/// A column over a set of the run: its via, and its middle contact, or its
/// middle two, by their indices among what the run takes.
enum Spine {
    Contact(Id, usize),
    Gap(Id, usize, usize),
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
                    let found = self.take(run.track, of, net, *gate, parts, *range, i, j);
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
                let Some(over) = &self.variant.column(column).over else {
                    continue;
                };
                // The joins in the brackets of the set, or of parts of it.
                let sets: Vec<usize> = (0..parts.len())
                    .filter(|&j| {
                        matches!(&parts[j], Part::Set { of, net, gate: false, .. }
                            if *of == over.of && *net == over.net)
                    })
                    .collect();
                if sets.is_empty() {
                    continue;
                }
                // Of a part, its contacts alone, which the spine stands over.
                let chosen = if over.parts.is_empty() {
                    None
                } else {
                    let Some(chosen) = self.contact_set(over) else {
                        continue;
                    };
                    Some(chosen)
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
                if let Some(chosen) = &chosen {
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
        let mut rises: BTreeMap<usize, Id> = spines
            .iter()
            .filter_map(|s| match s {
                Spine::Contact(via, k) => Some((*k, *via)),
                Spine::Gap(..) => None,
            })
            .collect();
        // Each contact of the row below that faces one of the row above,
        // with no column between them: its via is the upper one's. So too
        // each gate strap of the row below that faces one of the row above:
        // a contact shares with a contact, a gate strap with a gate strap,
        // never one with the other.
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, lower) in taken.iter().enumerate() {
            if !(lower.sd || lower.gate) || lower.side != Some(Side::Up) {
                continue;
            }
            let w = window(lower.contact);
            if let Some(u) = taken.iter().position(|upper| {
                let v = window(upper.contact);
                upper.sd == lower.sd
                    && upper.gate == lower.gate
                    && upper.side == Some(Side::Down)
                    && upper.band != lower.band
                    && group_of(upper) == group_of(lower)
                    && v.x0 < w.x1
                    && w.x0 < v.x1
                    && !shared.values().any(|&s| s == k)
            }) {
                shared.insert(k, u);
            }
        }
        // A column that rises from a contact that shares the via of the one
        // facing it rises from that via, the upper contact's.
        rises = rises
            .into_iter()
            .map(|(k, via)| (shared.get(&k).copied().unwrap_or(k), via))
            .collect();
        let parted: BTreeSet<usize> = parted
            .into_iter()
            .map(|k| shared.get(&k).copied().unwrap_or(k))
            .collect();
        // Each contact's stop, and the via that an escape reaches.
        let mut stop_of: Vec<Option<Stop>> = vec![None; taken.len()];
        let mut refused: BTreeSet<u32> = BTreeSet::new();
        let mut vias: Vec<Option<String>> = vec![None; taken.len()];
        // Each contact that shares the via of one facing it comes after it.
        let order: Vec<usize> = (0..taken.len())
            .filter(|k| !shared.contains_key(k))
            .chain(shared.keys().copied())
            .collect();
        for k in order {
            let t = &taken[k];
            self.pin(t);
            let contact = &t.contact.name;
            let base = format!("{name}/{contact}");
            let layer = layer_of(t.contact).to_string();
            let x = Some(middle(t.contact));
            // The column that rises from it, and the layer it rises to.
            let rise = match rises.get(&k) {
                Some(&via) => {
                    // `resolve` refuses a column over a set that isn't above
                    // its run's layer.
                    let (column, _, column_layer) = self.column_of(via);
                    let station = self.station_name(column, run.line)?;
                    self.made.insert(station.clone());
                    Some((station, column_layer, self.variant.name(column)))
                }
                None => None,
            };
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
                    }
                    continue;
                }
                let (via, via_top) = match &rise {
                    Some((station, column_layer, _)) => (station.clone(), column_layer.clone()),
                    None => (format!("{base}.via"), wire_layer.clone()),
                };
                if !self.claim(&via, t.range) {
                    vias[k] = None;
                    stop_of[k] = None;
                    continue;
                }
                let what = match (&rise, shared.iter().find(|&(_, &u)| u == k)) {
                    (Some((_, _, column)), _) => format!(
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
                self.node(kind, &via, t.range, what);
                stop_of[k] = Some(Stop {
                    node: via.clone(),
                    key: contact.clone(),
                    x,
                    range: t.range,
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
                if top == bottom && rise.is_none() {
                    stop_of[k] = Some(Stop {
                        node: contact.clone(),
                        key: contact.clone(),
                        x,
                        range: t.range,
                    });
                    continue;
                }
                let (via, via_top, what) = match &rise {
                    Some((station, column_layer, column)) => (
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
                });
            }
        }
        // A contact's node on the run: its stop, or the via that it shares.
        let node_of = |k: usize| -> Option<String> {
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
                self.made_point(point, node.clone(), window(t.contact), t.key);
            }
        }
        // The stops in the order written: the contacts between two columns
        // as placed, the rest where the text puts them.
        enum Slot {
            Group(Vec<Stop>),
            Fixed(Stop),
        }
        let mut slots: Vec<Slot> = Vec::new();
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
                        if spined.contains(via) && gap.is_none() {
                            continue;
                        }
                        let members: Vec<usize> =
                            (0..taken.len()).filter(|&k| taken[k].item == i).collect();
                        let (first, last) = match gap {
                            Some(pair) => pair,
                            None => {
                                let (Some(&first), Some(&last)) = (
                                    members.iter().min_by_key(|&&k| middle(taken[k].contact)),
                                    members.iter().max_by_key(|&&k| middle(taken[k].contact)),
                                ) else {
                                    continue;
                                };
                                (first, last)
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
                        slots.push(Slot::Fixed(Stop {
                            node,
                            key: column_label,
                            x: None,
                            range: self.variant.thing(*via).range,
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
                            self.made_point(point, Some(end.clone()), Rect::default(), *range);
                        }
                        slots.push(Slot::Fixed(Stop {
                            node: end,
                            key: side.to_string(),
                            x: None,
                            range: *range,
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
                        self.made_point(point, Some(stop.node.clone()), Rect::default(), run.range);
                        slots.push(Slot::Fixed(stop));
                    }
                }
            }
        }
        // The contacts between two columns stand as placed, and each group
        // of them right of the one before.
        let mut stops: Vec<Stop> = Vec::new();
        let mut before: Option<(i64, String)> = None;
        for slot in slots {
            match slot {
                Slot::Fixed(stop) => stops.push(stop),
                Slot::Group(mut group) => {
                    group.sort_by_key(|s| s.x);
                    if let (Some((x, set)), Some(first)) = (&before, group.first())
                        && first.x.is_some_and(|f| f <= *x)
                    {
                        let message = format!(
                            "the rows place {} left of {set}, which {words} writes before it \
                             with a column between",
                            taken
                                .iter()
                                .find(|t| t.range == first.range)
                                .map_or("these", |t| t.set.as_str())
                        );
                        self.fail(first.range, message);
                        return None;
                    }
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
            };
            match edge {
                Edge::Left => stops.insert(0, stop),
                _ => stops.push(stop),
            }
        }
        // A wire that takes one terminal alone, on the terminal's own
        // metal, would be its pin and nothing else: no via, escape or run,
        // which the lowering refuses as a terminal that nothing meets.
        if let [stop] = &stops[..]
            && stop.node == stop.key
            && taken.len() == 1
        {
            self.fail(
                taken[0].range,
                format!(
                    "{words} takes one of {} alone, on its own metal, {wire_layer}, so it draws \
                     nothing beyond the terminal",
                    taken[0].set
                ),
            );
            return None;
        }
        // The landings among the sets in brackets.
        let mut on_metal: BTreeSet<String> = stops.iter().map(|s| s.node.clone()).collect();
        for (via, first, last) in landings {
            let (Some(a), Some(b)) = (node_of(first), node_of(last)) else {
                continue;
            };
            let column = self.variant.via(via).column;
            on_metal.extend(self.landing(run, via, column, Some((a, b))));
        }
        self.on_metal.push((wire_layer.clone(), on_metal.clone()));
        // The escapes, then the run.
        for (t, via) in taken.iter().zip(&vias) {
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
        for pair in stops.windows(2) {
            let piece = format!("{name}/{}-{}", pair[0].key, pair[1].key);
            if !self.claim(&piece, run.range) {
                continue;
            }
            self.segment(
                &piece,
                &wire_layer,
                &pair[0].node,
                &pair[1].node,
                segment::Direction::RIGHT,
                false,
                run.range,
                format!("a piece of {words}"),
            );
            pieces.push((piece, pair[0].node.clone(), pair[1].node.clone()));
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
        for (t, via) in taken.iter().zip(&vias) {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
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
            pieces,
            metal: on_metal,
        })
    }

    /// The points of the symmetry statements that `t`'s join is at: on a
    /// wire's `track`, its set's; on a strap's line, its row's own, each
    /// half's that holds its contact where it names a whole row with halves,
    /// as the front end's points are.
    fn points_of(&self, track: Option<Id>, t: &Taken) -> Vec<(Id, Of)> {
        if let Some(track) = track {
            return vec![(track, t.of)];
        }
        let variant = self.variant;
        let halves = match &variant.thing(t.of.band).def {
            Def::Row(row) => row.pattern.right.is_some(),
            Def::Resistors(row) => row.pattern.right.is_some(),
            _ => false,
        };
        if t.of.half.is_some() || !halves {
            return vec![(t.of.band, t.of)];
        }
        let kind = match (t.transistor, t.gate) {
            (false, _) => Kind::TERMINAL,
            (true, false) => Kind::SD,
            (true, true) => Kind::GATE,
        };
        let name = variant.thing(t.of.band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Vec::new();
        };
        [Half::Left, Half::Right]
            .into_iter()
            .filter(|&half| {
                self.placed
                    .select(row, kind, &t.net, Some(half))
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
        })
    }

    /// Holds `via`, where a strap lands on `rail`, at the rail's end on the
    /// side `end` (stick_format.md, "Straps"), by a within of the rail's
    /// object as the rows place it, `native.<row>.rail`, never the metal
    /// drawn there, so that a rail taken on past that end keeps it: its pads
    /// on m1, the rail's metal, alone, as a wider pad of the strap's layer
    /// would else be the one held flush (decisions/authored_routing.md, "A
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
