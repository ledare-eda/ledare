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
//! where it stands beyond it. A column in brackets with contacts or gate
//! straps of a run is a landing on the run, which that run makes; nothing
//! else may join the column at that line.

use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Id, Item, Join, Landing, RailJoin, StatementKind, Strap, StrapJoin,
};

use super::Expander;

/// Where a column joins a line.
pub(super) struct Station {
    /// Its node's name.
    pub name: String,
    /// The line's own part of a column's piece's name: its label.
    pub line_part: String,
    /// The lowest and the highest layers that meet there, the column's
    /// included.
    pub bottom: String,
    pub top: String,
    /// The rail that it lands on, and the end of the rail beyond which it
    /// stands, `None` where it stands within the rail's ends.
    pub rail: Option<(Id, Option<Edge>)>,
    /// Whether it is a landing on a run, in brackets with contacts or gate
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

/// Whether an item in brackets holds contacts or gate straps, among which
/// its columns land.
pub(super) fn holds_sets<J>(item: &Item<J>, set: impl Fn(&J) -> bool) -> bool {
    matches!(item, Item::Group(joins) if joins.iter().any(set))
}

impl Expander<'_> {
    /// Finds every station, or refuses it at its places.
    pub(super) fn find_stations(&mut self) {
        let variant = self.variant;
        let mut joiners: Vec<(Id, Joiner)> = Vec::new();
        for (i, thing) in variant.things.iter().enumerate() {
            let id = Id(i as u32);
            match &thing.def {
                Def::Wire(wire) => {
                    let words =
                        format!("the wire of {:?} on {}", wire.net, variant.name(wire.track));
                    for item in &wire.joins {
                        let landing =
                            holds_sets(item, |j| matches!(j, Join::Contacts(_) | Join::Gate(_)));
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
                let landing = holds_sets(item, |j| {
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
        let mut layers: std::collections::BTreeMap<(Id, Id), Vec<String>> = Default::default();
        for (column, joiner) in joiners {
            let key = (column, joiner.line);
            let c = variant.column(column);
            layers
                .entry(key)
                .or_insert_with(|| vec![c.layer.clone()])
                .push(joiner.layer.clone());
            let rail = joiner.rail.map(|rail| (rail, self.beyond(column, rail)));
            match self.stations.get_mut(&key) {
                Some(station) => {
                    station.landing |= joiner.landing;
                    if station.rail.is_none() {
                        station.rail = rail;
                    }
                }
                None => {
                    let name = match &variant.thing(joiner.via).label {
                        Some(label) => label.clone(),
                        None => format!("{}@{}", self.label(column), joiner.what),
                    };
                    let how = if joiner.landing || joiner.rail.is_some() {
                        "lands on"
                    } else {
                        "joins"
                    };
                    let words = format!("where {} {how} {}", variant.name(column), joiner.words);
                    self.stations.insert(
                        key,
                        Station {
                            name,
                            line_part: self.label(joiner.line),
                            bottom: String::new(),
                            top: String::new(),
                            rail,
                            landing: joiner.landing,
                            range: variant.thing(joiner.via).range,
                            words,
                        },
                    );
                }
            }
        }
        for (key, found) in layers {
            let mut levels: Vec<(usize, String)> = Vec::new();
            for layer in found {
                match self.metal(&layer) {
                    Some(level) => levels.push((level, layer)),
                    None => {
                        let range = self.stations[&key].range;
                        self.fail(range, format!("{layer} is none of the PDK's metals"));
                    }
                }
            }
            levels.sort();
            let (Some(low), Some(high)) = (levels.first(), levels.last()) else {
                continue;
            };
            let (low, high) = (low.1.clone(), high.1.clone());
            let station = self.stations.get_mut(&key).expect("a station");
            station.bottom = low;
            station.top = high;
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
        let rail = station.rail;
        if !self.claim(&name, range) {
            return Some(name);
        }
        match rail {
            Some((rail, None)) => {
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
            _ if bottom == top => {
                let kind = node_junction(&name, &top);
                self.node(kind, &name, range, format!("the junction {words}"));
            }
            _ => {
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

/// Whether `above(a, b)` orders two joins of one column in two frames,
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
    /// its part of a piece's name and its line. Within a frame the order
    /// of the frame's lines places them; between two frames, whose heights
    /// the text doesn't relate (stick_format.md, "The layout and its
    /// frames"), an `above(a, b)` between two of its joins, labelled `via`s.
    /// Where neither orders two of them, or the statements order them in a
    /// circle, it is refused, as no gap that the lowering chooses may
    /// reverse a column's segment.
    pub(super) fn column_order(&mut self, column: Id) -> Option<Vec<(String, String, Id)>> {
        let variant = self.variant;
        let joins: Vec<(Id, Height, String, String)> = self
            .stations
            .iter()
            .filter(|((c, _), _)| *c == column)
            .map(|(&(_, line), s)| {
                (
                    line,
                    self.lines.height(line).unwrap_or_default(),
                    s.name.clone(),
                    s.line_part.clone(),
                )
            })
            .collect();
        let n = joins.len();
        let mut above = vec![vec![false; n]; n];
        for i in 0..n {
            for j in 0..n {
                let (a, b) = (joins[i].1, joins[j].1);
                above[i][j] = a.0 == b.0 && (a.1, a.2) < (b.1, b.2);
            }
        }
        for statement in &variant.statements {
            let StatementKind::Above { a, b, .. } = statement.kind else {
                continue;
            };
            if !orders_a_column(variant, a, b) || variant.via(a).column != column {
                continue;
            }
            let at = |via: Id| {
                let line = line_of_via(variant, via)?;
                joins.iter().position(|j| j.0 == line)
            };
            if let (Some(i), Some(j)) = (at(a), at(b)) {
                above[i][j] = true;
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
                            "the `above` statements order the joins of {} in a circle",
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
                             `above(x, y)` for the one above",
                            variant.name(column),
                            variant.name(joins[i].0),
                            variant.name(joins[j].0),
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
                .map(|i| (joins[i].2.clone(), joins[i].3.clone(), joins[i].0))
                .collect(),
        )
    }
}
