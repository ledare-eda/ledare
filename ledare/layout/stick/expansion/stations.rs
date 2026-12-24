// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where each column joins a line: one node for each column and each line,
//! a track, a rail or the line that a strap stands on, whatever joins it
//! there ([`Station`]). It is found before anything is made, as a column's
//! segments, which its definition makes, name the nodes that what joins it
//! makes later in the text.
//!
//! A station is a via from the lowest of the layers that meet there to the
//! highest, the column's among them, or a junction where they are one
//! layer. On a rail, it stands at a pin of the rail where the column stands
//! within the rail's ends, and on the rail's metal taken on beyond an end
//! where it stands beyond it. A column in an `among` with contacts or gate
//! straps of a run is a landing on the run, which that run makes; nothing
//! else may join the column at that line.

use std::collections::BTreeMap;

use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Id, Item, Join, Landing, RailJoin, StatementKind, Strap, StrapJoin, pairs,
};

use super::Expander;

/// Grouping key for a column's stations: one line, or a cross-frame group of
/// aligned rails held at one height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum StationKey {
    Line(Id),
    Aligned(usize),
}

/// Where a column joins a line (or a group of aligned rails at one height).
pub(super) struct Station {
    /// Its node's name.
    pub name: String,
    /// The line's own part of a column's piece's name: its label.
    pub line_part: String,
    /// The lowest and the highest layers that meet there, the column's
    /// included.
    pub bottom: String,
    pub top: String,
    /// The rail of this `(column, line)` entry that it lands on, and the end
    /// of the rail beyond which it stands, `None` where it stands within the
    /// rail's ends.
    pub rail: Option<(Id, Option<Edge>)>,
    /// The rail within whose ends this station lands (`Via.at` on a pin of
    /// that rail), shared across every `(column, line)` entry merged into the
    /// same station.
    pub within_rail: Option<Id>,
    /// Whether this station merges joins on two or more aligned rails in
    /// different frames.
    pub merged: bool,
    /// Whether it is a landing on a run, in an `among` with contacts or gate
    /// straps, which the run makes.
    pub landing: bool,
    /// The place and the words of what joins it first in the text.
    pub range: Span,
    pub words: String,
}

/// What joins a column at a line.
struct Joiner {
    via: Id,
    line: Id,
    layer: String,
    landing: bool,
    rail: Option<Id>,
    /// What joins it in its name: a track's, a rail's or a strap's.
    what: String,
    /// And in the diagram's words.
    words: String,
}

/// How a strap joins what it lists.
pub(super) enum StrapKind {
    /// Each contact of a row to the gate strap beside it.
    Diode,
    /// Things one above the other.
    Rows,
    /// Things side by side, at the height of `line`, or of none where the
    /// strap lists columns alone.
    Beside(Option<Id>),
}

/// How `strap` joins what it lists, of `variant`.
pub(super) fn strap_kind(variant: &stick_frontend::variant::Variant, strap: &Strap) -> StrapKind {
    let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
    let mut bands = Vec::new();
    let mut sets = true;
    for join in &joins {
        match join {
            StrapJoin::Contacts(c) => bands.push((c.of, c.net.as_str(), false)),
            StrapJoin::Gate(g) => bands.push((g.of, g.net.as_str(), true)),
            _ => sets = false,
        }
    }
    if sets {
        if let [(a, an, false), (b, bn, true)] = bands[..]
            && a == b
            && an == bn
            && matches!(variant.thing(a.band).def, Def::Row(_))
        {
            return StrapKind::Diode;
        }
        let mut distinct: Vec<Id> = bands.iter().map(|(of, ..)| of.band).collect();
        distinct.dedup();
        if distinct.len() > 1 {
            return StrapKind::Rows;
        }
    }
    let line = joins
        .iter()
        .find_map(|j| match j {
            StrapJoin::Rail(Landing { rail, .. }) => Some(*rail),
            _ => None,
        })
        .or_else(|| {
            joins.iter().find_map(|j| match j {
                StrapJoin::Contacts(c) => Some(c.of.band),
                StrapJoin::Gate(g) => Some(g.of.band),
                _ => None,
            })
        });
    StrapKind::Beside(line)
}

/// Whether the columns of `item` land on the run: an `among`'s, which holds
/// contacts or gate straps, `set` saying which joins are, and one whose side is
/// open.
pub(super) fn lands<J>(item: &Item<J>, set: impl Fn(&J) -> bool) -> bool {
    match item {
        Item::One(_) => false,
        Item::Group(joins) => joins.iter().any(set),
        Item::Open(_) => true,
    }
}

impl Expander<'_> {
    fn station_key(&self, line: Id) -> StationKey {
        match self.aligned_rails.get(&line) {
            Some(&group) => StationKey::Aligned(group),
            None => StationKey::Line(line),
        }
    }

    /// Finds every station, or refuses it at its places.
    pub(super) fn find_stations(&mut self) {
        let variant = self.variant;
        for (range, message) in variant.aligned_rail_column_problems(&self.aligned_groups) {
            self.fail(range, message);
        }
        if !self.diagnostics.is_empty() {
            return;
        }
        let mut joiners: Vec<(Id, Joiner)> = Vec::new();
        for (i, thing) in variant.things.iter().enumerate() {
            let id = Id(i as u32);
            match &thing.def {
                Def::Wire(wire) => {
                    let words =
                        format!("the wire of {:?} on {}", wire.net, variant.name(wire.track));
                    for item in &wire.joins {
                        let landing =
                            lands(item, |j| matches!(j, Join::Contacts(_) | Join::Gate(_)));
                        for join in item.joins() {
                            if let Join::Via(via) = join {
                                joiners.push((
                                    variant.via(*via).column,
                                    Joiner {
                                        via: *via,
                                        line: wire.track,
                                        layer: wire.layer.clone(),
                                        landing,
                                        rail: None,
                                        what: self.label(wire.track),
                                        words: words.clone(),
                                    },
                                ));
                            }
                        }
                    }
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        if let RailJoin::Via(via) = join {
                            joiners.push((
                                variant.via(*via).column,
                                Joiner {
                                    via: *via,
                                    line: id,
                                    layer: "m1".to_string(),
                                    landing: false,
                                    rail: Some(id),
                                    what: self.label(id),
                                    words: variant.name(id),
                                },
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in super::all_straps(variant) {
            let StrapKind::Beside(line) = strap_kind(variant, strap) else {
                continue;
            };
            // `resolve` refuses a strap of columns alone, at no height.
            let Some(line) = line else {
                continue;
            };
            let name = self.strap_name(strap);
            for item in &strap.joins {
                let landing = lands(item, |j| {
                    matches!(j, StrapJoin::Contacts(_) | StrapJoin::Gate(_))
                });
                for join in item.joins() {
                    if let StrapJoin::Via(via) = join {
                        joiners.push((
                            variant.via(*via).column,
                            Joiner {
                                via: *via,
                                line,
                                layer: strap.layer.clone(),
                                landing,
                                rail: None,
                                what: name.clone(),
                                words: format!("the strap {name}"),
                            },
                        ));
                    }
                }
            }
        }
        joiners.sort_by_key(|(_, j)| variant.thing(j.via).range.start);
        let mut grouped: BTreeMap<(Id, StationKey), Vec<Joiner>> = BTreeMap::new();
        for (column, joiner) in joiners {
            let key = (column, self.station_key(joiner.line));
            grouped.entry(key).or_default().push(joiner);
        }
        for ((column, _), group) in grouped {
            let c = variant.column(column);
            let mut found = vec![c.layer.clone()];
            for joiner in &group {
                found.push(joiner.layer.clone());
            }
            let first = &group[0];
            let range = variant.thing(first.via).range;
            let mut levels: Vec<(usize, String)> = Vec::new();
            for layer in found {
                match self.metal(&layer) {
                    Some(level) => levels.push((level, layer)),
                    None => {
                        self.fail(range, format!("{layer} is none of the PDK's metals"));
                    }
                }
            }
            let (bottom, top) = {
                levels.sort();
                match (levels.first(), levels.last()) {
                    (Some(low), Some(high)) => (low.1.clone(), high.1.clone()),
                    _ => (String::new(), String::new()),
                }
            };
            let mut distinct_lines: Vec<Id> = Vec::new();
            for joiner in &group {
                if !distinct_lines.contains(&joiner.line) {
                    distinct_lines.push(joiner.line);
                }
            }
            let merged = distinct_lines.len() > 1;
            let name = if merged {
                group
                    .iter()
                    .find_map(|j| variant.thing(j.via).label.clone())
                    .unwrap_or_else(|| format!("{}@{}", self.label(column), first.what))
            } else {
                match &variant.thing(first.via).label {
                    Some(label) => label.clone(),
                    None => format!("{}@{}", self.label(column), first.what),
                }
            };
            let line_part = self.label(first.line);
            let landing = group.iter().any(|j| j.landing);
            if landing && group.len() > 1 {
                self.fail(
                    range,
                    format!(
                        "{} lands here on a run beside its contacts or gate straps, and is \
                         joined at that height by something else too, which a landing can't be",
                        variant.name(column)
                    ),
                );
            }
            let within_rail = group
                .iter()
                .find_map(|j| j.rail.filter(|&r| self.beyond(column, r).is_none()));
            let words = if merged {
                let how = if landing || group.iter().any(|j| j.rail.is_some()) {
                    "lands on"
                } else {
                    "joins"
                };
                let mut targets: Vec<&str> = Vec::new();
                for joiner in &group {
                    if !targets.contains(&joiner.words.as_str()) {
                        targets.push(joiner.words.as_str());
                    }
                }
                format!(
                    "where {} {how} {}",
                    variant.name(column),
                    targets.join(" and ")
                )
            } else {
                let how = if first.landing || first.rail.is_some() {
                    "lands on"
                } else {
                    "joins"
                };
                format!("where {} {how} {}", variant.name(column), first.words)
            };
            for line in distinct_lines {
                let rail = group
                    .iter()
                    .find_map(|j| (j.line == line).then_some(j.rail).flatten())
                    .map(|r| (r, self.beyond(column, r)));
                self.stations.insert(
                    (column, line),
                    Station {
                        name: name.clone(),
                        line_part: line_part.clone(),
                        bottom: bottom.clone(),
                        top: top.clone(),
                        rail,
                        within_rail,
                        merged,
                        landing,
                        range,
                        words: words.clone(),
                    },
                );
            }
            // `resolve` refuses a landing that something else joins at its
            // height, and a column on m1 that lands on a rail.
        }
    }

    /// The end of `rail` beyond which `column` stands, as `columns` places
    /// them, or `None` where it stands within the rail's ends.
    fn beyond(&self, column: Id, rail: Id) -> Option<Edge> {
        let at = self.lines.column.get(&column)?;
        let (left, right) = self.lines.ends.get(&rail)?;
        if at < left {
            Some(Edge::Left)
        } else if at > right {
            Some(Edge::Right)
        } else {
            None
        }
    }

    /// The node of the station where `column` joins `line`, made once,
    /// unless it is a landing, which its run makes: a via, at a pin of the
    /// rail where it lands within the rail's ends, or a junction.
    pub(super) fn station_node(&mut self, column: Id, line: Id) -> Option<String> {
        let station = self.stations.get(&(column, line))?;
        let name = station.name.clone();
        if station.landing || self.made.contains(&name) {
            return Some(name);
        }
        self.made.insert(name.clone());
        let (bottom, top, range, words) = (
            station.bottom.clone(),
            station.top.clone(),
            station.range,
            station.words.clone(),
        );
        let within_rail = station.within_rail;
        if !self.claim(&name, range) {
            return Some(name);
        }
        match within_rail {
            Some(rail) => {
                let Some(source) = self.rail_contact(rail, range).map(|c| c.name.clone()) else {
                    return Some(name);
                };
                let pin = format!("{name}.pin");
                let at = format!("the pin of {} {words}", self.variant.name(rail));
                if self.rail_pin(&pin, &source, range, at) {
                    let kind = self.via(&name, &bottom, &top, Some(&pin));
                    self.node(kind, &name, range, format!("the via {words}"));
                }
            }
            None if bottom == top => {
                let kind = node_junction(&name, &top);
                self.node(kind, &name, range, format!("the junction {words}"));
            }
            None => {
                let kind = self.via(&name, &bottom, &top, None);
                self.node(kind, &name, range, format!("the via {words}"));
            }
        }
        Some(name)
    }
}

/// Where a line stands top to bottom ([`crate::lines::Lines::height`]).
type Height = (usize, usize, usize);

/// A junction named `name` on `layer`.
pub(super) fn node_junction(
    name: &str,
    layer: &str,
) -> graph_rust_proto::ledare::routing::node::Kind {
    graph_rust_proto::ledare::routing::node::Kind::Junction(Box::new(
        graph_rust_proto::ledare::routing::Junction {
            name: name.to_string(),
            layer: layer.to_string(),
            ..Default::default()
        },
    ))
}

/// The line where `via`, a column's join, joins it: its wire's track, its
/// rail, or the line of its side-by-side strap.
pub(super) fn line_of_via(variant: &stick_frontend::variant::Variant, via: Id) -> Option<Id> {
    match variant.via(via).of {
        Some(of) => match &variant.thing(of).def {
            Def::Wire(wire) => Some(wire.track),
            _ => Some(of),
        },
        None => super::all_straps(variant).find_map(|strap| {
            let holds = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, StrapJoin::Via(v) if *v == via));
            match strap_kind(variant, strap) {
                StrapKind::Beside(line) if holds => line,
                _ => None,
            }
        }),
    }
}

/// Whether a `top_to_bottom` that names `a` and `b` orders two joins of one column in two frames,
/// which the column's segments state ([`Expander::column_order`]).
pub(super) fn orders_a_column(variant: &stick_frontend::variant::Variant, a: Id, b: Id) -> bool {
    let (Def::Via(x), Def::Via(y)) = (&variant.thing(a).def, &variant.thing(b).def) else {
        return false;
    };
    let frame = |via: Id| line_of_via(variant, via).and_then(|line| variant.thing(line).frame);
    x.column == y.column && frame(a).is_some() && frame(b).is_some() && frame(a) != frame(b)
}

impl Expander<'_> {
    /// The places where `column` joins a line, top to bottom: each node,
    /// its part of a piece's name and its lines (more than one where aligned
    /// rails in different frames share one station). Within a frame the order
    /// of the frame's lines places them; between two frames, whose heights
    /// the text doesn't relate (stick_format.md, "The layout and its
    /// frames"), a `top_to_bottom` that names two of its joins, labelled `via`s,
    /// neighbours in it or not.
    /// Joins on rails held level by `align_axes` or inter-frame rail straps
    /// merge into one station; a `top_to_bottom` of the two, or two
    /// unordered stops or a cycle, is refused.
    pub(super) fn column_order(&mut self, column: Id) -> Option<Vec<(String, String, Vec<Id>)>> {
        let variant = self.variant;
        struct Stop {
            key: StationKey,
            lines: Vec<Id>,
            heights: Vec<Height>,
            name: String,
            line_part: String,
        }
        let mut by_key: BTreeMap<StationKey, Stop> = BTreeMap::new();
        for (&(c, line), s) in &self.stations {
            if c != column {
                continue;
            }
            let key = self.station_key(line);
            let height = self.lines.height(line).unwrap_or_default();
            by_key
                .entry(key)
                .and_modify(|stop| {
                    stop.lines.push(line);
                    stop.heights.push(height);
                })
                .or_insert_with(|| Stop {
                    key,
                    lines: vec![line],
                    heights: vec![height],
                    name: s.name.clone(),
                    line_part: s.line_part.clone(),
                });
        }
        let stops: Vec<Stop> = by_key.into_values().collect();
        let n = stops.len();
        let mut above = vec![vec![false; n]; n];
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                above[i][j] = stops[i].heights.iter().any(|&a| {
                    stops[j]
                        .heights
                        .iter()
                        .any(|&b| a.0 == b.0 && (a.1, a.2) < (b.1, b.2))
                });
            }
        }
        for statement in &variant.statements {
            let StatementKind::TopToBottom { items, .. } = &statement.kind else {
                continue;
            };
            for (a, b) in pairs(items) {
                if !orders_a_column(variant, a, b) || variant.via(a).column != column {
                    continue;
                }
                let at = |via: Id| {
                    let line = line_of_via(variant, via)?;
                    let pos = stops.iter().position(|s| s.lines.contains(&line))?;
                    Some((pos, line))
                };
                if let (Some((i, la)), Some((j, lb))) = (at(a), at(b)) {
                    if i == j {
                        let by = match stops[i].key {
                            StationKey::Aligned(g) => self.aligned_groups[g].by.by_phrase(),
                            StationKey::Line(_) => "frame alignment",
                        };
                        self.fail(
                        statement.range,
                        format!(
                            "{} and {} stand at one height, as {} and {} are held level by {by}: \
                             neither can stand above the other; an order names one of the two at most",
                            variant.name(a),
                            variant.name(b),
                            variant.name(la),
                            variant.name(lb),
                        ),
                    );
                        return None;
                    }
                    above[i][j] = true;
                }
            }
        }
        let range = variant.thing(column).range;
        let mut left: Vec<usize> = (0..n).collect();
        let mut order = Vec::new();
        while !left.is_empty() {
            let tops: Vec<usize> = left
                .iter()
                .copied()
                .filter(|&i| !left.iter().any(|&j| above[j][i]))
                .collect();
            match tops[..] {
                [top] => {
                    order.push(top);
                    left.retain(|&i| i != top);
                }
                [] => {
                    self.fail(
                        range,
                        format!(
                            "the `top_to_bottom` statements order the joins of {} in a circle",
                            variant.name(column)
                        ),
                    );
                    return None;
                }
                [i, j, ..] => {
                    self.fail(
                        range,
                        format!(
                            "{} joins {} and {}, in two frames, whose heights the text doesn't \
                             relate, and no statement says which of its joins there stands \
                             above the other: label them, as `x := via({})`, and write \
                             `top_to_bottom(x, y)` for the one above",
                            variant.name(column),
                            variant.name(stops[i].lines[0]),
                            variant.name(stops[j].lines[0]),
                            self.label(column)
                        ),
                    );
                    return None;
                }
            }
        }
        Some(
            order
                .into_iter()
                .map(|i| {
                    (
                        stops[i].name.clone(),
                        stops[i].line_part.clone(),
                        stops[i].lines.clone(),
                    )
                })
                .collect(),
        )
    }
}
