// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry statements in a variant (stick_format.md, "Symmetry", and
//! "The symmetry statements and their listed points"): each statement's
//! images of the points between its `first` and `last`, the free ends that
//! no statement gives an image, which are refused, the vias whose images
//! say other cuts, which are refused, and the points that the statements
//! that compare them give no image, which the [`Variant`] lists. Of each
//! statement the `Variant` holds what it judges here, which the expansion
//! reads ([`Judged`]): its images, its lines' images, whether its centre is
//! free across its lines, and the sets whose contacts may give its centre.
//!
//! A point is where the written order puts it: a line, which the order of
//! `rows` places, and a place on it: a column, a net's contacts or gate
//! straps in a row or a half, a rail's end, an edge, or a free end of a
//! wire. Things of one net at one place are one point. A point's image is the
//! point at its image line and its image place, of the partner net, on the
//! same layers, with metal leaving it in the mirrored directions: along its
//! line, and up and down to the lines that it joins. Distances aren't
//! compared, and so neither is whether a free end's mirror place is free on
//! its track, which needs them: a free end has an image where the image of
//! its wire, which the images of its other joins find, ends at a free end or
//! at a column that the statement doesn't pair.

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::checks::{Index, all_straps};
use crate::document::Span;
use crate::facts::Facts;
use crate::variant::*;

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    fn image(self, symmetry: &Symmetry) -> Dir {
        match (self, symmetry.kind.swaps_x(), symmetry.kind.swaps_y()) {
            (Dir::Left, true, _) => Dir::Right,
            (Dir::Right, true, _) => Dir::Left,
            (Dir::Up, _, true) => Dir::Down,
            (Dir::Down, _, true) => Dir::Up,
            (other, ..) => other,
        }
    }
}

#[derive(Clone, Debug)]
struct Found {
    frame: usize,
    net: String,
    layers: BTreeSet<String>,
    dirs: BTreeSet<Dir>,
    range: Span,
    what: String,
    /// The cuts that its join states, where it is a via's join: the value,
    /// `None` where the lowering chooses.
    cuts: Option<Option<Cuts>>,
    /// Of a set that a wire takes in parts, the cuts that each part's join
    /// states, by the part's words and counts, innermost first, with the
    /// join's place.
    parts: BTreeMap<Words, (Option<Cuts>, Span)>,
    /// Of each join at it, the whole's by no words and a part's by its
    /// words and counts, the metals on which the `no_end_pads` that name it
    /// (`at`) release its vias' rooms, together, or `None` where none names
    /// it, with the join's place.
    released: BTreeMap<Words, (Option<BTreeSet<String>>, Span)>,
    /// Of a set of gate straps, the cuts of the heads that its whole set's
    /// join states, where one joins it whole, `None` within where the rows
    /// draw two, with the join's place; and of each part's join, by the
    /// part's words and counts, the same.
    heads: Option<(Option<HeadCuts>, Span)>,
    head_parts: BTreeMap<Words, (Option<HeadCuts>, Span)>,
    /// Whether any join at this point narrows pins with `only`/`without`.
    /// When set, per-via cut and `no_end_pads` symmetry is checked by the
    /// lowering on the paired vias rather than at the coarse set level.
    filtered: bool,
    pin_end: bool,
}

type Key = (Line, Place);

/// A part's words and counts, innermost first.
type Words = Vec<(PartEnd, i64)>;

struct Points<'a> {
    ix: &'a Index<'a>,
    facts: &'a Facts,
    points: BTreeMap<Key, Found>,
    /// The metals on which the `no_end_pads` whose `at` names a join
    /// release its vias' rooms, by the join's place: the union of their
    /// layers, a statement's every metal where it writes none.
    released: BTreeMap<Span, BTreeSet<String>>,
    /// The PDK's metals, a `no_end_pads`' layers where it writes none.
    metals: BTreeSet<String>,
    /// Each strap's points, in the order of `all_straps`, by which two
    /// straps that are each other's images are found.
    straps: Vec<BTreeSet<Key>>,
}

impl<'a> Points<'a> {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        key: Key,
        frame: usize,
        net: &str,
        layers: &[&str],
        dirs: &[Dir],
        range: Span,
        what: impl FnOnce() -> String,
        cuts: Option<Option<Cuts>>,
    ) {
        let point = self.points.entry(key).or_insert_with(|| Found {
            frame,
            net: net.to_string(),
            layers: BTreeSet::new(),
            dirs: BTreeSet::new(),
            range,
            what: what(),
            cuts: None,
            parts: BTreeMap::new(),
            released: BTreeMap::new(),
            heads: None,
            head_parts: BTreeMap::new(),
            filtered: false,
            pin_end: false,
        });
        point.layers.extend(layers.iter().map(|l| l.to_string()));
        point.dirs.extend(dirs);
        if cuts.is_some() {
            point.cuts = cuts;
            point.range = range;
        }
    }

    /// Records at `key`'s point, a set of gate straps', the cuts that a join
    /// at `range` states of the heads that it lands on, a part's by its
    /// `words`. Of two joins at one point by the same words, a statement is
    /// kept over none, as two joins that disagree on one head the expansion
    /// refuses.
    fn heads(&mut self, key: &Key, words: Words, heads: Option<HeadCuts>, range: Span) {
        let Some(point) = self.points.get_mut(key) else {
            return;
        };
        let kept = if words.is_empty() {
            &mut point.heads
        } else {
            match point.head_parts.get_mut(&words) {
                Some(found) => {
                    if heads.is_some() {
                        *found = (heads, range);
                    }
                    return;
                }
                None => {
                    point.head_parts.insert(words, (heads, range));
                    return;
                }
            }
        };
        if kept.is_none() || heads.is_some() {
            *kept = Some((heads, range));
        }
    }

    /// Records at `key`'s point whether a `no_end_pads` releases the vias
    /// of its join at `range`, a part's by its `words`. Two joins at one
    /// point by the same words, as a wire's and a strap's on one set,
    /// release the metals that either's statements do.
    fn release(&mut self, key: &Key, words: Words, range: Span) {
        let layers = self.released.get(&range).cloned();
        let Some(point) = self.points.get_mut(key) else {
            return;
        };
        match (point.released.get_mut(&words), layers) {
            (Some((Some(had), _)), Some(layers)) => had.extend(layers),
            (Some(_), None) => {}
            (_, layers) => {
                point.released.insert(words, (layers, range));
            }
        }
    }

    fn pin_end(&mut self, key: &Key) {
        if let Some(point) = self.points.get_mut(key) {
            point.pin_end = true;
        }
    }

    /// The height of a line in its frame.
    fn height(&self, line: Id) -> Option<(usize, usize)> {
        self.ix.height(line)
    }

    /// Whether `column`'s metal leaves the line `line` up, and down.
    fn vertical(&self, column: Id, line: Id) -> Vec<Dir> {
        let mut dirs = Vec::new();
        let (Some(&(f, _)), Some((lf, at))) = (self.ix.column.get(&column), self.height(line))
        else {
            return dirs;
        };
        if f != lf {
            return dirs;
        }
        if let Some(&(top, bottom)) = self.ix.span.get(&column) {
            if top < at as isize {
                dirs.push(Dir::Up);
            }
            if bottom > at as isize {
                dirs.push(Dir::Down);
            }
        }
        dirs
    }

    /// The direction from `line` toward `band`'s contacts.
    fn toward(&self, line: Id, band: Id) -> Vec<Dir> {
        match (self.height(line), self.height(band)) {
            (Some((a, x)), Some((b, y))) if a == b && x != y => {
                vec![if y < x { Dir::Up } else { Dir::Down }]
            }
            _ => Vec::new(),
        }
    }

    /// The row points that a join of `of` reaches from `line`: the halves'
    /// where it names a whole row that has them.
    fn row_sets(&self, of: Of) -> Vec<Of> {
        let halves = match &self.ix.variant.thing(of.band).def {
            Def::Row(row) => row.pattern.right.is_some(),
            Def::Resistors(r) => r.pattern.right.is_some(),
            Def::CapacitorUnits(u) => u.pattern.right.is_some(),
            Def::Cells(c) => c.pattern.right.is_some(),
            _ => false,
        };
        match (of.half, halves) {
            (None, true) => vec![
                Of {
                    band: of.band,
                    half: Some(Half::Left),
                },
                Of {
                    band: of.band,
                    half: Some(Half::Right),
                },
            ],
            _ => vec![of],
        }
    }

    fn set_name(&self, of: Of, net: &str, gate: bool) -> String {
        let v = self.ix.variant;
        let what = if gate { "gate straps" } else { "contacts" };
        match of.half {
            None => format!("{}'s {what} of {net:?}", v.name(of.band)),
            Some(Half::Left) => format!("{}'s {what} of {net:?} in its left half", v.name(of.band)),
            Some(Half::Right) => {
                format!("{}'s {what} of {net:?} in its right half", v.name(of.band))
            }
        }
    }

    /// A join's direction toward a row, at the row's own point.
    fn reach_row(&mut self, of: Of, net: &str, gate: bool, dir: Dir) {
        self.reach_row_on(of, net, gate, dir, None);
    }

    /// [`Self::reach_row`], the metal that leaves the set on `layer` where
    /// given, which its point's layers then hold, as a wire's join adds its
    /// wire's: a strap between rows, whose vias from the set rise to its
    /// layer.
    fn reach_row_on(&mut self, of: Of, net: &str, gate: bool, dir: Dir, layer: Option<&str>) {
        for of in self.row_sets(of) {
            let key = (
                Line::Line(of.band),
                Place::Set(Set {
                    of,
                    net: net.to_string(),
                    gate,
                }),
            );
            if let Some(point) = self.points.get_mut(&key) {
                point.dirs.insert(dir);
                point.layers.extend(layer.map(str::to_string));
            }
        }
    }
}

fn opposite(dir: Dir) -> Dir {
    match dir {
        Dir::Up => Dir::Down,
        Dir::Down => Dir::Up,
        Dir::Left => Dir::Right,
        Dir::Right => Dir::Left,
    }
}

/// The points of the variant.
fn points<'a>(ix: &'a Index<'a>, facts: &'a Facts) -> Points<'a> {
    let v = ix.variant;
    // A join that two statements name, on other metals, is released on
    // both's, as G13 reads them together.
    let metals: BTreeSet<String> = facts.pdk.metals.iter().cloned().collect();
    let mut released: BTreeMap<Span, BTreeSet<String>> = BTreeMap::new();
    for statement in &v.statements {
        if let StatementKind::NoEndPads { layers, at, .. } = &statement.kind {
            let layers: BTreeSet<String> = if layers.is_empty() {
                metals.clone()
            } else {
                layers.iter().cloned().collect()
            };
            for join in at {
                let range = match join {
                    Released::Via(via) => v.thing(*via).range,
                    Released::Join { range, .. } => *range,
                };
                released
                    .entry(range)
                    .or_default()
                    .extend(layers.iter().cloned());
            }
        }
    }
    let mut p = Points {
        ix,
        facts,
        points: BTreeMap::new(),
        released,
        metals,
        straps: Vec::new(),
    };
    // Every row's contacts and gate straps, by net and half: a row of
    // cells' contacts its instances' ports, of every port, or its subcell's
    // pins, on no layer that the front end knows.
    for (f, lines) in ix.lines.iter().enumerate() {
        for &line in lines {
            let (pattern, contacts, dummies): (&Pattern, &[&str], i64) = match &v.thing(line).def {
                Def::Row(row) => (&row.pattern, &["d", "s"], row.dummies),
                Def::Resistors(r) => (&r.pattern, &["a", "b"], 0),
                Def::Capacitors(c) => (&c.pattern, &["a", "b"], 0),
                Def::CapacitorUnits(u) => (&u.pattern, &["a", "b"], 0),
                Def::Diodes(d) => (&d.pattern, &["a", "c"], 0),
                Def::Cells(c) => (&c.pattern, &[], 0),
                _ => continue,
            };
            let row = matches!(v.thing(line).def, Def::Row(_));
            // A diode's terminal in the substrate or the well is its row's
            // body, its tap's rail, and no contact of the row's: that
            // terminal alone, whatever net its other terminal is on.
            let diode = matches!(v.thing(line).def, Def::Diodes(_));
            let cells = matches!(v.thing(line).def, Def::Cells(_));
            let halves: Vec<Option<Half>> = if pattern.right.is_some() {
                vec![Some(Half::Left), Some(Half::Right)]
            } else {
                vec![None]
            };
            for half in halves {
                let mut sets: BTreeSet<(String, bool)> = BTreeSet::new();
                for device in pattern.half(half) {
                    let Some(d) = facts.devices.get(device.as_str()).map(|d| &d.terminals) else {
                        continue;
                    };
                    let body = if diode { facts.body(device) } else { None };
                    for t in contacts {
                        if Some(*t) != body
                            && let Some(net) = d.get(*t)
                        {
                            sets.insert((net.clone(), false));
                        }
                    }
                    if cells {
                        sets.extend(d.values().map(|net| (net.clone(), false)));
                    }
                    if row {
                        if let Some(net) = d.get("g") {
                            sets.insert((net.clone(), true));
                        }
                        if dummies > 0
                            && let Some(net) = d.get("b")
                        {
                            sets.insert((net.clone(), true));
                        }
                    }
                }
                if let Def::Cells(c) = &v.thing(line).def {
                    sets.extend(c.exports.iter().map(|net| (net.clone(), false)));
                }
                for (net, gate) in sets {
                    let of = Of { band: line, half };
                    let what = p.set_name(of, &net, gate);
                    p.add(
                        (
                            Line::Line(line),
                            Place::Set(Set {
                                of,
                                net: net.clone(),
                                gate,
                            }),
                        ),
                        f,
                        &net,
                        if cells { &[] } else { &["m1"] },
                        &[],
                        v.thing(line).range,
                        || what,
                        None,
                    );
                }
            }
        }
    }
    for (index, thing) in v.things.iter().enumerate() {
        let id = Id(index as u32);
        match &thing.def {
            Def::Wire(wire) => wire_points(&mut p, id, wire),
            Def::Rail(rail) => rail_points(&mut p, id, rail),
            Def::Column(column) => {
                let Some(&(f, _)) = ix.column.get(&id) else {
                    continue;
                };
                for (edge, dir) in [(Edge::Top, Dir::Down), (Edge::Bottom, Dir::Up)] {
                    if column.to.contains(&edge) {
                        let key = (Line::Edge(edge), Place::Column(id));
                        p.add(
                            key.clone(),
                            f,
                            &column.net,
                            &[column.layer.as_str()],
                            &[dir],
                            thing.range,
                            || format!("{}'s end at the {edge} edge", v.name(id)),
                            None,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    for strap in all_straps(v) {
        strap_points(&mut p, strap);
        let keys = strap_keys(&p, strap);
        p.straps.push(keys);
    }
    for (&id, &(f, _)) in &ix.column {
        column_pin_ends(&mut p, id, f);
    }
    p
}

/// Resolve a `between_joins` endpoint on a column to the line `Id` where the
/// column lands, if any.
fn column_endpoint_line(p: &Points, ep: &JoinEndpoint) -> Option<Id> {
    let v = p.ix.variant;
    match ep {
        JoinEndpoint::Thing(target, _) => match &v.thing(*target).def {
            Def::Track(_)
            | Def::Rail(_)
            | Def::Row(_)
            | Def::Cells(_)
            | Def::Resistors(_)
            | Def::Capacitors(_)
            | Def::CapacitorUnits(_)
            | Def::Diodes(_) => Some(*target),
            Def::Wire(w) => Some(w.track),
            Def::Strap(_) => p.ix.strap_line(v.strap_of(*target)),
            Def::Via(via) => {
                if let Some(of) = via.of {
                    match &v.thing(of).def {
                        Def::Wire(w) => Some(w.track),
                        Def::Rail(_) => Some(of),
                        _ => None,
                    }
                } else {
                    all_straps(v)
                        .into_iter()
                        .find(|strap| {
                            strap
                                .joins
                                .iter()
                                .flat_map(Item::joins)
                                .any(|j| matches!(j, StrapJoin::Via(vid) if vid == target))
                        })
                        .and_then(|strap| p.ix.strap_line(strap))
                }
            }
            _ => None,
        },
        JoinEndpoint::JoinLabel { def_range, .. } => {
            if let Some((Some(oid), _)) = v.join_label_owner(*def_range) {
                match &v.thing(oid).def {
                    Def::Wire(w) => Some(w.track),
                    Def::Rail(_) => Some(oid),
                    Def::Strap(_) => p.ix.strap_line(v.strap_of(oid)),
                    _ => None,
                }
            } else {
                all_straps(v)
                    .into_iter()
                    .find(|strap| {
                        strap.joins.iter().flat_map(Item::joins).any(|j| match j {
                            StrapJoin::Contacts(c) => c.range == *def_range,
                            StrapJoin::Gate(g) => g.range == *def_range,
                            StrapJoin::Rail(l) => l.range == *def_range,
                            StrapJoin::Via(_) => false,
                        })
                    })
                    .and_then(|strap| p.ix.strap_line(strap))
            }
        }
        JoinEndpoint::ContactSet(set) => Some(set.of.band),
        JoinEndpoint::Gate { of, .. } => Some(of.band),
    }
}

/// Marks the ends of a column's pin piece, by the access that `interface(...)`
/// exports: of the whole column or a run at an end, the column's two ends; of
/// an edge part, that edge and the join nearest it; of
/// `between_joins(c, a, b)`, its joins on the two lines.
fn column_pin_ends(p: &mut Points, id: Id, frame: usize) {
    let v = p.ix.variant;
    let column = v.column(id);
    let access = v.interface_access_for(id);
    if access.is_empty() {
        return;
    }
    // Its joins on its frame's lines, top to bottom.
    let mut joins: Vec<(usize, Id)> =
        p.ix.landings
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|(line, ..)| match p.height(*line) {
                Some((f, at)) if f == frame => Some((at, *line)),
                _ => None,
            })
            .collect();
    joins.sort();
    joins.dedup();
    let key = |line: Id| (Line::Line(line), Place::Column(id));
    let edge = |e: Edge| (Line::Edge(e), Place::Column(id));
    let mut ends = Vec::new();
    let push_whole = |ends: &mut Vec<Key>| {
        for (e, nearest) in [(Edge::Top, joins.first()), (Edge::Bottom, joins.last())] {
            if column.to.contains(&e) {
                ends.push(edge(e));
            } else if let Some(&(_, line)) = nearest {
                ends.push(key(line));
            }
        }
    };
    let push_edge = |ends: &mut Vec<Key>, e: Edge| {
        ends.push(edge(e));
        let nearest = if e == Edge::Top {
            joins.first()
        } else {
            joins.last()
        };
        ends.extend(nearest.map(|&(_, line)| key(line)));
    };
    for expr in access {
        match expr {
            AccessExpr::Run { .. } | AccessExpr::RunAtEnd { .. } => push_whole(&mut ends),
            AccessExpr::EdgePart { edge: e, .. } => push_edge(&mut ends, *e),
            AccessExpr::BetweenJoins { first, last, .. } => {
                for ep in [first.as_ref(), last.as_ref()] {
                    if let Some(line) = column_endpoint_line(p, ep) {
                        ends.push(key(line));
                    }
                }
            }
            _ => {}
        }
    }
    for end in ends {
        p.pin_end(&end);
    }
}

/// Resolved `(device, terminal)` identities carried by `(of, net, gate)` on
/// `of.band`, narrowed by non-pin `PinFilter`s where present.
/// Resolves the `(device, terminal)` pairs of a contact or gate set on `of`
/// carrying `net`, applying any whole-port `only`/`without` filter.
pub(crate) fn resolved_contact_devices(
    v: &Variant,
    facts: &Facts,
    of: Of,
    net: &str,
    gate: bool,
    pins: Option<&PinFilter>,
) -> BTreeSet<(String, String)> {
    let (pattern, contacts, dummies): (&Pattern, &[&str], i64) = match &v.thing(of.band).def {
        Def::Row(row) => (&row.pattern, &["d", "s"], row.dummies),
        Def::Resistors(r) => (&r.pattern, &["a", "b"], 0),
        Def::Capacitors(c) => (&c.pattern, &["a", "b"], 0),
        Def::CapacitorUnits(u) => (&u.pattern, &["a", "b"], 0),
        Def::Diodes(d) => (&d.pattern, &["a", "c"], 0),
        Def::Cells(c) => (&c.pattern, &[], 0),
        _ => return BTreeSet::new(),
    };
    let is_row = matches!(v.thing(of.band).def, Def::Row(_));
    let is_diode = matches!(v.thing(of.band).def, Def::Diodes(_));
    let is_cells = matches!(v.thing(of.band).def, Def::Cells(_));
    let mut out = BTreeSet::new();
    if let Def::Cells(c) = &v.thing(of.band).def
        && let Some(subcell) = &c.subcell
        && c.exports.iter().any(|e| e == net)
    {
        out.insert((subcell.clone(), net.to_string()));
    }
    for device in pattern.half(of.half) {
        if is_cells {
            if let Some(d) = facts.devices.get(device.as_str()) {
                for (term, tnet) in &d.terminals {
                    if tnet == net {
                        out.insert((device.clone(), term.clone()));
                    }
                }
            } else if let Def::Cells(c) = &v.thing(of.band).def
                && c.exports.iter().any(|e| e == net)
            {
                out.insert((device.clone(), net.to_string()));
            }
            continue;
        }
        let Some(d) = facts.devices.get(device.as_str()).map(|d| &d.terminals) else {
            continue;
        };
        if gate {
            if is_row {
                if d.get("g").is_some_and(|n| n == net) {
                    out.insert((device.clone(), "g".to_string()));
                }
                if dummies > 0 && d.get("b").is_some_and(|n| n == net) {
                    out.insert((device.clone(), "b".to_string()));
                }
            }
        } else {
            let body = if is_diode { facts.body(device) } else { None };
            for &t in contacts {
                if Some(t) != body && d.get(t).is_some_and(|n| n == net) {
                    out.insert((device.clone(), t.to_string()));
                }
            }
        }
    }
    if let Some(filter) = pins {
        match filter.kind {
            PinFilterKind::Only => {
                let allowed: BTreeSet<(&str, &str)> = filter
                    .pins
                    .iter()
                    .map(|e| (e.device.as_str(), e.terminal.as_str()))
                    .collect();
                out.retain(|(d, t)| allowed.contains(&(d.as_str(), t.as_str())));
            }
            PinFilterKind::Without => {
                let blocked: BTreeSet<(&str, &str)> = filter
                    .pins
                    .iter()
                    .filter(|e| e.pin_key.is_none())
                    .map(|e| (e.device.as_str(), e.terminal.as_str()))
                    .collect();
                out.retain(|(d, t)| !blocked.contains(&(d.as_str(), t.as_str())));
            }
            PinFilterKind::Key => {}
        }
    }
    out
}

/// Pin-level selection of one `PinFilter` on a specific `(device, terminal)`,
/// ignoring source spans.
pub(crate) enum PinSelection<'a> {
    All,
    Empty,
    OnlyKeys(BTreeSet<&'a str>),
    ExceptKeys(BTreeSet<&'a str>),
}

pub(crate) fn pin_selection_on<'a>(
    filter: &'a PinFilter,
    dev: &str,
    term: &str,
) -> PinSelection<'a> {
    match filter.kind {
        PinFilterKind::Only => {
            let mut keys = BTreeSet::new();
            for entry in &filter.pins {
                if entry.device == dev && entry.terminal == term {
                    match &entry.pin_key {
                        None => return PinSelection::All,
                        Some(k) => {
                            keys.insert(k.value.as_str());
                        }
                    }
                }
            }
            if keys.is_empty() {
                PinSelection::Empty
            } else {
                PinSelection::OnlyKeys(keys)
            }
        }
        PinFilterKind::Without => {
            let mut keys = BTreeSet::new();
            for entry in &filter.pins {
                if entry.device == dev && entry.terminal == term {
                    match &entry.pin_key {
                        None => return PinSelection::Empty,
                        Some(k) => {
                            keys.insert(k.value.as_str());
                        }
                    }
                }
            }
            if keys.is_empty() {
                PinSelection::All
            } else {
                PinSelection::ExceptKeys(keys)
            }
        }
        PinFilterKind::Key => {
            PinSelection::OnlyKeys(filter.key.iter().map(|s| s.value.as_str()).collect())
        }
    }
}

fn pin_selections_overlap(a: &PinSelection<'_>, b: &PinSelection<'_>) -> bool {
    match (a, b) {
        (PinSelection::Empty, _) | (_, PinSelection::Empty) => false,
        (PinSelection::All, PinSelection::OnlyKeys(k))
        | (PinSelection::OnlyKeys(k), PinSelection::All) => !k.is_empty(),
        (PinSelection::All, _) | (_, PinSelection::All) => true,
        (PinSelection::OnlyKeys(x), PinSelection::OnlyKeys(y)) => !x.is_disjoint(y),
        (PinSelection::OnlyKeys(x), PinSelection::ExceptKeys(y))
        | (PinSelection::ExceptKeys(y), PinSelection::OnlyKeys(x)) => !x.is_subset(y),
        (PinSelection::ExceptKeys(_), PinSelection::ExceptKeys(_)) => true,
    }
}

/// One symbolic endpoint of a slice of an ordered contact list of length `N`,
/// measured either from the inner end (`Inner(k) = k`) or from the outer end
/// (`Outer(k) = N - k`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartBound {
    Inner(i128),
    Outer(i128),
}

impl PartBound {
    /// Strict ordering for every valid list length `N` strictly larger than
    /// the combined inner and outer offsets.
    fn lt_asymptotic(self, other: Self) -> bool {
        match (self, other) {
            (PartBound::Inner(a), PartBound::Inner(b)) => a < b,
            (PartBound::Inner(_), PartBound::Outer(_)) => true,
            (PartBound::Outer(_), PartBound::Inner(_)) => false,
            (PartBound::Outer(a), PartBound::Outer(b)) => a > b,
        }
    }

    fn shift_toward_outer(self, delta: i128) -> Self {
        match self {
            PartBound::Inner(k) => PartBound::Inner(k + delta),
            PartBound::Outer(k) => PartBound::Outer(k - delta),
        }
    }

    fn shift_toward_inner(self, delta: i128) -> Self {
        match self {
            PartBound::Inner(k) => PartBound::Inner(k - delta),
            PartBound::Outer(k) => PartBound::Outer(k + delta),
        }
    }
}

/// Evaluates nested `inner`/`outer` [`Part`] operations into the symbolic
/// half-open slice `[lo, hi)` they select from a list of contacts, or `None`
/// if the composition is provably empty/invalid.
pub(crate) fn eval_part_slice(parts: &[Part]) -> Option<(PartBound, PartBound)> {
    let mut lo = PartBound::Inner(0);
    let mut hi = PartBound::Outer(0);
    for part in parts {
        let n = i128::from(part.n);
        if n == 0 {
            return None;
        }
        match (part.end, n > 0) {
            (PartEnd::Inner, true) => {
                let next_hi = lo.shift_toward_outer(n);
                if hi.lt_asymptotic(next_hi) {
                    return None;
                }
                hi = next_hi;
            }
            (PartEnd::Outer, true) => {
                let next_lo = hi.shift_toward_inner(n);
                if next_lo.lt_asymptotic(lo) {
                    return None;
                }
                lo = next_lo;
            }
            (PartEnd::Inner, false) => {
                let next_hi = hi.shift_toward_inner(-n);
                if !lo.lt_asymptotic(next_hi) {
                    return None;
                }
                hi = next_hi;
            }
            (PartEnd::Outer, false) => {
                let next_lo = lo.shift_toward_outer(-n);
                if !next_lo.lt_asymptotic(hi) {
                    return None;
                }
                lo = next_lo;
            }
        }
    }
    lo.lt_asymptotic(hi).then_some((lo, hi))
}

/// Whether two `inner`/`outer` part chains can select a common contact,
/// normalizing equivalent nestings such as `outer(S)` and `outer(outer(S))`.
fn parts_overlap(a: &[Part], b: &[Part]) -> bool {
    let (Some((lo_a, hi_a)), Some((lo_b, hi_b))) = (eval_part_slice(a), eval_part_slice(b)) else {
        return false;
    };
    lo_a.lt_asymptotic(hi_b) && lo_b.lt_asymptotic(hi_a)
}

/// Whether a written `contacts(...)` / `gate(...)` join on a wire or strap
/// resolves to any contact selected by a `between_joins` `contact_set(...)` or
/// `gate(...)` endpoint, comparing resolved contact identities and canonical
/// part/filter values without source spans.
#[allow(clippy::too_many_arguments)]
fn contact_selector_matches(
    p: &Points,
    join_of: Of,
    join_net: &str,
    gate: bool,
    join_parts: &[Part],
    join_pins: Option<&PinFilter>,
    ep_of: Of,
    ep_net: &str,
    ep_parts: &[Part],
    ep_pins: Option<&PinFilter>,
) -> bool {
    if join_of.band != ep_of.band || join_net != ep_net {
        return false;
    }
    if !parts_overlap(join_parts, ep_parts) {
        return false;
    }
    let join_devs =
        resolved_contact_devices(p.ix.variant, p.facts, join_of, join_net, gate, join_pins);
    let ep_devs = resolved_contact_devices(p.ix.variant, p.facts, ep_of, ep_net, gate, ep_pins);
    let common: Vec<&(String, String)> = join_devs.intersection(&ep_devs).collect();
    if common.is_empty() {
        return false;
    }
    let (Some(jf), Some(ef)) = (join_pins, ep_pins) else {
        return true;
    };
    common.iter().any(|(dev, term)| {
        let s1 = pin_selection_on(jf, dev, term);
        let s2 = pin_selection_on(ef, dev, term);
        pin_selections_overlap(&s1, &s2)
    })
}

fn wire_points(p: &mut Points, id: Id, wire: &Wire) {
    let v = p.ix.variant;
    let Some((f, _)) = p.height(wire.track) else {
        return;
    };
    let joins: Vec<&Join> = wire.joins.iter().flat_map(Item::joins).collect();
    let line = Line::Line(wire.track);
    let mut keys = Vec::new();
    let horizontal = horizontal(&wire.joins, &wire.sides, &wire.to, |join| match join {
        Join::Contacts(c) => Unit::Set(c.range),
        Join::Gate(g) => Unit::Set(g.range),
        Join::Via(via) => Unit::Column(*via),
        Join::End(..) => Unit::Other,
    });
    let is_set = |join: &Join| matches!(join, Join::Contacts(_) | Join::Gate(_));
    for (i, join) in joins.iter().enumerate() {
        let mut dirs = horizontal[i].clone();
        let on = format!("on {}", v.name(wire.track));
        let key = match join {
            Join::Via(via) => {
                let column = v.via(*via).column;
                dirs.extend(p.vertical(column, wire.track));
                let c = v.column(column);
                let key = (line, Place::Column(column));
                p.add(
                    key.clone(),
                    f,
                    &wire.net,
                    &[wire.layer.as_str(), c.layer.as_str()],
                    &dirs,
                    v.thing(*via).range,
                    || format!("{:?} at {} {on}", wire.net, v.name(column)),
                    Some(v.via(*via).cuts),
                );
                p.release(&key, Vec::new(), v.thing(*via).range);
                key
            }
            Join::Contacts(_) | Join::Gate(_) => {
                let (of, net, cuts, parts, filtered, range) = match join {
                    Join::Contacts(c) => {
                        (c.of, &c.net, c.cuts, &c.parts, c.pins.is_some(), c.range)
                    }
                    Join::Gate(g) => (g.of, &g.net, g.cuts, &g.parts, false, g.range),
                    _ => unreachable!("contacts or gate join"),
                };
                let gate = matches!(join, Join::Gate(_));
                let toward = p.toward(wire.track, of.band);
                dirs.extend(&toward);
                let what = format!("{:?} at {} {on}", wire.net, p.set_name(of, net, gate));
                let key = (
                    line,
                    Place::Set(Set {
                        of,
                        net: net.clone(),
                        gate,
                    }),
                );
                // A part's or pin-filtered join states its cuts of its subset
                // alone: a part's point holds them by the part, and a
                // pin-filtered join's per-via symmetry is checked by lowering.
                let whole = (parts.is_empty() && !filtered).then_some(cuts);
                // A cell's pin is on a layer of its child's, which the
                // front end doesn't know; a row's contact is on m1.
                let layers: Vec<&str> = if matches!(v.thing(of.band).def, Def::Cells(_)) {
                    vec![wire.layer.as_str()]
                } else {
                    vec![wire.layer.as_str(), "m1"]
                };
                p.add(
                    key.clone(),
                    f,
                    &wire.net,
                    &layers,
                    &dirs,
                    range,
                    || what,
                    whole,
                );
                let words = words(parts);
                if filtered && let Some(point) = p.points.get_mut(&key) {
                    point.filtered = true;
                }
                if !parts.is_empty()
                    && let Some(point) = p.points.get_mut(&key)
                {
                    point.parts.insert(words.clone(), (cuts, range));
                }
                if let Join::Gate(g) = join {
                    p.heads(&key, words.clone(), g.head_cuts, range);
                }
                if !filtered {
                    p.release(&key, words, range);
                }
                for dir in toward {
                    p.reach_row(of, net, gate, opposite(dir));
                }
                key
            }
            Join::End(side, range) => {
                let key = (line, Place::End(id, *side));
                p.add(
                    key.clone(),
                    f,
                    &wire.net,
                    &[wire.layer.as_str()],
                    &dirs,
                    *range,
                    || format!("the free end of a wire on {:?} {on}", wire.net),
                    None,
                );
                key
            }
        };
        keys.push(key);
    }
    let mut edges = Vec::new();
    for (edge, dir) in [(Edge::Left, Dir::Right), (Edge::Right, Dir::Left)] {
        if wire.to.contains(&edge) {
            let key = (line, Place::Edge(edge));
            p.add(
                key.clone(),
                f,
                &wire.net,
                &[wire.layer.as_str()],
                &[dir],
                v.thing(id).range,
                || {
                    format!(
                        "{:?} at the {edge} edge on {}",
                        wire.net,
                        v.name(wire.track)
                    )
                },
                None,
            );
            edges.push((edge, key));
        }
    }
    let ends = [Half::Left, Half::Right].map(|side| run_end(&wire.joins, side, is_set));
    for expr in v.interface_access_for(id) {
        match expr {
            AccessExpr::Run { .. } | AccessExpr::RunAtEnd { .. } => {
                pins(p, PinSpan::Whole, &keys, &ends, &edges, |_| None);
            }
            AccessExpr::EdgePart { edge, .. } => {
                pins(p, PinSpan::Edge(*edge), &keys, &ends, &edges, |_| None);
            }
            AccessExpr::BetweenJoins { first, last, .. } => {
                for ep in [first.as_ref(), last.as_ref()] {
                    for (i, join) in joins.iter().enumerate() {
                        let matched = match (ep, join) {
                            (JoinEndpoint::Thing(target, _), Join::Via(via)) => {
                                *target == *via || v.via(*via).column == *target
                            }
                            (JoinEndpoint::Thing(target, _), Join::Contacts(c)) => {
                                c.of.band == *target
                            }
                            (JoinEndpoint::Thing(target, _), Join::Gate(g)) => g.of.band == *target,
                            (JoinEndpoint::JoinLabel { def_range, .. }, Join::Contacts(c)) => {
                                c.range == *def_range
                            }
                            (JoinEndpoint::JoinLabel { def_range, .. }, Join::Gate(g)) => {
                                g.range == *def_range
                            }
                            (JoinEndpoint::ContactSet(set), Join::Contacts(c)) => {
                                contact_selector_matches(
                                    p,
                                    c.of,
                                    &c.net,
                                    false,
                                    &c.parts,
                                    c.pins.as_ref(),
                                    set.of,
                                    &set.net,
                                    &set.parts,
                                    set.pins.as_ref(),
                                )
                            }
                            (JoinEndpoint::Gate { of, net, parts, .. }, Join::Gate(g)) => {
                                contact_selector_matches(
                                    p, g.of, &g.net, true, &g.parts, None, *of, net, parts, None,
                                )
                            }
                            _ => false,
                        };
                        if matched {
                            p.pin_end(&keys[i].clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// What a join of a wire or a strap is to the directions along its line:
/// a set of contacts or gate straps, by its join's range; a column, by its via;
/// or another, a free end or a rail.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Set(Span),
    Column(Id),
    Other,
}

/// The directions along its line in which a wire's or a strap's metal leaves
/// each of its joins, held as `items` and `sides` say, in the order of its
/// joins, each join's kind `unit_of` it: toward what is held on that side of
/// it, and no other. A join leaves toward a column, an end or a rail that parts
/// the run on that side of it. A set leaves too toward a column of an `among`, or
/// one whose side is open, that stands on that side of it, and one of an
/// `among` whose column stands beyond another set, toward that set; such a
/// column toward the sets that it stands beyond, and the columns before it or
/// after it in its item. Contacts and gate straps that no column parts leave
/// toward each other in no direction, as the rows place them.
fn horizontal<J>(
    items: &[Item<J>],
    sides: &BTreeMap<Id, Sides>,
    to: &[Edge],
    unit_of: impl Fn(&J) -> Unit,
) -> Vec<Vec<Dir>> {
    let parts = |item: &Item<J>| match item {
        Item::One(join) => !matches!(unit_of(join), Unit::Set(_)),
        Item::Group(_) | Item::Open(_) => false,
    };
    let filled = |items: &[Item<J>]| items.iter().any(|item| !item.joins().is_empty());
    let sides_of = |join: &J| match unit_of(join) {
        Unit::Column(via) => sides.get(&via),
        _ => None,
    };
    let mut found: Vec<Vec<Dir>> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (before, after) = (&items[..i], &items[i + 1..]);
        let on_its_own = parts(item);
        // The columns of an item beside each other, in their order: an
        // `among`'s, or those whose sides are open, one after another.
        let open = |item: &Item<J>| matches!(item, Item::Open(_));
        let columns: Vec<usize> = (item.joins().iter().enumerate())
            .filter(|(_, j)| matches!(unit_of(j), Unit::Column(_)))
            .map(|(k, _)| k)
            .collect();
        for (k, join) in item.joins().iter().enumerate() {
            let mut left = to.contains(&Edge::Left) || before.iter().any(parts);
            let mut right = to.contains(&Edge::Right) || after.iter().any(parts);
            if on_its_own {
                left |= filled(before);
                right |= filled(after);
            }
            if let Unit::Set(range) = unit_of(join) {
                left |= sides.values().any(|s| s.left_of.contains(&range));
                right |= sides.values().any(|s| s.right_of.contains(&range));
                for of in item.joins().iter().filter_map(sides_of) {
                    left |= !of.right_of.is_empty();
                    right |= !of.left_of.is_empty();
                }
            } else if let Some(of) = sides_of(join) {
                left |= !of.right_of.is_empty();
                right |= !of.left_of.is_empty();
                left |= columns.first().is_some_and(|&c| c < k);
                right |= columns.last().is_some_and(|&c| c > k);
                if open(item) {
                    left |= before.last().is_some_and(open);
                    right |= after.first().is_some_and(open);
                }
            }
            let dirs = [(left, Dir::Left), (right, Dir::Right)];
            found.push(
                dirs.into_iter()
                    .filter(|(is, _)| *is)
                    .map(|(_, d)| d)
                    .collect(),
            );
        }
    }
    found
}

/// The joins, by their places among those of `items`, at which a run held so
/// may end on its `side`, `set` saying which are sets: the column, the rail or
/// the free end that is held there; else the outermost item's set, which stands
/// for those that the rows place there, and each column that stands among them,
/// an `among`'s or one whose side is open.
fn run_end<J>(items: &[Item<J>], side: Half, set: impl Fn(&J) -> bool) -> Vec<usize> {
    let mut at = 0;
    let mut placed: Vec<(usize, &Item<J>)> = Vec::new();
    for item in items.iter().filter(|item| !item.joins().is_empty()) {
        placed.push((at, item));
        at += item.joins().len();
    }
    if side == Half::Right {
        placed.reverse();
    }
    let mut found = Vec::new();
    let mut outermost = true;
    for (n, (start, item)) in placed.into_iter().enumerate() {
        let joins = item.joins();
        if matches!(item, Item::One(join) if !set(join)) {
            if n == 0 {
                found.push(start);
            }
            break;
        }
        let mut sets = (0..joins.len()).filter(|&k| set(&joins[k]));
        let own = match side {
            Half::Left => sets.next(),
            Half::Right => sets.next_back(),
        };
        if let Some(k) = own.filter(|_| outermost) {
            found.push(start + k);
            outermost = false;
        }
        let columns = (0..joins.len()).filter(|&k| !set(&joins[k]));
        found.extend(columns.map(|k| start + k));
    }
    found
}

/// Span of a horizontal run exported by an interface access expression.
enum PinSpan {
    Whole,
    Edge(Edge),
    Between(Id, Id),
}

/// Marks the ends of a pin piece of a run whose joins are `keys`, those at which
/// it may end `ends`, by their places, at its left end and at its right.
fn pins(
    p: &mut Points,
    pin: PinSpan,
    keys: &[Key],
    ends: &[Vec<usize>; 2],
    edges: &[(Edge, Key)],
    column: impl Fn(usize) -> Option<Id>,
) {
    let edge_key = |e: Edge| edges.iter().find(|(x, _)| *x == e).map(|(_, k)| k.clone());
    let near = |edge: Edge| -> Vec<Key> {
        let at = if edge == Edge::Left {
            &ends[0]
        } else {
            &ends[1]
        };
        at.iter().filter_map(|&k| keys.get(k).cloned()).collect()
    };
    let marked: Vec<Key> = match pin {
        PinSpan::Whole => [Edge::Left, Edge::Right]
            .into_iter()
            .flat_map(|edge| edge_key(edge).map_or_else(|| near(edge), |key| vec![key]))
            .collect(),
        PinSpan::Edge(edge) => edge_key(edge).into_iter().chain(near(edge)).collect(),
        PinSpan::Between(a, b) => (keys.iter().enumerate())
            .filter(|(i, _)| column(*i).is_some_and(|c| c == a || c == b))
            .map(|(_, key)| key.clone())
            .collect(),
    };
    for key in marked {
        p.pin_end(&key);
    }
}

fn rail_points(p: &mut Points, id: Id, rail: &Rail) {
    let v = p.ix.variant;
    let Some((f, _)) = p.height(id) else { return };
    let line = Line::Line(id);
    let mut keys = Vec::new();
    for join in &rail.joins {
        match join {
            RailJoin::Via(via) => {
                let column = v.via(*via).column;
                let mut dirs = vec![Dir::Left, Dir::Right];
                dirs.extend(p.vertical(column, id));
                let c = v.column(column);
                let key = (line, Place::Column(column));
                p.add(
                    key.clone(),
                    f,
                    &rail.net,
                    &["m1", c.layer.as_str()],
                    &dirs,
                    v.thing(*via).range,
                    || format!("{:?} at {} on {}", rail.net, v.name(column), v.name(id)),
                    Some(v.via(*via).cuts),
                );
                p.release(&key, Vec::new(), v.thing(*via).range);
                keys.push(key);
            }
            RailJoin::Contacts(_) | RailJoin::Gate(_) => {
                let (of, net, gate, cuts, range) = match join {
                    RailJoin::Contacts(c) => (c.of, &c.net, false, c.cuts, c.range),
                    RailJoin::Gate(g) => (g.of, &g.net, true, g.cuts, g.range),
                    RailJoin::Via(_) => unreachable!("matched above"),
                };
                let toward = p.toward(id, of.band);
                let mut dirs = vec![Dir::Left, Dir::Right];
                dirs.extend(&toward);
                let what = format!(
                    "{:?} at {} on {}",
                    rail.net,
                    p.set_name(of, net, gate),
                    v.name(id)
                );
                let key = (
                    line,
                    Place::Set(Set {
                        of,
                        net: net.clone(),
                        gate,
                    }),
                );
                p.add(
                    key.clone(),
                    f,
                    &rail.net,
                    &["m1"],
                    &dirs,
                    range,
                    || what,
                    Some(cuts),
                );
                if let RailJoin::Gate(g) = join {
                    p.heads(&key, Vec::new(), g.head_cuts, range);
                }
                for dir in toward {
                    p.reach_row(of, net, gate, opposite(dir));
                }
            }
        }
    }
    let mut edges = Vec::new();
    for (edge, dir) in [(Edge::Left, Dir::Right), (Edge::Right, Dir::Left)] {
        if rail.to.contains(&edge) {
            let key = (line, Place::Edge(edge));
            p.add(
                key.clone(),
                f,
                &rail.net,
                &["m1"],
                &[dir],
                v.thing(id).range,
                || format!("{:?} at the {edge} edge on {}", rail.net, v.name(id)),
                None,
            );
            edges.push((edge, key));
        }
    }
    let columns: Vec<Option<Id>> = rail
        .joins
        .iter()
        .filter_map(|j| match j {
            RailJoin::Via(via) => Some(Some(v.via(*via).column)),
            _ => None,
        })
        .collect();
    let rail_column = |i: usize| columns.get(i).copied().flatten();
    let ends = [vec![0], vec![keys.len().saturating_sub(1)]];
    for expr in v.interface_access_for(id) {
        match expr {
            AccessExpr::Run { .. } => {
                pins(p, PinSpan::Whole, &keys, &ends, &edges, rail_column);
            }
            AccessExpr::EdgePart { edge, .. } => {
                pins(p, PinSpan::Edge(*edge), &keys, &ends, &edges, rail_column);
            }
            AccessExpr::RunAtEnd { edge, .. } => {
                if let Some((_, key)) = edges.iter().find(|(e, _)| e == edge) {
                    p.pin_end(&key.clone());
                }
            }
            AccessExpr::BetweenJoins { first, last, .. } => {
                let col_of = |ep: &JoinEndpoint| match ep {
                    JoinEndpoint::Thing(target, _) => match &v.thing(*target).def {
                        Def::Column(_) => Some(*target),
                        Def::Via(via) => Some(via.column),
                        _ => None,
                    },
                    _ => None,
                };
                if let (Some(a), Some(b)) = (col_of(first), col_of(last)) {
                    pins(p, PinSpan::Between(a, b), &keys, &ends, &edges, rail_column);
                }
            }
            _ => {}
        }
    }
}

/// The point of a row's set of contacts, or of gate straps, on the row's
/// own line.
fn set_key(of: Of, net: &str, gate: bool) -> Key {
    (
        Line::Line(of.band),
        Place::Set(Set {
            of,
            net: net.to_string(),
            gate,
        }),
    )
}

/// A part's words and counts, innermost first; none for a whole set.
fn words(parts: &[Part]) -> Words {
    parts.iter().map(|part| (part.end, part.n)).collect()
}

/// The points of `strap`: its sets', in each half of a row with halves, its
/// columns' on its line, and its landings' at its rails' ends.
fn strap_keys(p: &Points, strap: &Strap) -> BTreeSet<Key> {
    let v = p.ix.variant;
    let line = p.ix.strap_line(strap);
    let mut keys = BTreeSet::new();
    for (k, join) in strap.joins.iter().flat_map(Item::joins).enumerate() {
        match join {
            StrapJoin::Contacts(c) => {
                keys.extend(
                    p.row_sets(c.of)
                        .into_iter()
                        .map(|of| set_key(of, &c.net, false)),
                );
            }
            StrapJoin::Gate(g) => {
                keys.extend(
                    p.row_sets(g.of)
                        .into_iter()
                        .map(|of| set_key(of, &g.net, true)),
                );
            }
            StrapJoin::Via(via) => {
                if let Some(line) = line {
                    keys.insert((Line::Line(line), Place::Column(v.via(*via).column)));
                }
            }
            StrapJoin::Rail(Landing { rail, .. }) => {
                if let Some(side) = strap.landing_end(k) {
                    keys.insert((Line::Line(*rail), Place::RailEnd(*rail, side)));
                }
            }
        }
    }
    keys
}

/// A strap and its image under `s` are as wide as each other, each as
/// drawn, as a column and its image are (`widths_alike`): its own `width`,
/// else that of a `width` statement that sizes its net on the layer of its
/// pieces, else that layer's least. Two straps of which neither states a
/// `width`, on one layer, are left to the checks of `width`.
fn strap_widths_alike(
    v: &Variant,
    facts: &Facts,
    s: &Symmetry,
    a: &Strap,
    b: &Strap,
) -> Option<Diagnostic> {
    if a.width.is_none() && b.width.is_none() && a.pieces_layer() == b.pieces_layer() {
        return None;
    }
    let width = |strap: &Strap| {
        let layer = strap.pieces_layer();
        // A `width` statement sizes the metals from m2 up.
        let routed = facts.pdk.metals.iter().skip(1).any(|m| m == layer);
        let stated = v
            .statements
            .iter()
            .find_map(|statement| match &statement.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } if routed
                    && nets.contains(&strap.net)
                    && layers.as_ref().is_none_or(|l| l.iter().any(|x| x == layer)) =>
                {
                    Some(*value)
                }
                _ => None,
            });
        strap
            .width
            .or(stated)
            .or_else(|| facts.pdk.min_widths.get(layer).copied())
    };
    let say = |strap: &Strap| match width(strap) {
        Some(nm) => format!("{nm} nm wide"),
        None => "of its layer's least width".to_string(),
    };
    (width(a) != width(b)).then(|| {
        Diagnostic::new(
            a.range,
            format!(
                "this strap on {:?} is {}, where its image under {}, the strap on {:?}, is {}: a \
                 strap and its image are as wide as each other",
                a.net,
                say(a),
                s.kind.word(),
                b.net,
                say(b)
            ),
        )
    })
}

fn strap_points(p: &mut Points, strap: &Strap) {
    let v = p.ix.variant;
    let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
    // A strap that is a pin and stands along no line, one above the other,
    // a diode or on one terminal alone, is a pin at each of its sets, which
    // so has as image only a set where a pin ends too.
    let along = !Index::vertical(strap)
        && !(joins
            .iter()
            .all(|j| matches!(j, StrapJoin::Contacts(_) | StrapJoin::Gate(_)))
            && (joins.len() == 1 || joins.iter().any(|j| matches!(j, StrapJoin::Gate(_)))));
    if !along {
        let mark_all = |p: &mut Points| {
            for join in &joins {
                let (of, net, gate) = match join {
                    StrapJoin::Contacts(c) => (c.of, &c.net, false),
                    StrapJoin::Gate(g) => (g.of, &g.net, true),
                    _ => continue,
                };
                for of in p.row_sets(of) {
                    p.pin_end(&set_key(of, net, gate));
                }
            }
        };
        if let Some(strap_id) = v.strap_id(strap) {
            for expr in v.interface_access_for(strap_id) {
                match expr {
                    AccessExpr::Run { .. } => mark_all(p),
                    AccessExpr::BetweenJoins { first, last, .. } => {
                        for ep in [first.as_ref(), last.as_ref()] {
                            for join in &joins {
                                let matched = match (ep, join) {
                                    (JoinEndpoint::Thing(target, _), StrapJoin::Contacts(c))
                                        if c.of.band == *target =>
                                    {
                                        Some((c.of, &c.net, false))
                                    }
                                    (JoinEndpoint::Thing(target, _), StrapJoin::Gate(g))
                                        if g.of.band == *target =>
                                    {
                                        Some((g.of, &g.net, true))
                                    }
                                    (
                                        JoinEndpoint::JoinLabel { def_range, .. },
                                        StrapJoin::Contacts(c),
                                    ) if c.range == *def_range => Some((c.of, &c.net, false)),
                                    (
                                        JoinEndpoint::JoinLabel { def_range, .. },
                                        StrapJoin::Gate(g),
                                    ) if g.range == *def_range => Some((g.of, &g.net, true)),
                                    (JoinEndpoint::ContactSet(set), StrapJoin::Contacts(c))
                                        if contact_selector_matches(
                                            p,
                                            c.of,
                                            &c.net,
                                            false,
                                            &c.parts,
                                            c.pins.as_ref(),
                                            set.of,
                                            &set.net,
                                            &set.parts,
                                            set.pins.as_ref(),
                                        ) =>
                                    {
                                        let target_of =
                                            if c.of.half.is_some() { c.of } else { set.of };
                                        Some((target_of, &c.net, false))
                                    }
                                    (
                                        JoinEndpoint::Gate { of, net, parts, .. },
                                        StrapJoin::Gate(g),
                                    ) if contact_selector_matches(
                                        p, g.of, &g.net, true, &g.parts, None, *of, net, parts,
                                        None,
                                    ) =>
                                    {
                                        let target_of =
                                            if g.of.half.is_some() { g.of } else { *of };
                                        Some((target_of, &g.net, true))
                                    }
                                    _ => None,
                                };
                                if let Some((of, net, gate)) = matched {
                                    for of in p.row_sets(of) {
                                        p.pin_end(&set_key(of, net, gate));
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    // A strap's join on contacts or gate straps makes a via at each, in its
    // row, whatever the strap's line: a `no_end_pads` that names it releases
    // them at the set's point, whose image's join it compares; and a gate
    // join's `head_cuts` states its heads there, on every strap, one that
    // stands along no line, upright or a diode's, among them.
    for join in &joins {
        let (of, net, gate, parts, filtered, range) = match join {
            StrapJoin::Contacts(c) => (c.of, &c.net, false, &c.parts, c.pins.is_some(), c.range),
            StrapJoin::Gate(g) => (g.of, &g.net, true, &g.parts, false, g.range),
            _ => continue,
        };
        for of in p.row_sets(of) {
            let key = set_key(of, net, gate);
            if filtered {
                if let Some(point) = p.points.get_mut(&key) {
                    point.filtered = true;
                }
            } else {
                p.release(&key, words(parts), range);
            }
            if let StrapJoin::Gate(g) = join {
                p.heads(&key, words(parts), g.head_cuts, range);
            }
        }
    }
    if Index::vertical(strap) {
        // Its joins row by row, upper first, as it is written: each set of
        // a row, whatever its place among the row's joins, its halves named
        // in either order, has metal toward the row above, where there is
        // one, and toward the row below, and holds the strap's layer, so
        // that two straps on two layers, whose vias differ, aren't images.
        let mut rows: Vec<Vec<(Of, &String, bool)>> = Vec::new();
        for join in &joins {
            let set = match join {
                StrapJoin::Contacts(c) => (c.of, &c.net, false),
                StrapJoin::Gate(g) => (g.of, &g.net, true),
                _ => continue,
            };
            match rows.last_mut() {
                Some(row) if row[0].0.band == set.0.band => row.push(set),
                _ => rows.push(vec![set]),
            }
        }
        let count = rows.len();
        for (i, row) in rows.into_iter().enumerate() {
            for (of, net, gate) in row {
                if i > 0 {
                    p.reach_row_on(of, net, gate, Dir::Up, Some(&strap.layer));
                }
                if i + 1 < count {
                    p.reach_row_on(of, net, gate, Dir::Down, Some(&strap.layer));
                }
            }
        }
        return;
    }
    // A strap of one row's contacts and gate straps alone, a diode
    // connection, joins them in the row, along no line.
    if joins
        .iter()
        .all(|j| matches!(j, StrapJoin::Contacts(_) | StrapJoin::Gate(_)))
        && joins.iter().any(|j| matches!(j, StrapJoin::Gate(_)))
    {
        return;
    }
    let Some(line) = p.ix.strap_line(strap) else {
        return;
    };
    let Some((f, _)) = p.height(line) else { return };
    // Its directions along its line as a wire's are read.
    let horizontal = horizontal(&strap.joins, &strap.sides, &[], |join| match join {
        StrapJoin::Contacts(c) => Unit::Set(c.range),
        StrapJoin::Gate(g) => Unit::Set(g.range),
        StrapJoin::Via(via) => Unit::Column(*via),
        StrapJoin::Rail(_) => Unit::Other,
    });
    // Each join's point, by its place among the joins, whose first and
    // last, or whose two columns, a pin ends at.
    let mut keys: Vec<(usize, Key)> = Vec::new();
    for (i, join) in joins.iter().enumerate() {
        let mut dirs = horizontal[i].clone();
        match join {
            StrapJoin::Rail(Landing { rail, cuts, range }) => {
                // The front end refuses a landing that has no end.
                let Some(side) = strap.landing_end(i) else {
                    continue;
                };
                let word = if side == Half::Left { "left" } else { "right" };
                let key = (Line::Line(*rail), Place::RailEnd(*rail, side));
                p.add(
                    key.clone(),
                    f,
                    &strap.net,
                    &[strap.layer.as_str(), "m1"],
                    &dirs,
                    strap.range,
                    || format!("{:?} at {}'s {word} end", strap.net, v.name(*rail)),
                    Some(*cuts),
                );
                p.release(&key, Vec::new(), *range);
                keys.push((i, key));
            }
            StrapJoin::Via(via) => {
                let column = v.via(*via).column;
                dirs.extend(p.vertical(column, line));
                let c = v.column(column);
                let key = (Line::Line(line), Place::Column(column));
                p.add(
                    key.clone(),
                    f,
                    &strap.net,
                    &[strap.layer.as_str(), c.layer.as_str()],
                    &dirs,
                    v.thing(*via).range,
                    || format!("{:?} at {} on {}", strap.net, v.name(column), v.name(line)),
                    Some(v.via(*via).cuts),
                );
                p.release(&key, Vec::new(), v.thing(*via).range);
                keys.push((i, key));
            }
            StrapJoin::Contacts(c) => {
                for of in p.row_sets(c.of) {
                    let key = set_key(of, &c.net, false);
                    if let Some(point) = p.points.get_mut(&key) {
                        point.dirs.extend(&dirs);
                        point.layers.insert(strap.layer.clone());
                    }
                }
                keys.push((i, set_key(c.of, &c.net, false)));
            }
            StrapJoin::Gate(g) => keys.push((i, set_key(g.of, &g.net, true))),
        }
    }
    // Its pin's ends, as a wire's ([`run_end`]), and a whole row's set of a row
    // with halves its left half's at the left end and its right half's at the
    // right, as those are the points that the row's halves have; of
    // `between_joins(s, a, b)` its joins that the two name.
    let is_set = |join: &StrapJoin| matches!(join, StrapJoin::Contacts(_) | StrapJoin::Gate(_));
    let end_of = |side: Half| -> Vec<Key> {
        let of_set = |of: Of, net: &str, gate: bool| {
            let sets = p.row_sets(of);
            let of = match side {
                Half::Left => sets.first(),
                Half::Right => sets.last(),
            };
            of.map(|&of| set_key(of, net, gate))
        };
        (run_end(&strap.joins, side, is_set).into_iter())
            .filter_map(|i| match joins[i] {
                StrapJoin::Contacts(c) => of_set(c.of, &c.net, false),
                StrapJoin::Gate(g) => of_set(g.of, &g.net, true),
                _ => (keys.iter())
                    .find(|(k, _)| *k == i)
                    .map(|(_, key)| key.clone()),
            })
            .collect()
    };
    let mut ends: Vec<Key> = Vec::new();
    if let Some(strap_id) = v.strap_id(strap) {
        for expr in v.interface_access_for(strap_id) {
            match expr {
                AccessExpr::Run { .. } => {
                    ends.extend(end_of(Half::Left));
                    ends.extend(end_of(Half::Right));
                }
                AccessExpr::BetweenJoins { first, last, .. } => {
                    for ep in [first.as_ref(), last.as_ref()] {
                        for (i, key) in &keys {
                            match (ep, joins[*i]) {
                                (JoinEndpoint::Thing(target, _), StrapJoin::Via(via))
                                    if *target == *via || v.via(*via).column == *target =>
                                {
                                    ends.push(key.clone());
                                }
                                (JoinEndpoint::Thing(target, _), StrapJoin::Rail(l))
                                    if l.rail == *target =>
                                {
                                    ends.push(key.clone());
                                }
                                (JoinEndpoint::Thing(target, _), StrapJoin::Contacts(c))
                                    if c.of.band == *target =>
                                {
                                    for of in p.row_sets(c.of) {
                                        ends.push(set_key(of, &c.net, false));
                                    }
                                }
                                (JoinEndpoint::Thing(target, _), StrapJoin::Gate(g))
                                    if g.of.band == *target =>
                                {
                                    for of in p.row_sets(g.of) {
                                        ends.push(set_key(of, &g.net, true));
                                    }
                                }
                                (
                                    JoinEndpoint::JoinLabel { def_range, .. },
                                    StrapJoin::Contacts(c),
                                ) if c.range == *def_range => {
                                    for of in p.row_sets(c.of) {
                                        ends.push(set_key(of, &c.net, false));
                                    }
                                }
                                (JoinEndpoint::JoinLabel { def_range, .. }, StrapJoin::Gate(g))
                                    if g.range == *def_range =>
                                {
                                    for of in p.row_sets(g.of) {
                                        ends.push(set_key(of, &g.net, true));
                                    }
                                }
                                (JoinEndpoint::JoinLabel { def_range, .. }, StrapJoin::Rail(l))
                                    if l.range == *def_range =>
                                {
                                    ends.push(key.clone());
                                }
                                (JoinEndpoint::ContactSet(set), StrapJoin::Contacts(c))
                                    if contact_selector_matches(
                                        p,
                                        c.of,
                                        &c.net,
                                        false,
                                        &c.parts,
                                        c.pins.as_ref(),
                                        set.of,
                                        &set.net,
                                        &set.parts,
                                        set.pins.as_ref(),
                                    ) =>
                                {
                                    let target_of = if c.of.half.is_some() { c.of } else { set.of };
                                    for of in p.row_sets(target_of) {
                                        ends.push(set_key(of, &c.net, false));
                                    }
                                }
                                (JoinEndpoint::Gate { of, net, parts, .. }, StrapJoin::Gate(g))
                                    if contact_selector_matches(
                                        p, g.of, &g.net, true, &g.parts, None, *of, net, parts,
                                        None,
                                    ) =>
                                {
                                    let target_of = if g.of.half.is_some() { g.of } else { *of };
                                    for of in p.row_sets(target_of) {
                                        ends.push(set_key(of, &g.net, true));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    for key in ends {
        p.pin_end(&key);
    }
}

/// A statement's images of the lines between its `first` and `last`: each
/// line in range, and its image where it has one.
fn line_images(ix: &Index, frame: usize, s: &Symmetry) -> BTreeMap<Line, Option<Line>> {
    line_images_in(ix.variant, &ix.lines[frame], |id| ix.height(id), frame, s)
}

/// [`line_images`] over `lines` of `frame`, with line lookup `height`.
fn line_images_in(
    v: &Variant,
    lines: &[Id],
    height: impl Fn(Id) -> Option<(usize, usize)>,
    frame: usize,
    s: &Symmetry,
) -> BTreeMap<Line, Option<Line>> {
    // A frame with no lines in the variant, as every row under a `when`
    // that fails, has none to compare but the cell's edges, where its
    // columns may end, which a statement without `within` compares.
    if lines.is_empty() {
        if s.within.is_some() {
            return BTreeMap::new();
        }
        let (top, bottom) = (Line::Edge(Edge::Top), Line::Edge(Edge::Bottom));
        return if s.kind.swaps_y() {
            BTreeMap::from([(top, Some(bottom)), (bottom, Some(top))])
        } else {
            BTreeMap::from([(top, Some(top)), (bottom, Some(bottom))])
        };
    }
    let (lo, hi) = match s.within {
        Some((first, last)) => {
            let (Some((f1, a)), Some((f2, b))) = (height(first), height(last)) else {
                return BTreeMap::new();
            };
            if f1 != frame || f2 != frame {
                return BTreeMap::new();
            }
            let (first, last, a, b) = if a <= b {
                (first, last, a, b)
            } else {
                (last, first, b, a)
            };
            // A row's own tracks go with it, a row of cells' too, and under
            // a `mirror_y`, or a `half_turn` without `about`, an outer body
            // rail of a row of resistors goes with it so paired resistor rows
            // keep their outer body rails in range.
            let pictures_resistors = match s.kind {
                SymmetryKind::MirrorY => true,
                SymmetryKind::HalfTurn => s.about.is_none(),
                SymmetryKind::MirrorX => false,
            };
            let above = match &v.thing(first).def {
                Def::Row(row) => row.above.len(),
                Def::Cells(c) => c.above.len(),
                Def::Resistors(r) if pictures_resistors && r.tap == Side::Up => 1,
                _ => 0,
            };
            let below = match &v.thing(last).def {
                Def::Row(row) => row.below.len(),
                Def::Cells(c) => c.below.len(),
                Def::Resistors(r) if pictures_resistors && r.tap == Side::Down => 1,
                _ => 0,
            };
            (a.saturating_sub(above), (b + below).min(lines.len() - 1))
        }
        None => (0, lines.len().saturating_sub(1)),
    };
    let range: Vec<Id> = lines[lo..=hi].to_vec();
    let mut images: BTreeMap<Line, Option<Line>> =
        range.iter().map(|&l| (Line::Line(l), None)).collect();
    if s.within.is_none() {
        for edge in [Edge::Top, Edge::Bottom] {
            images.insert(Line::Edge(edge), None);
        }
    }
    if !s.kind.swaps_y() {
        for (line, image) in images.iter_mut() {
            *image = Some(*line);
        }
        return images;
    }
    if s.within.is_none() {
        images.insert(Line::Edge(Edge::Top), Some(Line::Edge(Edge::Bottom)));
        images.insert(Line::Edge(Edge::Bottom), Some(Line::Edge(Edge::Top)));
    }
    let pair = |a: Id, b: Id, images: &mut BTreeMap<Line, Option<Line>>| {
        images.insert(Line::Line(a), Some(Line::Line(b)));
        images.insert(Line::Line(b), Some(Line::Line(a)));
    };
    // The bands in range, and the channels: the tracks in `rows` before the
    // first band, between each two, and after the last.
    let is_band = |id: Id| !matches!(v.thing(id).def, Def::Track(_));
    let own = |id: Id| matches!(&v.thing(id).def, Def::Track(t) if t.row.is_some());
    let bands: Vec<Id> = range.iter().copied().filter(|&l| is_band(l)).collect();
    let mut channels: Vec<Vec<Id>> = vec![Vec::new()];
    for &line in &range {
        if is_band(line) {
            channels.push(Vec::new());
        } else if !own(line) {
            channels.last_mut().expect("a channel").push(line);
        }
    }
    let n = bands.len();
    for i in 0..n {
        let (a, b) = (bands[i], bands[n - 1 - i]);
        pair(a, b, &mut images);
        // A row's `above`, counted from the row outward, with its
        // partner's `below`, a row of cells' too.
        if let (Some((above, _)), Some((_, below))) = (own_tracks(v, a), own_tracks(v, b)) {
            for (x, y) in above.iter().rev().zip(below) {
                pair(*x, *y, &mut images);
            }
        }
    }
    // Channels pair in reverse, their tracks top with bottom, inward.
    let count = channels.len();
    for i in 0..count {
        let j = count - 1 - i;
        if i > j {
            break;
        }
        let (c, d) = (&channels[i], &channels[j]);
        if i == j
            && let Some(about) = s.about_track
            && let Some(at) = c.iter().position(|&t| t == about)
        {
            pair(about, about, &mut images);
            for (x, y) in c[..at].iter().rev().zip(&c[at + 1..]) {
                pair(*x, *y, &mut images);
            }
            continue;
        }
        for (x, y) in c.iter().zip(d.iter().rev()) {
            pair(*x, *y, &mut images);
        }
    }
    images
}

/// What [`check`] finds: the points that the statements that compare them
/// give no image, the diagnostics of free ends without an image and of vias
/// whose images say other cuts, and what it judges of each statement, frame
/// by frame in the order of `Variant::frames`, each frame's in the order of
/// its `symmetry`.
pub(crate) struct Checked {
    pub unpaired: Vec<Unpaired>,
    pub diagnostics: Vec<Diagnostic>,
    pub judged: Vec<Vec<Judged>>,
}

/// Checks the variant's symmetry statements, and judges each.
pub(crate) fn check(variant: &Variant, facts: &Facts) -> Checked {
    let ix = Index::new(variant, facts);
    check_points(&ix, facts)
}

fn point(key: &Key) -> Point {
    Point {
        line: key.0,
        place: key.1.clone(),
    }
}

/// Of a point and its image under `s`, where one is a set that a wire
/// takes in parts, a diagnostic at each join of `point`'s that states cuts
/// that its image doesn't state alike. Under a statement that turns about
/// the frame's axis, or `mirror_y`, which turns none, a part's image is the
/// image set's part of the same words and counts, as both count from the
/// axis (stick_format.md, "Symmetry"), whose join states the same cuts; a
/// set's join whole has as image a join whole. Under a `half_turn` about
/// two sets, whose centre may stand off the axis, the text can't say which
/// part is a part's image, and the expansion pairs their contacts by their
/// places alone.
fn part_cuts(
    s: &Symmetry,
    point: &Found,
    other: &Found,
    say: impl Fn(Option<Cuts>) -> String,
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if s.about.is_some()
        || point.filtered
        || other.filtered
        || (point.parts.is_empty() && other.parts.is_empty())
    {
        return found;
    }
    let image = |words: &Words| -> String {
        if words.is_empty() {
            return "the set whole".to_string();
        }
        let named = words.iter().fold("S".to_string(), |set, (end, n)| {
            format!("{}({set}, {n})", end.word())
        });
        format!("the part `{named}`")
    };
    // The whole set's join, where one states cuts, against the image's.
    if let Some(Some(cuts)) = point.cuts
        && !other.parts.is_empty()
    {
        found.push(Diagnostic::new(
            point.range,
            format!(
                "this join states {} of the whole set, where its image under {}, {}, is joined \
                 in parts: a via and its image say the same, and a set's image is joined alike",
                say(Some(cuts)),
                s.kind.word(),
                other.what
            ),
        ));
    }
    for (words, (cuts, range)) in &point.parts {
        if cuts.is_none() {
            continue;
        }
        let theirs = other.parts.get(words).map(|(c, _)| *c);
        if theirs == Some(*cuts) {
            continue;
        }
        let stated = match theirs {
            Some(c) => format!("whose join of {} states {}", image(words), say(c)),
            None => format!("which doesn't join {}", image(words)),
        };
        found.push(Diagnostic::new(
            *range,
            format!(
                "this join states {} of {}, where its image under {}, {}, {stated}: a via and \
                 its image say the same, and a part's image is the image set's part of the \
                 same words and counts",
                say(*cuts),
                image(words),
                s.kind.word(),
                other.what
            ),
        ));
    }
    found
}

/// Of a point, a set of gate straps', and its image under `s`, a diagnostic
/// at each join of `point`'s that states the cuts of the heads that it
/// lands on (`head_cuts`) where its image's join doesn't state the same: a
/// head and its image say the same, as a via and its image do, a part's
/// image the image set's part of the same words and counts, as
/// [`part_cuts`] reads it; under a `half_turn` about two sets, whose parts
/// the text can't pair, a part's alone isn't compared here, and the
/// drawing step compares the heads that the expansion pairs on the placed
/// rows, as it does every pairing that reaches it (draw/lowering.rs,
/// `heads_paired`).
fn heads_alike(s: &Symmetry, point: &Found, other: &Found) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let say = |c: Option<HeadCuts>| match c {
        Some(c) => format!("head_cuts = {:?}", c.as_str()),
        None => "no `head_cuts`".to_string(),
    };
    let image = |words: &Words| -> String {
        let named = words.iter().fold("S".to_string(), |set, (end, n)| {
            format!("{}({set}, {n})", end.word())
        });
        format!("the part `{named}`")
    };
    if let Some((Some(mine), range)) = point.heads {
        let stated = match (other.heads, other.head_parts.is_empty()) {
            (Some((theirs, _)), _) if theirs == Some(mine) => None,
            (Some((theirs, _)), _) => Some(format!("states {}", say(theirs))),
            (None, false) => Some("is joined in parts".to_string()),
            (None, true) => None,
        };
        if let Some(stated) = stated {
            found.push(Diagnostic::new(
                range,
                format!(
                    "this join states {} of the whole set, where its image under {}, {}, \
                     {stated}: a head and its image say the same, and a set's image is joined \
                     alike",
                    say(Some(mine)),
                    s.kind.word(),
                    other.what
                ),
            ));
        }
    }
    if s.about.is_some() {
        return found;
    }
    for (words, (heads, range)) in &point.head_parts {
        if heads.is_none() {
            continue;
        }
        let theirs = other.head_parts.get(words).map(|(c, _)| *c);
        if theirs == Some(*heads) {
            continue;
        }
        let stated = match theirs {
            Some(c) => format!("whose join of {} states {}", image(words), say(c)),
            None => format!("which doesn't join {}", image(words)),
        };
        found.push(Diagnostic::new(
            *range,
            format!(
                "this join states {} of {}, where its image under {}, {}, {stated}: a head and \
                 its image say the same, and a part's image is the image set's part of the same \
                 words and counts",
                say(*heads),
                image(words),
                s.kind.word(),
                other.what
            ),
        ));
    }
    found
}

/// Of a point and its image under `s`, a diagnostic at each join of
/// `point`'s whose vias a `no_end_pads` releases (`at`) where its image's
/// join doesn't release them on the same layers: G13 pads mirror images
/// alike or not at all, so a via and its image say the same of their end
/// pads, as of their cuts, a part's image the image set's part of the same
/// words and counts, as [`part_cuts`] reads it; under a `half_turn` about
/// two sets, whose parts the text can't pair, a part's alone isn't
/// compared, which the lowering's mirror groups hold.
fn released_alike(
    s: &Symmetry,
    point: &Found,
    other: &Found,
    metals: &BTreeSet<String>,
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if point.filtered || other.filtered {
        return found;
    }
    let say = |layers: &BTreeSet<String>| -> String {
        if layers == metals {
            "on every metal".to_string()
        } else {
            let layers: Vec<&str> = layers.iter().map(String::as_str).collect();
            format!("on {}", layers.join(", "))
        }
    };
    for (words, (layers, range)) in &point.released {
        let Some(layers) = layers else {
            continue;
        };
        if s.about.is_some() && !words.is_empty() {
            continue;
        }
        let theirs = other.released.get(words);
        if let Some((Some(l), _)) = theirs
            && l == layers
        {
            continue;
        }
        let image = match theirs {
            Some((Some(l), _)) => format!("whose vias it releases {}", say(l)),
            Some((None, _)) => "whose vias no `no_end_pads` names".to_string(),
            None if words.is_empty() => "which is joined in parts".to_string(),
            None => "which doesn't join that part".to_string(),
        };
        found.push(Diagnostic::new(
            *range,
            format!(
                "`no_end_pads` releases this join's vias {}, where its image under {}, {}, \
                 {image}: G13 pads a via and its image alike, so a `no_end_pads` that names one \
                 names the other, on the same layers",
                say(layers),
                s.kind.word(),
                other.what
            ),
        ));
    }
    found
}

/// A column and its image under `s` are as wide as each other, each as
/// drawn: its own `width`, else that of a `width` statement that sizes its
/// net on its layer (which the lowering holds the column's own to,
/// widths.rs), else its layer's least, so that a `width` that states what
/// the column would be drawn at anyway agrees with none. Two columns on
/// one layer of which neither states a `width` are sized by their nets
/// alone, whose statements the checks of `width` compare
/// (checks/statements.rs), so they are left to those; two on different
/// layers are compared, as a net's statement may size one layer and not the
/// other, and a net may be its own partner, which those checks don't compare.
fn widths_alike(v: &Variant, facts: &Facts, s: &Symmetry, a: Id, b: Id) -> Option<Diagnostic> {
    let (column_a, column_b) = (v.column(a), v.column(b));
    if column_a.width.is_none() && column_b.width.is_none() && column_a.layer == column_b.layer {
        return None;
    }
    let width = |id: Id| crate::checks::column_width(v, facts, id);
    let say = |id: Id| match width(id) {
        Some(nm) => format!("{nm} nm wide"),
        None => "of its layer's least width".to_string(),
    };
    (width(a) != width(b)).then(|| {
        Diagnostic::new(
            v.thing(a).range,
            format!(
                "{} is {}, where its image under {}, {}, is {}: a column and its image are \
                 as wide as each other",
                v.name(a),
                say(a),
                s.kind.word(),
                v.name(b),
                say(b)
            ),
        )
    })
}

/// Of two columns that `s` makes each other's images (`mirror_x`, `half_turn`,
/// or two distinct columns paired by `mirror_y`'s `columns`), or a column that
/// is its own image under `mirror_x` or `half_turn`, whose lines' images are
/// `lines`, a diagnostic where one is unordered against a band of the
/// statement's lines whose image the other isn't unordered against
/// (stick_format.md, "Symmetry"): the correspondence carries the bound one's
/// order against the band's image to its image, so the text would say less
/// than the lowering holds. Under `mirror_x`, each band is its own image, a
/// row of cells that spans the axis too; under `half_turn` and `mirror_y` the
/// bands pair off in reverse order, a row of cells with its image row of
/// cells, or with itself where it is the middle one. A band outside the
/// statement's lines has no image, and isn't compared. Under `mirror_y`,
/// single self-image columns stay exempt (the caller skips `a == b`), and a
/// band's image is compared only where the partner column reaches it, as it
/// has no bound order against a band it doesn't reach.
fn unordered_alike(
    ix: &Index,
    s: &Symmetry,
    lines: &BTreeMap<Line, Option<Line>>,
    a: Id,
    b: Id,
) -> Option<Diagnostic> {
    let v = ix.variant;
    for (x, y) in [(a, b), (b, a)] {
        let theirs = &v.column(y).unordered;
        for &band in &v.column(x).unordered {
            let Some(Some(Line::Line(image))) = lines.get(&Line::Line(band)) else {
                continue;
            };
            if s.kind == SymmetryKind::MirrorY && !ix.reaches_line(y, *image) {
                continue;
            }
            if theirs.contains(image) {
                continue;
            }
            let target = if *image == band {
                v.name(band)
            } else {
                format!("{}, the band's image", v.name(*image))
            };
            let image_of = if x == y {
                "it, its own image".to_string()
            } else {
                v.name(y)
            };
            return Some(Diagnostic::new(
                v.thing(x).range,
                format!(
                    "{} is unordered against {}, but under {} {image_of} isn't unordered \
                     against {target}: a column and its image are unordered against each \
                     other's bands' images, as the correspondence carries one's order to the \
                     other",
                    v.name(x),
                    v.name(band),
                    s.kind.word()
                ),
            ));
        }
    }
    None
}

/// Why a statement of kind `kind` that compares `compares` points and
/// pairs none is refused: none has an image, so it would hold nothing.
fn pairs_none(kind: SymmetryKind, compares: usize, hint: Option<&str>) -> String {
    let word = kind.word();
    let turn = if kind == SymmetryKind::MirrorX {
        String::new()
    } else {
        format!(
            " (a {word} turns up into down: metal that leaves a point downward leaves its image \
             upward)"
        )
    };
    let mut message = format!(
        "this {word} pairs none of the {compares} point{} that it compares, so it would hold \
         nothing: none has an image, a point of the partner net at its mirror place, on the same \
         layers, with metal leaving it in the mirrored directions{turn}; state it over points \
         that are each other's images, or drop it",
        if compares == 1 { "" } else { "s" },
    );
    if let Some(hint) = hint {
        message.push_str("; ");
        message.push_str(hint);
    }
    message
}

fn col_label(v: &Variant, id: Id) -> &str {
    v.thing(id).label.as_deref().unwrap_or("")
}

/// Formats the suggestion for an unpaired column point under `mirror_y`,
/// ordering candidates by their places in `columns`.
fn column_hint(ix: &Index, key: &Key, hints: &BTreeMap<Key, BTreeSet<Id>>) -> Option<String> {
    let Place::Column(c) = &key.1 else {
        return None;
    };
    let c = *c;
    let ds = hints.get(key)?;
    if ds.is_empty() {
        return None;
    }
    let v = ix.variant;
    let mut ordered: Vec<Id> = ds.iter().copied().collect();
    ordered.sort_by_key(|d| (ix.column.get(d).copied(), *d));
    if ordered.len() == 1 {
        let d = ordered[0];
        let (cn, dn) = (col_label(v, c), col_label(v, d));
        Some(format!(
            "pair {} and {} in `mirror_y`'s `columns = {{{cn}: {dn}}}`",
            v.name(c),
            v.name(d)
        ))
    } else {
        let names: Vec<String> = ordered.iter().map(|&d| v.name(d)).collect();
        Some(format!(
            "pair {} with its image column ({}) in `mirror_y`'s `columns`",
            v.name(c),
            names.join(" or ")
        ))
    }
}

/// Formats the suggestion appended to `pairs_none` when a `mirror_y` leaves
/// column points unpaired despite matching partner-net columns at the image
/// lines.
fn pairs_none_hint(ix: &Index, candidates: &BTreeSet<(Id, Id)>) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    let v = ix.variant;
    let mut ordered: Vec<(Id, Id)> = candidates.iter().copied().collect();
    ordered.sort_by_key(|&(a, b)| (ix.column.get(&a).copied(), ix.column.get(&b).copied(), a, b));
    let mut seen: BTreeSet<Id> = BTreeSet::new();
    let disjoint = ordered
        .iter()
        .all(|&(a, b)| seen.insert(a) && seen.insert(b));
    if !disjoint {
        return Some("pair its mirror columns in `columns`".to_string());
    }
    if ordered.len() == 1 {
        let (a, b) = ordered[0];
        let (an, bn) = (col_label(v, a), col_label(v, b));
        Some(format!(
            "pair {} and {} in `columns = {{{an}: {bn}}}`",
            v.name(a),
            v.name(b)
        ))
    } else {
        let dict: Vec<String> = ordered
            .iter()
            .map(|&(a, b)| format!("{}: {}", col_label(v, a), col_label(v, b)))
            .collect();
        Some(format!(
            "pair its mirror columns in `columns = {{{}}}`",
            dict.join(", ")
        ))
    }
}

/// Context for validating a candidate `columns` proposal on a `mirror_y`
/// statement before suggesting it as a hint.
struct MirrorYProposalCtx<'a> {
    facts: &'a Facts,
    p: &'a Points<'a>,
    frame: usize,
    s: &'a Symmetry,
    images: &'a BTreeMap<Line, Option<Line>>,
    orig_pairs: &'a BTreeSet<(Key, Key)>,
    orig_imaged_ends: &'a BTreeSet<Key>,
    other_equalities: &'a [(Id, Id, Span)],
    straps: &'a [&'a Strap],
}

/// Whether adding `proposed_pairs` to `ctx.s`'s `columns` would pass every
/// front-end check of `ctx.s` without breaking any free end's image, introducing
/// a point-pair, strap-width, `centred_on` parts, width, `unordered`, or order /
/// transitive conflict, or turning a working statement into `pairs_none`.
fn mirror_y_columns_proposal_valid(
    ctx: &MirrorYProposalCtx<'_>,
    proposed_pairs: &[(Id, Id)],
) -> bool {
    let ix = ctx.p.ix;
    let v = ix.variant;
    let mut proposed = ctx.s.clone();
    for &(c, d) in proposed_pairs {
        if c == d || proposed.column(c).is_some() || proposed.column(d).is_some() {
            return false;
        }
        proposed.columns.push((c, d));
    }
    for &(c, d) in proposed_pairs {
        if ix.columns_forced_apart(c, d).is_some()
            || widths_alike(v, ctx.facts, &proposed, c, d).is_some()
            || unordered_alike(ix, &proposed, ctx.images, c, d).is_some()
        {
            return false;
        }
        if proposed.about.is_none() {
            let parts = |id: Id| -> Vec<(PartEnd, i64)> {
                v.column(id)
                    .centred_on
                    .iter()
                    .flat_map(|over| over.parts.iter().map(|part| (part.end, part.n)))
                    .collect()
            };
            if parts(c) != parts(d) {
                return false;
            }
        }
    }
    let say = |c: Option<Cuts>| match c {
        Some(c) => format!("cuts = {:?}", c.as_str()),
        None => "no `cuts`".to_string(),
    };
    let mut new_pairs: BTreeSet<(Key, Key)> = BTreeSet::new();
    let mut new_imaged: BTreeSet<&Key> = BTreeSet::new();
    let mut new_matched_cols: BTreeSet<(Id, Id)> = BTreeSet::new();
    for (key, point) in &ctx.p.points {
        if point.frame != ctx.frame || !ctx.images.contains_key(&key.0) {
            continue;
        }
        let Some(image_key) = image(ix, ctx.p, &proposed, ctx.images, key, point) else {
            continue;
        };
        new_imaged.insert(key);
        let pair_key = if *key <= image_key {
            (key.clone(), image_key.clone())
        } else {
            (image_key.clone(), key.clone())
        };
        new_pairs.insert(pair_key.clone());
        if let (Place::Column(ca), Place::Column(cb)) = (&key.1, &image_key.1)
            && ca != cb
        {
            new_matched_cols.insert((*ca.min(cb), *ca.max(cb)));
        }
        if !ctx.orig_pairs.contains(&pair_key) {
            let other = &ctx.p.points[&image_key];
            if !part_cuts(&proposed, point, other, say).is_empty()
                || !heads_alike(&proposed, point, other).is_empty()
                || !released_alike(&proposed, point, other, &ctx.p.metals).is_empty()
            {
                return false;
            }
            if let (Some(mine), Some(theirs)) = (point.cuts, other.cuts)
                && mine.is_some()
                && mine != theirs
            {
                return false;
            }
            if let (Place::Column(a), Place::Column(b)) = (&key.1, &image_key.1)
                && a != b
                && (widths_alike(v, ctx.facts, &proposed, *a, *b).is_some()
                    || unordered_alike(ix, &proposed, ctx.images, *a, *b).is_some())
            {
                return false;
            }
        }
    }
    // Never take away the image of a free end that this statement previously
    // imaged (e.g., via an unlisted column fallback).
    if ctx
        .orig_imaged_ends
        .iter()
        .any(|end_key| !new_imaged.contains(end_key))
    {
        return false;
    }
    if !ctx.orig_pairs.is_empty() && new_pairs.is_empty() {
        return false;
    }
    // Every proposed pair must actually match at least one point pair.
    if proposed_pairs
        .iter()
        .any(|&(c, d)| !new_matched_cols.contains(&(c.min(d), c.max(d))))
    {
        return false;
    }
    // Check newly formed strap pairs for matching widths.
    let mut orig_image_of: BTreeMap<&Key, &Key> = BTreeMap::new();
    for (a, b) in ctx.orig_pairs {
        orig_image_of.insert(a, b);
        orig_image_of.insert(b, a);
    }
    let mut new_image_of: BTreeMap<&Key, &Key> = BTreeMap::new();
    for (a, b) in &new_pairs {
        new_image_of.insert(a, b);
        new_image_of.insert(b, a);
    }
    for (i, keys) in ctx.p.straps.iter().enumerate() {
        if keys.is_empty() {
            continue;
        }
        let Some(imaged) = keys
            .iter()
            .map(|k| new_image_of.get(k).map(|&k| k.clone()))
            .collect::<Option<BTreeSet<Key>>>()
        else {
            continue;
        };
        let Some(j) = ctx.p.straps.iter().position(|other| *other == imaged) else {
            continue;
        };
        if i <= j {
            let was_same = keys
                .iter()
                .map(|k| orig_image_of.get(k).map(|&k| k.clone()))
                .collect::<Option<BTreeSet<Key>>>()
                .is_some_and(|prev| ctx.p.straps[j] == prev);
            if !was_same
                && strap_widths_alike(v, ctx.facts, &proposed, ctx.straps[i], ctx.straps[j])
                    .is_some()
            {
                return false;
            }
        }
    }
    // Check transitive / multi-class x-equalities across the whole frame using
    // the exact effective pairs under `proposed`.
    let mut candidate_eqs = Vec::with_capacity(ctx.other_equalities.len() + new_matched_cols.len());
    candidate_eqs.extend_from_slice(ctx.other_equalities);
    for (ca, cb) in new_matched_cols {
        candidate_eqs.push((ca, cb, ctx.s.range));
    }
    ix.mirror_y_transitive_conflicts(ctx.frame, &candidate_eqs)
        .is_empty()
}

fn check_points(ix: &Index, facts: &Facts) -> Checked {
    let v = ix.variant;
    let p = points(ix, facts);
    let mut diagnostics = Vec::new();
    let mut judged: Vec<Vec<Judged>> = Vec::new();
    // Each point's statements that compare it, and whether one gives it an
    // image.
    let mut compared: BTreeMap<Key, (Vec<Span>, bool)> = BTreeMap::new();
    // The free ends that a statement places: their image a join with a
    // column, at whose mirror place each stands.
    let mut placed: BTreeSet<Key> = BTreeSet::new();
    // Each point's statements that give it an image, by their places.
    let mut imaged_by: BTreeMap<Key, Vec<Span>> = BTreeMap::new();
    // The pairs of columns whose widths have been compared, the lesser
    // first, so that each is reported once.
    let mut widths_compared: BTreeSet<(Id, Id)> = BTreeSet::new();
    // The pairs of straps, by their places in `all_straps`, whose widths
    // have been compared, the lesser first.
    let mut straps_compared: BTreeSet<(usize, usize)> = BTreeSet::new();
    // For unpaired column points under `mirror_y`, candidate partner columns
    // on the image line that could be listed in `columns`.
    let mut column_hints: BTreeMap<Key, BTreeSet<Id>> = BTreeMap::new();
    let straps: Vec<&Strap> = all_straps(v).collect();
    struct FrameStmt<'a> {
        s: &'a Symmetry,
        images: BTreeMap<Line, Option<Line>>,
        pairs: BTreeSet<(Key, Key)>,
        imaged_ends: BTreeSet<Key>,
        equalities: Vec<(Id, Id, Span)>,
        compares: usize,
    }
    for (f, &frame) in v.frames.iter().enumerate() {
        let mut frame_judged = Vec::new();
        let mut frame_stmts: Vec<FrameStmt<'_>> = Vec::new();
        for s in &v.frame(frame).symmetry {
            let images = line_images(ix, f, s);
            // The pairs of columns whose `unordered` have been compared
            // under this statement, the lesser first.
            let mut unordered_compared: BTreeSet<(Id, Id)> = BTreeSet::new();
            // Each two points that are images once, the first the lesser,
            // and each point that is its own image with itself: an image
            // is found from either side, and a pin piece's end has as image
            // only another, which isn't asked the other way.
            let mut pairs: BTreeSet<(Key, Key)> = BTreeSet::new();
            // Free ends that this statement gives an image to.
            let mut imaged_ends: BTreeSet<Key> = BTreeSet::new();
            // How many points it compares.
            let mut compares = 0;
            for (key, point) in &p.points {
                if point.frame != f || !images.contains_key(&key.0) {
                    continue;
                }
                compares += 1;
                let image = image(ix, &p, s, &images, key, point);
                let entry = compared.entry(key.clone()).or_default();
                entry.0.push(s.range);
                if let Some(image_key) = image {
                    entry.1 = true;
                    imaged_by.entry(key.clone()).or_default().push(s.range);
                    if matches!(key.1, Place::End(..)) {
                        imaged_ends.insert(key.clone());
                        if matches!(image_key.1, Place::Column(_)) {
                            placed.insert(key.clone());
                        }
                    }
                    let pair = if *key <= image_key {
                        (key.clone(), image_key.clone())
                    } else {
                        (image_key.clone(), key.clone())
                    };
                    pairs.insert(pair);
                    let other = &p.points[&image_key];
                    let say = |c: Option<Cuts>| match c {
                        Some(c) => format!("cuts = {:?}", c.as_str()),
                        None => "no `cuts`".to_string(),
                    };
                    diagnostics.extend(part_cuts(s, point, other, say));
                    diagnostics.extend(heads_alike(s, point, other));
                    diagnostics.extend(released_alike(s, point, other, &p.metals));
                    if let (Place::Column(a), Place::Column(b)) = (&key.1, &image_key.1)
                        && a != b
                        && widths_compared.insert((*a.min(b), *a.max(b)))
                    {
                        diagnostics.extend(widths_alike(v, facts, s, *a, *b));
                    }
                    if let (Place::Column(a), Place::Column(b)) = (&key.1, &image_key.1)
                        && (s.kind.swaps_x() || a != b)
                        && unordered_compared.insert((*a.min(b), *a.max(b)))
                    {
                        diagnostics.extend(unordered_alike(ix, s, &images, *a, *b));
                    }
                    if let (Some(mine), Some(theirs)) = (point.cuts, other.cuts)
                        && mine.is_some()
                        && mine != theirs
                    {
                        diagnostics.push(Diagnostic::new(
                            point.range,
                            format!(
                                "this join states {}, where its image under {}, {}, states {}: a \
                                 via and its image say the same",
                                say(mine),
                                s.kind.word(),
                                other.what,
                                say(theirs)
                            ),
                        ));
                    }
                }
            }
            let mut stmt_equalities: Vec<(Id, Id, Span)> = Vec::new();
            if s.kind == SymmetryKind::MirrorY {
                let mut seen: BTreeSet<(Id, Id)> = BTreeSet::new();
                for (a, b) in &pairs {
                    if let (Place::Column(ca), Place::Column(cb)) = (&a.1, &b.1)
                        && ca != cb
                        && seen.insert((*ca.min(cb), *ca.max(cb)))
                    {
                        stmt_equalities.push((*ca, *cb, s.range));
                    }
                }
            }
            // Each point's image under this statement.
            let mut image_of: BTreeMap<&Key, &Key> = BTreeMap::new();
            for (a, b) in &pairs {
                image_of.insert(a, b);
                image_of.insert(b, a);
            }
            // Each strap whose every point has an image, and the strap
            // whose points those images are, its image: as wide as it.
            for (i, keys) in p.straps.iter().enumerate() {
                if keys.is_empty() {
                    continue;
                }
                let Some(imaged) = keys
                    .iter()
                    .map(|k| image_of.get(k).map(|&k| k.clone()))
                    .collect::<Option<BTreeSet<Key>>>()
                else {
                    continue;
                };
                let Some(j) = p.straps.iter().position(|other| *other == imaged) else {
                    continue;
                };
                if i <= j && straps_compared.insert((i, j)) {
                    diagnostics.extend(strap_widths_alike(v, facts, s, straps[i], straps[j]));
                }
            }
            frame_judged.push(judge(ix, &p, f, s, &images, &pairs));
            frame_stmts.push(FrameStmt {
                s,
                images,
                pairs,
                imaged_ends,
                equalities: stmt_equalities,
                compares,
            });
        }
        // Second pass over frame `f`'s statements once every effective
        // `mirror_y` equality in the frame is known: recompute images under
        // each proposed mapping (individually and jointly when several pairs
        // are suggested together) so hints never suggest a pair that breaks a
        // free end or triggers a front-end refusal.
        for (stmt_idx, stmt) in frame_stmts.iter().enumerate() {
            let s = stmt.s;
            let images = &stmt.images;
            let pairs = &stmt.pairs;
            let mut image_of: BTreeMap<&Key, &Key> = BTreeMap::new();
            for (a, b) in pairs {
                image_of.insert(a, b);
                image_of.insert(b, a);
            }
            let mut other_equalities: Vec<(Id, Id, Span)> = Vec::new();
            for (idx, other_stmt) in frame_stmts.iter().enumerate() {
                if idx != stmt_idx {
                    other_equalities.extend_from_slice(&other_stmt.equalities);
                }
            }
            let ctx = MirrorYProposalCtx {
                facts,
                p: &p,
                frame: f,
                s,
                images,
                orig_pairs: pairs,
                orig_imaged_ends: &stmt.imaged_ends,
                other_equalities: &other_equalities,
                straps: &straps,
            };
            let mut stmt_key_candidates: BTreeMap<Key, BTreeSet<Id>> = BTreeMap::new();
            let mut valid_pairs: BTreeSet<(Id, Id)> = BTreeSet::new();
            if s.kind == SymmetryKind::MirrorY {
                for (key, point) in &p.points {
                    if point.frame != f
                        || !images.contains_key(&key.0)
                        || image_of.contains_key(key)
                    {
                        continue;
                    }
                    let Place::Column(c) = &key.1 else {
                        continue;
                    };
                    let c = *c;
                    if s.column(c).is_some() {
                        continue;
                    }
                    let Some(Some(image_line)) = images.get(&key.0) else {
                        continue;
                    };
                    let partner = s.partner(&point.net);
                    let dirs: BTreeSet<Dir> = point.dirs.iter().map(|d| d.image(s)).collect();
                    for (other_key, other) in &p.points {
                        if other.frame != f
                            || other_key.0 != *image_line
                            || image_of.contains_key(other_key)
                        {
                            continue;
                        }
                        let Place::Column(d) = &other_key.1 else {
                            continue;
                        };
                        let d = *d;
                        if d == c
                            || s.column(d).is_some()
                            || other.net != partner
                            || other.layers != point.layers
                            || other.dirs != dirs
                            || (point.pin_end && !other.pin_end)
                            || !mirror_y_columns_proposal_valid(&ctx, &[(c, d)])
                        {
                            continue;
                        }
                        stmt_key_candidates
                            .entry(key.clone())
                            .or_default()
                            .insert(d);
                        let pair = if (ix.column.get(&c), c) <= (ix.column.get(&d), d) {
                            (c, d)
                        } else {
                            (d, c)
                        };
                        valid_pairs.insert(pair);
                    }
                }
            }
            // Validate unambiguous 1-to-1 pairs jointly so that concrete
            // multi-pair dicts (and simultaneous single-pair hints on one
            // statement) remain valid when applied together.
            let mut col_degree: BTreeMap<Id, usize> = BTreeMap::new();
            for &(a, b) in &valid_pairs {
                *col_degree.entry(a).or_default() += 1;
                *col_degree.entry(b).or_default() += 1;
            }
            let mut unambiguous: Vec<(Id, Id)> = valid_pairs
                .iter()
                .copied()
                .filter(|&(a, b)| col_degree[&a] == 1 && col_degree[&b] == 1)
                .collect();
            unambiguous.sort_by_key(|&(a, b)| {
                (ix.column.get(&a).copied(), ix.column.get(&b).copied(), a, b)
            });
            let mut joint_pairs: Vec<(Id, Id)> = Vec::new();
            for pair in &unambiguous {
                let mut combined = Vec::with_capacity(joint_pairs.len() + 1);
                combined.extend_from_slice(&joint_pairs);
                combined.push(*pair);
                if mirror_y_columns_proposal_valid(&ctx, &combined) {
                    joint_pairs.push(*pair);
                }
            }
            let joint_set: BTreeSet<(Id, Id)> = joint_pairs.iter().copied().collect();
            for (key, ds) in stmt_key_candidates {
                let Place::Column(c) = &key.1 else {
                    continue;
                };
                if ds.len() == 1 {
                    let d = *ds.iter().next().expect("single candidate");
                    let pair = if (ix.column.get(c), *c) <= (ix.column.get(&d), d) {
                        (*c, d)
                    } else {
                        (d, *c)
                    };
                    if col_degree[c] == 1 && col_degree[&d] == 1 && !joint_set.contains(&pair) {
                        continue;
                    }
                }
                column_hints.entry(key).or_default().extend(ds);
            }
            let stmt_hint_pairs = if valid_pairs.len() == unambiguous.len() {
                joint_set
            } else {
                valid_pairs
            };
            // A statement that compares points but pairs none would hold
            // nothing: refused, as no block relies on one; one that
            // compares none, as a variant's `when` may leave it, is not.
            if stmt.compares > 0 && pairs.is_empty() {
                let hint = pairs_none_hint(ix, &stmt_hint_pairs);
                diagnostics.push(Diagnostic::new(
                    s.range,
                    pairs_none(s.kind, stmt.compares, hint.as_deref()),
                ));
            }
        }
        judged.push(frame_judged);
    }
    let mut unpaired = Vec::new();
    for (key, point) in &p.points {
        let (statements, imaged) = compared.get(key).cloned().unwrap_or_default();
        if matches!(key.1, Place::End(..)) {
            if !imaged {
                diagnostics.push(Diagnostic::new(
                    point.range,
                    format!(
                        "{} has no image under a symmetry statement, where a free end, which has \
                         no place of its own, needs one",
                        point.what
                    ),
                ));
            } else if !placed.contains(key) {
                // Paired only with free ends, which places neither: listed,
                // with the statements that pair it, not those that compare
                // it and give it no image.
                unpaired.push(Unpaired {
                    range: point.range,
                    point: point.what.clone(),
                    statements: imaged_by.get(key).cloned().unwrap_or_default(),
                    kind: Listed::Unplaced,
                    hint: None,
                });
            }
            continue;
        }
        if !statements.is_empty() && !imaged {
            unpaired.push(Unpaired {
                range: point.range,
                point: point.what.clone(),
                statements,
                kind: Listed::NoImage,
                hint: column_hint(ix, key, &column_hints),
            });
        }
    }
    unpaired.sort_by(|a, b| (a.range.start, &a.point).cmp(&(b.range.start, &b.point)));
    Checked {
        unpaired,
        diagnostics,
        judged,
    }
}

/// What `resolve` judges of statement `s` of frame `f`, whose images of its
/// lines are `lines` and whose images of its points are `pairs`.
fn judge(
    ix: &Index,
    p: &Points,
    f: usize,
    s: &Symmetry,
    lines: &BTreeMap<Line, Option<Line>>,
    pairs: &BTreeSet<(Key, Key)>,
) -> Judged {
    let v = ix.variant;
    let images: Vec<(Point, Point)> = pairs.iter().map(|(a, b)| (point(a), point(b))).collect();
    // Its lines and their images, each two once, top to bottom.
    let height = |id: Id| ix.height(id).map_or(usize::MAX, |(_, at)| at);
    let mut line_pairs: Vec<(Id, Id)> = lines
        .iter()
        .filter_map(|(line, image)| match (line, image) {
            (Line::Line(a), Some(Line::Line(b))) => Some(if height(*a) <= height(*b) {
                (*a, *b)
            } else {
                (*b, *a)
            }),
            _ => None,
        })
        .collect();
    line_pairs.sort_by_key(|&(a, b)| (height(a), height(b)));
    line_pairs.dedup();
    let band = |id: Id| !matches!(v.thing(id).def, Def::Track(_));
    let free = s.kind.swaps_y()
        && !lines
            .keys()
            .any(|line| matches!(line, Line::Line(id) if band(*id)));
    // The sets that may give its centre: `about`'s alone; else a set and its
    // image among its points, two sets before a set that is its own image,
    // and contacts before gate straps; else, where its centre across the
    // columns alone is needed, each set of a half of its frame's rows and
    // its image across the columns, the other half's of the partner net,
    // and each set of a lone cell, a row of one cell, and the same row's of
    // the partner net, two pins of the cell at each other's mirror places
    // (proposals/done/stick_hierarchy.md, "Symmetry over cells").
    let mut centres: Vec<Centre> = Vec::new();
    if let Some((a, b)) = &s.about {
        let set = |c: &ContactSet| Set {
            of: c.of,
            net: c.net.clone(),
            gate: false,
        };
        // A written centre binds: no other is searched.
        return Judged {
            images,
            lines: line_pairs,
            free,
            centres: vec![Centre {
                a: set(a),
                b: set(b),
            }],
        };
    }
    let mut found: Vec<(bool, bool, Centre)> = pairs
        .iter()
        .filter_map(|(a, b)| match (&a.1, &b.1) {
            (Place::Set(x), Place::Set(y)) => Some((
                x == y,
                x.gate,
                Centre {
                    a: x.clone(),
                    b: y.clone(),
                },
            )),
            _ => None,
        })
        .collect();
    if found.is_empty() && (s.kind == SymmetryKind::MirrorX || free) {
        for (key, point) in &p.points {
            let (Line::Line(line), Place::Set(set)) = (&key.0, &key.1) else {
                continue;
            };
            if point.frame != f || *line != set.of.band {
                continue;
            }
            let image = match set.of.half {
                Some(Half::Left) => Set {
                    of: Of {
                        band: set.of.band,
                        half: Some(Half::Right),
                    },
                    net: s.partner(&set.net).to_string(),
                    gate: set.gate,
                },
                Some(Half::Right) => continue,
                // A lone cell's pins, of a row of one cell or of a subcell: a pin and its
                // partner net's pin of the same row, which may stand at
                // each other's mirror places, as the expansion judges on
                // the placed rows. Of a row of several cells without an
                // axis, two pins needn't stand about the frame's axis.
                None if matches!(&v.thing(set.of.band).def,
                    Def::Cells(c) if c.pattern.devices().count() == 1 || c.subcell.is_some()) =>
                {
                    Set {
                        of: set.of,
                        net: s.partner(&set.net).to_string(),
                        gate: set.gate,
                    }
                }
                None => continue,
            };
            let own = image == *set;
            if p.points
                .contains_key(&(Line::Line(*line), Place::Set(image.clone())))
            {
                found.push((
                    own,
                    set.gate,
                    Centre {
                        a: set.clone(),
                        b: image,
                    },
                ));
            }
        }
    }
    found.sort_by_key(|(own, gate, _)| (*own, *gate));
    for (_, _, centre) in found {
        if !centres.contains(&centre) {
            centres.push(centre);
        }
    }
    Judged {
        images,
        lines: line_pairs,
        free,
        centres,
    }
}

/// The key of the image of the point at `key` under `s`, where `s` gives it
/// one.
fn image(
    ix: &Index,
    p: &Points,
    s: &Symmetry,
    lines: &BTreeMap<Line, Option<Line>>,
    key: &Key,
    point: &Found,
) -> Option<Key> {
    let line = (*lines.get(&key.0)?)?;
    let net = s.partner(&point.net).to_string();
    let band = |band: Id| -> Option<Id> {
        match lines.get(&Line::Line(band)) {
            Some(Some(Line::Line(image))) => Some(*image),
            _ if !s.kind.swaps_y() => Some(band),
            _ => None,
        }
    };
    let place = match &key.1 {
        Place::Column(c) => match s.kind {
            SymmetryKind::MirrorY => Place::Column(s.column(*c).unwrap_or(*c)),
            _ => match s.column(*c) {
                Some(image) => Place::Column(image),
                // A column join at a wire's end may have a free end as its
                // image.
                None => return end_image(ix, p, s, lines, key),
            },
        },
        Place::Set(Set {
            of,
            net: set_net,
            gate,
        }) => Place::Set(Set {
            of: Of {
                band: band(of.band)?,
                half: if s.kind.swaps_x() {
                    of.half.map(Half::other)
                } else {
                    of.half
                },
            },
            net: s.partner(set_net).to_string(),
            gate: *gate,
        }),
        Place::Edge(edge) => Place::Edge(match (edge, s.kind.swaps_x()) {
            (Edge::Left, true) => Edge::Right,
            (Edge::Right, true) => Edge::Left,
            (other, _) => *other,
        }),
        Place::RailEnd(rail, side) => {
            let Line::Line(image) = line else { return None };
            debug_assert!(lines.contains_key(&Line::Line(*rail)));
            Place::RailEnd(
                image,
                if s.kind.swaps_x() {
                    side.other()
                } else {
                    *side
                },
            )
        }
        Place::End(..) => return end_image(ix, p, s, lines, key),
    };
    let image_key = (line, place);
    let dirs: BTreeSet<Dir> = point.dirs.iter().map(|d| d.image(s)).collect();
    let found = p.points.get(&image_key).is_some_and(|other| {
        other.net == net
            && other.layers == point.layers
            && other.dirs == dirs
            && (!point.pin_end || other.pin_end)
    });
    if found {
        return Some(image_key);
    }
    // Under `mirror_y`, a join with a column that the statement doesn't pair
    // at a wire's end may have a free end as its image, as under the others
    // one with a column that they don't pair.
    if s.kind == SymmetryKind::MirrorY
        && matches!(&key.1, Place::Column(c) if s.column(*c).is_none())
    {
        return end_image(ix, p, s, lines, key);
    }
    None
}

/// The image of a wire's end, a free end or a join with a column that the
/// statement doesn't pair: the image wire's end on the mirrored side, on the
/// same layer, where it is a free end, or, of a free end, such a join. The
/// image wire is the one of the partner net on the image track that holds
/// the image of another of the wire's joins, or the only one of that net
/// there.
fn end_image(
    ix: &Index,
    p: &Points,
    s: &Symmetry,
    lines: &BTreeMap<Line, Option<Line>>,
    key: &Key,
) -> Option<Key> {
    let v = ix.variant;
    let Line::Line(track) = key.0 else {
        return None;
    };
    let Some(Some(Line::Line(image_track))) = lines.get(&key.0) else {
        return None;
    };
    let Def::Track(t) = &v.thing(track).def else {
        return None;
    };
    // The wire, and which of its ends the point is.
    let (wire, side) = t.wires.iter().find_map(|&w| {
        let at = |j: &Join| match (j, &key.1) {
            (Join::End(..), Place::End(id, _)) => *id == w,
            (Join::Via(via), Place::Column(c)) => v.via(*via).column == *c,
            _ => false,
        };
        [Half::Left, Half::Right]
            .into_iter()
            .find(|&side| v.wire(w).end(side).is_some_and(at))
            .map(|side| (w, side))
    })?;
    let w = v.wire(wire);
    let partner = s.partner(&w.net);
    let Def::Track(it) = &v.thing(*image_track).def else {
        return None;
    };
    let candidates: Vec<Id> = it
        .wires
        .iter()
        .copied()
        .filter(|&x| v.wire(x).net == partner)
        .collect();
    let images_of = |j: &Join| -> Option<Place> {
        match j {
            Join::Via(via) => {
                let c = v.via(*via).column;
                match s.kind {
                    SymmetryKind::MirrorY => Some(Place::Column(s.column(c).unwrap_or(c))),
                    _ => s.column(c).map(Place::Column),
                }
            }
            _ => None,
        }
    };
    let holds = |x: Id, place: &Place| {
        v.wire(x)
            .joins
            .iter()
            .flat_map(Item::joins)
            .any(|j| match (j, place) {
                (Join::Via(via), Place::Column(c)) => v.via(*via).column == *c,
                _ => false,
            })
    };
    let others: Vec<Place> = w
        .joins
        .iter()
        .flat_map(Item::joins)
        .filter_map(images_of)
        .collect();
    let image_wire = candidates
        .iter()
        .copied()
        .find(|&x| others.iter().any(|place| holds(x, place)))
        .or_else(|| (candidates.len() == 1).then(|| candidates[0]))?;
    // On the same layer: the end is the wire's, which goes on along its
    // layer up to it.
    if v.wire(image_wire).layer != w.layer {
        return None;
    }
    let image_side = if s.kind.swaps_x() { side.other() } else { side };
    let image_key = match v.wire(image_wire).end(image_side)? {
        Join::End(..) => (Line::Line(*image_track), Place::End(image_wire, image_side)),
        // A free end's image may be a join with a column that the
        // statement doesn't pair, but such a join's image is a free end
        // only: two of them are no images of each other.
        Join::Via(via) if matches!(key.1, Place::End(..)) => {
            let c = v.via(*via).column;
            if s.column(c).is_some() {
                return None;
            }
            (Line::Line(*image_track), Place::Column(c))
        }
        _ => return None,
    };
    // Of an end and a join, the column's direction up or down from the
    // join isn't compared, nor the end's place, which it has none of; but a
    // point where a pin piece ends has as image only one where a pin
    // piece ends.
    let pinned = p.points.get(key).is_some_and(|point| point.pin_end);
    p.points
        .get(&image_key)
        .is_some_and(|other| !pinned || other.pin_end)
        .then_some(image_key)
}

/// A row's own tracks, `above` and `below`, a row of cells' too; `None`
/// for a band that has none.
fn own_tracks(v: &Variant, band: Id) -> Option<(&[Id], &[Id])> {
    match &v.thing(band).def {
        Def::Row(row) => Some((&row.above, &row.below)),
        Def::Cells(c) => Some((&c.above, &c.below)),
        _ => None,
    }
}

/// Whether the patterns `pa` and `pb` place `a` and `b` at matching slots
/// across two rows paired top to bottom under `mirror_y` (which preserves x):
/// the two patterns have the same half structure and lengths, every slot where
/// one holds `a` the other holds `b` (and vice versa), and at least one such
/// paired slot exists. Returns the halves (`None`, or `Some(Left)`/`Some(Right)`)
/// of `pa` that contain `a` (and correspondingly `b` in `pb`), plus those of
/// `pa` that contain `b` (and `a` in `pb`).
type Halves = Vec<Option<Half>>;
type SetKey<'a> = (Id, Option<Half>, &'a str, bool);

fn matching_mirror_y_halves(
    pa: &Pattern,
    pb: &Pattern,
    a: &str,
    b: &str,
) -> Option<(Halves, Halves)> {
    let check_slice = |sa: &[String], sb: &[String]| -> Option<(bool, bool)> {
        if sa.len() != sb.len() {
            return None;
        }
        let mut ab = false;
        let mut ba = false;
        for (u, v) in sa.iter().zip(sb) {
            if u == a {
                if v != b {
                    return None;
                }
                ab = true;
            } else if u == b {
                if v != a {
                    return None;
                }
                ba = true;
            } else if v == a || v == b {
                return None;
            }
        }
        Some((ab, ba))
    };
    let mut a_in_pa = Vec::new();
    let mut b_in_pa = Vec::new();
    match (&pa.right, &pb.right) {
        (None, None) => {
            let (ab, ba) = check_slice(&pa.left, &pb.left)?;
            if ab {
                a_in_pa.push(None);
            }
            if ba {
                b_in_pa.push(None);
            }
        }
        (Some(ra), Some(rb)) => {
            let (ab_l, ba_l) = check_slice(&pa.left, &pb.left)?;
            let (ab_r, ba_r) = check_slice(ra, rb)?;
            if ab_l {
                a_in_pa.push(Some(Half::Left));
            }
            if ab_r {
                a_in_pa.push(Some(Half::Right));
            }
            if ba_l {
                b_in_pa.push(Some(Half::Left));
            }
            if ba_r {
                b_in_pa.push(Some(Half::Right));
            }
        }
        _ => return None,
    }
    if a_in_pa.is_empty() && b_in_pa.is_empty() {
        return None;
    }
    Some((a_in_pa, b_in_pa))
}

/// Owned devices of `variant`'s single frame that a checked whole-frame
/// `mirror_y` (without `within`) pictures top to bottom as pairs of
/// `facts.pairs` (`Part.top_to_bottom_devices`):
///
/// - passive rows (`Capacitors`, `CapacitorUnits`, `Resistors`) paired as
///   distinct rows in `s.judged.lines` (which placement checks as
///   `DeclaredFrame.images`), where a schematic pair `(a, b)` stands across
///   the two rows;
/// - transistor rows (`Row`) paired as distinct rows in `s.judged.lines` with
///   opposite `sd` sides, matching `dummies`/`butted`, matching pattern slots
///   for `(a, b)`, `s.partner` mapping `a`'s terminal nets to `b`'s, and
///   `s.judged.images` pairing every contact/gate set of `a` with its partner
///   set of `b`; diffusion sharing and contact equivalence are decided
///   authoritatively on placed MOSFET geometry via `DeclaredFrame.images`
///   (`rows/native/images.rs::check_transistor_images`).
///
/// Schematic child-block instance rows (`Cells` without `subcell`) are not
/// credited top to bottom here and keep their vertical `|` row-axis rule.
pub(crate) fn top_to_bottom_devices(variant: &Variant, facts: &Facts) -> BTreeSet<String> {
    let [frame_id] = variant.frames[..] else {
        return BTreeSet::new();
    };
    let pair_allowed = |x: &str, y: &str| -> bool {
        if x == y {
            return false;
        }
        let mut x_other = false;
        let mut y_other = false;
        for (a, b) in &facts.pairs {
            if (a == x && b == y) || (a == y && b == x) {
                return true;
            }
            if a == x || b == x {
                x_other = true;
            }
            if a == y || b == y {
                y_other = true;
            }
        }
        !x_other && !y_other
    };
    let collect_passive_slots =
        |pa: &Pattern, pb: &Pattern, found: &mut BTreeSet<String>| match (&pa.right, &pb.right) {
            (None, None) if pa.left.len() == pb.left.len() => {
                for (x, y) in pa.left.iter().zip(&pb.left) {
                    if x != rows::declarations::EMPTY_PLACE
                        && y != rows::declarations::EMPTY_PLACE
                        && pair_allowed(x, y)
                    {
                        found.insert(x.clone());
                        found.insert(y.clone());
                    }
                }
            }
            (Some(ra), Some(rb)) if pa.left.len() == pb.left.len() && ra.len() == rb.len() => {
                for (x, y) in pa.left.iter().zip(&pb.left).chain(ra.iter().zip(rb)) {
                    if x != rows::declarations::EMPTY_PLACE
                        && y != rows::declarations::EMPTY_PLACE
                        && pair_allowed(x, y)
                    {
                        found.insert(x.clone());
                        found.insert(y.clone());
                    }
                }
            }
            _ => {}
        };
    let mut found: BTreeSet<String> = BTreeSet::new();
    for s in &variant.frame(frame_id).symmetry {
        if s.kind != SymmetryKind::MirrorY || s.within.is_some() {
            continue;
        }
        let mut paired_sets: BTreeSet<(SetKey<'_>, SetKey<'_>)> = BTreeSet::new();
        for (p, q) in &s.judged.images {
            if let (Line::Line(lp), Place::Set(sp), Line::Line(lq), Place::Set(sq)) =
                (p.line, &p.place, q.line, &q.place)
                && lp == sp.of.band
                && lq == sq.of.band
            {
                let x = (sp.of.band, sp.of.half, sp.net.as_str(), sp.gate);
                let y = (sq.of.band, sq.of.half, sq.net.as_str(), sq.gate);
                paired_sets.insert((x, y));
                paired_sets.insert((y, x));
            }
        }
        for &(row_a, row_b) in &s.judged.lines {
            if row_a == row_b {
                continue;
            }
            match (&variant.thing(row_a).def, &variant.thing(row_b).def) {
                (Def::Capacitors(ca), Def::Capacitors(cb)) => {
                    collect_passive_slots(&ca.pattern, &cb.pattern, &mut found);
                }
                (Def::CapacitorUnits(ua), Def::CapacitorUnits(ub)) if ua.legs != ub.legs => {
                    collect_passive_slots(&ua.pattern, &ub.pattern, &mut found);
                }
                (Def::Resistors(ra), Def::Resistors(rb))
                    if ra.tap != rb.tap
                        && ra.pattern.right.is_none()
                        && rb.pattern.right.is_none() =>
                {
                    collect_passive_slots(&ra.pattern, &rb.pattern, &mut found);
                }
                (Def::Row(ra), Def::Row(rb))
                    if ra.sd != rb.sd && ra.dummies == rb.dummies && ra.butted == rb.butted =>
                {
                    // Diffusion sharing and contact equivalence (e.g. `L1 . M1 . R1`
                    // vs `L2 M2 R2` or `L2 / M2 / R2`) are decided authoritatively on
                    // placed MOSFET geometry via `DeclaredFrame.images` in
                    // `rows/native/images.rs::check_transistor_images`, not on
                    // syntactic marks.
                    for (a, b) in &facts.pairs {
                        let Some((a_halves, b_halves)) =
                            matching_mirror_y_halves(&ra.pattern, &rb.pattern, a, b)
                        else {
                            continue;
                        };
                        let (Some(da), Some(db)) = (facts.devices.get(a), facts.devices.get(b))
                        else {
                            continue;
                        };
                        let (Some(ag), Some(bg)) = (da.net("g"), db.net("g")) else {
                            continue;
                        };
                        let (Some(ad), Some(bd)) = (da.net("d"), db.net("d")) else {
                            continue;
                        };
                        let (Some(as_), Some(bs)) = (da.net("s"), db.net("s")) else {
                            continue;
                        };
                        let (Some(ab), Some(bb)) = (da.net("b"), db.net("b")) else {
                            continue;
                        };
                        let nets_match = s.partner(ag) == bg
                            && s.partner(ab) == bb
                            && ((s.partner(ad) == bd && s.partner(as_) == bs)
                                || (s.partner(ad) == bs && s.partner(as_) == bd));
                        if !nets_match {
                            continue;
                        }
                        let mut ok = true;
                        for (band_x, band_y, dev_x, halves) in
                            [(row_a, row_b, da, &a_halves), (row_b, row_a, da, &b_halves)]
                        {
                            for &half in halves {
                                for (term, gate) in [("d", false), ("s", false), ("g", true)] {
                                    let Some(net) = dev_x.net(term) else {
                                        ok = false;
                                        break;
                                    };
                                    let partner = s.partner(net);
                                    if !paired_sets.contains(&(
                                        (band_x, half, net, gate),
                                        (band_y, half, partner, gate),
                                    )) {
                                        ok = false;
                                        break;
                                    }
                                }
                            }
                        }
                        if ok {
                            found.insert(a.clone());
                            found.insert(b.clone());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// What a subcell's layout, `variant`, still refuses for passive rows paired
/// top to bottom: two rows of a capacitor, of capacitor units, or of
/// resistors that a `mirror_y`, or a `half_turn` without `about`, makes each
/// other's images when the subcell has no whole-frame `mirror_y` (without
/// `within`) on its one frame — i.e., passive pairs scoped only to `within`
/// or `half_turn` without a whole-frame `mirror_y`, or in a subcell of frames
/// side by side (which neither mirror the subcell's fill top to bottom nor
/// record `Geometry.twice_axis_y`; proposals/done/frame_fill.md, step 9). A
/// single-frame subcell with a whole-frame `mirror_y` carries
/// `Part.top_to_bottom = true` and is accepted.
pub(crate) fn subcell_capacitor_pairs(variant: &Variant) -> Vec<Diagnostic> {
    let whole_frame_mirror_y = variant.frames.len() == 1
        && variant
            .frame(variant.frames[0])
            .symmetry
            .iter()
            .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none());
    if whole_frame_mirror_y {
        return Vec::new();
    }
    let passive_pair = |a: Id, b: Id| match (&variant.thing(a).def, &variant.thing(b).def) {
        (Def::Capacitors(_), Def::Capacitors(_)) => Some(("rows of a capacitor", "")),
        (Def::CapacitorUnits(_), Def::CapacitorUnits(_)) => Some((
            "rows of capacitor units",
            ", or the pair in a row of units with an axis (`|`)",
        )),
        (Def::Resistors(_), Def::Resistors(_)) => Some((
            "rows of resistors",
            ", or the pair in a row of resistors with an axis (`|`)",
        )),
        _ => None,
    };
    let label = |id: Id| {
        variant
            .thing(id)
            .label
            .clone()
            .unwrap_or_else(|| "a row".to_string())
    };
    let several = variant.frames.len() > 1;
    let mut found = Vec::new();
    for &frame in &variant.frames {
        for s in &variant.frame(frame).symmetry {
            let pictures = match s.kind {
                SymmetryKind::MirrorY => true,
                SymmetryKind::HalfTurn => s.about.is_none(),
                SymmetryKind::MirrorX => false,
            };
            if !pictures {
                continue;
            }
            for &(a, b) in &s.judged.lines {
                if a != b
                    && let Some((kind, extra)) = passive_pair(a, b)
                {
                    let message = if several {
                        format!(
                            "this `{}` makes the {kind} `{}` and `{}` each other's images in a \
                             subcell of frames side by side: a subcell with several frames has no \
                             single top-to-bottom axis; draw the two rows in a single-frame \
                             subcell with a whole-frame `mirror_y`, in the block's own \
                             layout{extra}",
                            s.kind.word(),
                            label(a),
                            label(b)
                        )
                    } else {
                        format!(
                            "this `{}` makes the {kind} `{}` and `{}` each other's images in a \
                             subcell without a whole-frame `mirror_y`: pairing passive rows top \
                             to bottom in a subcell requires a whole-frame `mirror_y` (without \
                             `within`) on its one frame so its fill and recorded axis height \
                             mirror top to bottom; add a whole-frame `mirror_y`, draw the two \
                             rows in the block's own layout{extra}",
                            s.kind.word(),
                            label(a),
                            label(b)
                        )
                    };
                    found.push(Diagnostic::new(s.range, message));
                }
            }
        }
    }
    found
}

/// What a `mirror_y`, or a `half_turn` without `about`, of `variant`'s frames
/// can't make of a row of capacitor units: an image that the rows' placement
/// can't take as one row of units pictured top to bottom from another
/// (stick_declarations' `DeclaredFrame.images`): a row of units its own
/// image, whose legs would leave both ways; two whose legs leave on one
/// side, which a turn top to bottom sends the other way; and a row of units
/// and a row of another kind, a row of a capacitor's among them, as two
/// rows that are images are drawn alike. Each refused at the statement,
/// once for each two rows (stick_format.md, "Passive rows").
pub(crate) fn unit_images(variant: &Variant) -> Vec<Diagnostic> {
    let units = |id: Id| match &variant.thing(id).def {
        Def::CapacitorUnits(u) => Some(u),
        _ => None,
    };
    let mut found = Vec::new();
    for &frame in &variant.frames {
        for s in &variant.frame(frame).symmetry {
            let pictures = match s.kind {
                SymmetryKind::MirrorY => true,
                SymmetryKind::HalfTurn => s.about.is_none(),
                SymmetryKind::MirrorX => false,
            };
            if !pictures {
                continue;
            }
            for &(a, b) in &s.judged.lines {
                let why = match (units(a), units(b)) {
                    (None, None) => continue,
                    (Some(_), Some(_)) if a == b => format!(
                        "{} its own image, whose legs, which leave it on one side, would leave \
                         it on both",
                        variant.name(a)
                    ),
                    (Some(x), Some(y)) if x.legs == y.legs => format!(
                        "{} and {} each other's images, whose legs both leave {}, where a turn \
                         top to bottom sends one row's legs to the other side: write the one's \
                         `legs` the other way",
                        variant.name(a),
                        variant.name(b),
                        match x.legs {
                            Side::Up => "up",
                            Side::Down => "down",
                        }
                    ),
                    (Some(_), Some(_)) => continue,
                    _ => format!(
                        "{} and {} each other's images, a row of capacitor units and a row of \
                         another kind, which aren't drawn alike",
                        variant.name(a),
                        variant.name(b)
                    ),
                };
                found.push(Diagnostic::new(
                    s.range,
                    format!("this `{}` makes {why}", s.kind.word()),
                ));
            }
        }
    }
    found
}

/// What a `mirror_y`, or a `half_turn` without `about`, of `variant`'s frames
/// can't make of a row of resistors: an image that the rows' placement can't
/// take as one row of resistors pictured top to bottom from another
/// (`DeclaredFrame.images`): a row of resistors its own image (or paired with
/// its own `body` rail), whose tap stands on one side; two whose taps stand
/// on the same side, where a turn top to bottom sends one row's tap to the
/// other side; a row of resistors with an axis (`|`) paired top to bottom
/// with another row of resistors; and a row of resistors paired with a band
/// of another kind (giving a specific hint when both resistor rows set the
/// same `tap` side and shift their `body` rails out of alignment so one row
/// pairs with the other's `body` rail). Each refused at the statement, once
/// for each pair (stick_format.md, "Passive rows").
pub(crate) fn resistor_images(variant: &Variant) -> Vec<Diagnostic> {
    let resistors = |id: Id| match &variant.thing(id).def {
        Def::Resistors(r) => Some(r),
        _ => None,
    };
    let side = |s: Side| match s {
        Side::Up => "up",
        Side::Down => "down",
    };
    let opposite = |s: Side| match s {
        Side::Up => Side::Down,
        Side::Down => Side::Up,
    };
    let mut found = Vec::new();
    for &frame in &variant.frames {
        let mut body_owner: BTreeMap<Id, (Id, Side)> = BTreeMap::new();
        for &id in &variant.frame(frame).rows {
            if let Def::Resistors(r) = &variant.thing(id).def {
                body_owner.insert(r.body, (id, r.tap));
            }
        }
        let row_pos = |id: Id| {
            variant
                .frame(frame)
                .rows
                .iter()
                .position(|&r| r == id)
                .unwrap_or(usize::MAX)
        };
        let flip_hint = |r1: Id, r2: Id, tap: Side| -> String {
            let (upper, lower) = if row_pos(r1) <= row_pos(r2) {
                (r1, r2)
            } else {
                (r2, r1)
            };
            let (inward, outward) = match tap {
                Side::Down => (lower, upper),
                Side::Up => (upper, lower),
            };
            format!(
                "write `tap = {:?}` on {} (taps inward) or on {} (taps outward)",
                side(opposite(tap)),
                variant.name(inward),
                variant.name(outward),
            )
        };
        for s in &variant.frame(frame).symmetry {
            let pictures = match s.kind {
                SymmetryKind::MirrorY => true,
                SymmetryKind::HalfTurn => s.about.is_none(),
                SymmetryKind::MirrorX => false,
            };
            if !pictures {
                continue;
            }
            let mut reported_shifted: BTreeSet<(Id, Id)> = BTreeSet::new();
            for &(a, b) in &s.judged.lines {
                let why = match (resistors(a), resistors(b)) {
                    (None, None) => continue,
                    (Some(x), Some(_)) if a == b => format!(
                        "{} its own image, whose tap stands on one side ({}), so it can't be its \
                         own top-to-bottom image",
                        variant.name(a),
                        side(x.tap)
                    ),
                    (Some(x), Some(y)) if x.tap == y.tap => format!(
                        "{} and {} each other's images, whose taps both stand {}, where a turn \
                         top to bottom sends one row's tap to the other side: {}",
                        variant.name(a),
                        variant.name(b),
                        side(x.tap),
                        flip_hint(a, b, x.tap),
                    ),
                    (Some(x), Some(y))
                        if x.pattern.right.is_some() || y.pattern.right.is_some() =>
                    {
                        let axed = if x.pattern.right.is_some() { a } else { b };
                        format!(
                            "{} and {} each other's images, where {} has an axis (`|`): a row of \
                             resistors with an axis mirrors its resistors left to right, and each \
                             resistor is drawn once",
                            variant.name(a),
                            variant.name(b),
                            variant.name(axed)
                        )
                    }
                    (Some(_), Some(_)) => continue,
                    (Some(x), None) | (None, Some(x)) => {
                        let (res_id, other_id) = if resistors(a).is_some() {
                            (a, b)
                        } else {
                            (b, a)
                        };
                        match body_owner.get(&other_id) {
                            Some(&(owner_id, _)) if owner_id == res_id => format!(
                                "{} and its own `body` rail, {}, each other's images: a row of \
                                 resistors' tap stands on one side ({}), so it can't be its own \
                                 top-to-bottom image",
                                variant.name(res_id),
                                variant.name(other_id),
                                side(x.tap)
                            ),
                            Some(&(owner_id, owner_tap)) if owner_tap == x.tap => {
                                let key = if res_id < owner_id {
                                    (res_id, owner_id)
                                } else {
                                    (owner_id, res_id)
                                };
                                if !reported_shifted.insert(key) {
                                    continue;
                                }
                                format!(
                                    "{} and {} (the `body` rail of {}) each other's images, \
                                     because {} and {} both set `tap = {:?}`, shifting their \
                                     `body` rails out of alignment: {}",
                                    variant.name(res_id),
                                    variant.name(other_id),
                                    variant.name(owner_id),
                                    variant.name(res_id),
                                    variant.name(owner_id),
                                    side(x.tap),
                                    flip_hint(res_id, owner_id, x.tap),
                                )
                            }
                            _ => format!(
                                "{} and {} each other's images, a row of resistors and a row of \
                                 another kind, which aren't drawn alike",
                                variant.name(a),
                                variant.name(b)
                            ),
                        }
                    }
                };
                found.push(Diagnostic::new(
                    s.range,
                    format!("this `{}` makes {why}", s.kind.word()),
                ));
            }
        }
    }
    found
}
