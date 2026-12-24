// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A strap that lands on a rail's end beyond which the rail's metal 1 is
//! taken on to columns that the strap doesn't list, standing under the
//! strap's run, made a site of the construction catalogue's
//! `rail_end_strap_join` (decisions/routing.md, "A strap that lands on a
//! rail's end, where the rail's metal 1 is taken on beyond that end to a
//! column that the strap doesn't list, ..."): the columns of one net either
//! on the rail's metal taken on, as the text writes them, or on the strap's
//! run, which the lowering chooses with every other choice of its solve.
//!
//! The rail and the strap make their pieces as the text writes them
//! (joins.rs, run/pieces.rs), and this records each landing on a rail's end
//! (`Landed`) and what the rail took on beyond each end (`Beyond`). Once
//! the statements are written, each landing whose columns stand between it
//! and the strap's next join along the line, and whose pieces nothing else
//! of the graph names, is rewritten as a site: the strap's piece between
//! the two and the rail's pieces beyond that end leave the graph, each
//! column's station becomes a junction on its own layer, which its segments
//! keep, and the site's alternatives hold the rest, one instance of the
//! family's for each column, one after another along the line, two
//! columns' parts of the strap's run meeting at a junction of the site's
//! between them (`<site>.between.<k>`). The two landings at the ends of one
//! span of the strap, each on a rail's end taken on toward the other, are
//! one site of both's columns (`spans_joined`), in whose `separate` each
//! column stands on its own rail's metal taken on. The statements that ask
//! a via of a column's join name its instance's via slot
//! (`<station>.station_via`).
//! Where a correspondence maps a site's column onto one that no site
//! holds, or not each of one site's onto each of another's, neither opens,
//! and each keeps the pieces that the text writes.

use std::collections::{BTreeMap, BTreeSet};

use expansion_rust_proto::ledare::stick::{
    AuthoredLine, AuthoredLineSource, Origin, authored_access_leaf, authored_line,
    authored_line_source,
};
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::spatial_order as order;
use graph_rust_proto::ledare::routing::{self as graph, Junction, Node, Pair, node};
use lowering_rust_proto::ledare::lowering::{LineTerm, bound_line, line_term};
use statements_rust_proto::ledare::{Statement, statement};
use stick_frontend::Span;
use stick_frontend::variant::{Edge, Half, Id, Item, Landing, Strap, StrapJoin};

use super::run::Made;
use super::{Expander, origin};
use crate::lines::X;

/// What a rail took on beyond one of its ends: the pin at that end, its
/// pieces from it outward, each with the column whose station it ends at,
/// none for the edge's boundary, and whether it runs on to the cell's edge
/// there (`to`).
pub(super) struct Beyond {
    pub end: String,
    pub pieces: Vec<(String, Option<Id>)>,
    pub to: bool,
}

/// A strap's landing on a rail's end, as its run made it: the strap's name,
/// place, net and layer, the rail, its end, the landing's via, the strap's
/// next stop along its line from the landing, and the columns that the
/// strap lists.
pub(super) struct Landed {
    pub strap: String,
    pub range: Span,
    pub net: String,
    pub layer: String,
    pub rail: Id,
    pub edge: Edge,
    pub landing: String,
    pub next: Option<Next>,
    pub listed: BTreeSet<Id>,
}

/// The strap's next stop from a landing on a rail's end: its node, the
/// strap's piece from the landing to it, and the place that a column
/// between the two stands strictly beyond, toward the landing: a column's
/// own, or the facing end of a band whose contacts or rail it is.
pub(super) struct Next {
    pub node: String,
    pub piece: String,
    pub bound: X,
}

/// A column of a site: its place, its label, which keys its instance, its
/// station, its layer, and the landing whose rail's metal is taken on to
/// it, by its place among its candidate's.
struct Column {
    at: X,
    key: String,
    station: String,
    layer: String,
    rail: usize,
}

/// A landing that may open as a site, or the two at the ends of one span of
/// the strap, with what it rewrites.
struct Candidate {
    /// The landings, by their places among the recorded ones, the left one
    /// first.
    landed: Vec<usize>,
    site: String,
    /// Left to right.
    columns: Vec<Column>,
    /// The rails' pieces beyond their ends, and last the strap's piece.
    pieces: Vec<String>,
    span: graph::Segment,
    /// Of each landing, its rail's width and its rail's end's pin.
    rail_widths: Vec<i64>,
    end_pins: Vec<String>,
    /// The `on_strap` alternative that the layers make.
    on_strap: &'static str,
}

/// The name of the alternative of a site of a span's two landings in which
/// each column stands on its own rail's metal taken on, as the text writes
/// it (`separate_left` of the right landing's columns, `separate_right` of
/// the left one's).
const SEPARATE: &str = "separate";

/// A correspondence's link of two sites: its transform, its pairs of the
/// two's columns' keys, and its pairs of their rails' ends' pins, the
/// lesser site's first.
struct Link {
    transform: Transform,
    keys: BTreeSet<(String, String)>,
    pins: BTreeSet<(String, String)>,
}

/// The `on_strap` alternatives, by the column's layer against the strap's.
const ON_STRAP: [&str; 3] = ["on_strap", "on_strap_from_below", "on_strap_from_above"];

/// The name of the via slot of a column's instance, by its station.
pub(super) fn station_slot(station: &str) -> String {
    constructions::slot_name(station, "station_via")
}

impl Expander<'_> {
    /// Records each landing of `strap`, named `name`, on a rail's end, as
    /// its run made it (`made`) ([`Landed`]).
    pub(super) fn rail_landings(&mut self, strap: &Strap, name: &str, made: &Made) {
        // A column whose side is open may land between the rail and the stop
        // that is held next to it.
        let open = strap.joins.iter().any(|item| matches!(item, Item::Open(_)));
        let joins: Vec<(bool, &StrapJoin)> = strap
            .joins
            .iter()
            .flat_map(|item| {
                let group = matches!(item, Item::Group(_));
                item.joins().iter().map(move |j| (group, j))
            })
            .collect();
        let listed: BTreeSet<Id> = joins
            .iter()
            .filter_map(|(_, join)| match join {
                StrapJoin::Via(via) => Some(self.variant.via(*via).column),
                _ => None,
            })
            .collect();
        for (k, &(group, join)) in joins.iter().enumerate() {
            let StrapJoin::Rail(Landing { rail, .. }) = join else {
                continue;
            };
            let (edge, beside) = match strap.landing_end(k) {
                Some(Half::Left) => (Edge::Left, k.checked_sub(1)),
                Some(Half::Right) => (Edge::Right, Some(k + 1)),
                None => continue,
            };
            let landing = format!("{name}/{}", self.label(*rail));
            let next = beside
                .and_then(|b| joins.get(b))
                .filter(|(other_group, _)| !open && !group && !other_group)
                .and_then(|(_, other)| self.next_stop(other, edge, &landing, made));
            self.rail_landings.push(Landed {
                strap: name.to_string(),
                range: strap.range,
                net: strap.net.clone(),
                layer: strap.layer.clone(),
                rail: *rail,
                edge,
                landing,
                next,
                listed: listed.clone(),
            });
        }
    }

    /// The strap's stop `join`, written next to its landing `landing` on a
    /// rail's `edge` end, as its run `made` it ([`Next`]).
    fn next_stop(&self, join: &StrapJoin, edge: Edge, landing: &str, made: &Made) -> Option<Next> {
        let facing = |band: Id| -> Option<X> {
            let (left, right) = *self.lines.ends.get(&band)?;
            Some(if edge == Edge::Left { right } else { left })
        };
        let bound = match join {
            StrapJoin::Via(via) => *self.lines.column.get(&self.variant.via(*via).column)?,
            StrapJoin::Rail(Landing { rail, .. }) => facing(*rail)?,
            StrapJoin::Contacts(c) => facing(c.of.band)?,
            StrapJoin::Gate(g) => facing(g.of.band)?,
        };
        made.pieces.iter().find_map(|(piece, left, right)| {
            let node = match edge {
                Edge::Left if right == landing => left,
                Edge::Right if left == landing => right,
                _ => return None,
            };
            Some(Next {
                node: node.clone(),
                piece: piece.clone(),
                bound,
            })
        })
    }

    /// Each recorded landing made a site where it may open (the module's
    /// documentation), once `statements` are written, which name its
    /// columns' via slots where they ask a via of a column's join.
    pub(super) fn rail_end_sites(&mut self, statements: &mut [Statement]) {
        let landings = std::mem::take(&mut self.rail_landings);
        let candidates: Vec<Candidate> = landings
            .iter()
            .enumerate()
            .filter_map(|(i, landed)| self.candidate(i, landed))
            .collect();
        let mut candidates = spans_joined(candidates, &landings);
        if candidates.is_empty() {
            return;
        }
        // The stations' sites, until each correspondence maps every column
        // of a site onto one of a site, each of one onto each of another,
        // and a rail's end's pin that it maps onto that site's.
        let links = loop {
            // Each station by its column's key, each rail's end's pin by
            // none.
            let of: BTreeMap<&str, (usize, Option<&str>)> = candidates
                .iter()
                .enumerate()
                .flat_map(|(c, s)| {
                    s.columns
                        .iter()
                        .map(move |col| (col.station.as_str(), (c, Some(col.key.as_str()))))
                        .chain(s.end_pins.iter().map(move |pin| (pin.as_str(), (c, None))))
                })
                .collect();
            let mut out: BTreeSet<usize> = BTreeSet::new();
            // Of each correspondence and two sites, the lesser first, its
            // transform, its pairs of columns' keys and its pairs of their
            // rails' ends' pins.
            let mut links: BTreeMap<(String, usize, usize), Link> = BTreeMap::new();
            for c in &self.graph.correspondences {
                let t = c.transform.as_known().unwrap_or(Transform::MIRROR_X);
                for p in &c.pairs {
                    match (of.get(p.first.as_str()), of.get(p.second.as_str())) {
                        (Some(&(a, ka)), Some(&(b, kb))) => {
                            let (a, ka, pa, b, kb, pb) = if a <= b {
                                (a, ka, &p.first, b, kb, &p.second)
                            } else {
                                (b, kb, &p.second, a, ka, &p.first)
                            };
                            let link =
                                links.entry((c.name.clone(), a, b)).or_insert_with(|| Link {
                                    transform: t,
                                    keys: BTreeSet::new(),
                                    pins: BTreeSet::new(),
                                });
                            match (ka, kb) {
                                (Some(ka), Some(kb)) => {
                                    link.keys.insert((ka.to_string(), kb.to_string()));
                                    if a == b {
                                        link.keys.insert((kb.to_string(), ka.to_string()));
                                    }
                                }
                                (None, None) => {
                                    link.pins.insert((pa.clone(), pb.clone()));
                                    if a == b {
                                        link.pins.insert((pb.clone(), pa.clone()));
                                    }
                                }
                                _ => {
                                    out.extend([a, b]);
                                }
                            }
                        }
                        (Some(&(a, _)), None) | (None, Some(&(a, _))) => {
                            out.insert(a);
                        }
                        (None, None) => {}
                    }
                }
            }
            // Each link a bijection of the two sites' columns.
            for ((_, a, b), Link { keys, .. }) in &links {
                let firsts: BTreeSet<&str> = keys.iter().map(|(x, _)| x.as_str()).collect();
                let seconds: BTreeSet<&str> = keys.iter().map(|(_, y)| y.as_str()).collect();
                let whole = |s: usize, found: &BTreeSet<&str>| {
                    candidates[s].columns.len() == found.len()
                        && candidates[s]
                            .columns
                            .iter()
                            .all(|col| found.contains(col.key.as_str()))
                };
                if keys.len() != firsts.len()
                    || keys.len() != seconds.len()
                    || !whole(*a, &firsts)
                    || !whole(*b, &seconds)
                {
                    out.extend([*a, *b]);
                }
            }
            if out.is_empty() {
                break links;
            }
            let mut k = 0;
            candidates.retain(|_| {
                k += 1;
                !out.contains(&(k - 1))
            });
            if candidates.is_empty() {
                return;
            }
        };
        let family = match constructions::family(constructions::RAIL_END) {
            Ok(f) => f,
            Err(e) => {
                let range = landings[candidates[0].landed[0]].range;
                self.fail(range, e);
                return;
            }
        };
        // What the statements ask a via of: a column's station; and the
        // orders that hold a station on another layer than its column's,
        // the pads of the via at it, which name its via slot.
        let layer_of: BTreeMap<&str, &str> = candidates
            .iter()
            .flat_map(|c| c.columns.iter())
            .map(|col| (col.station.as_str(), col.layer.as_str()))
            .collect();
        let held_by_via = |o: &graph::SpatialOrder, item: &str| {
            layer_of
                .get(item)
                .is_some_and(|layer| !o.layers.is_empty() && !o.layers.iter().any(|l| l == layer))
        };
        let mut asked: BTreeSet<String> = statements
            .iter()
            .flat_map(|s| via_names(s).into_iter())
            .map(String::from)
            .collect();
        for o in &self.graph.orders {
            for item in &o.items {
                if held_by_via(o, item) {
                    asked.insert(item.clone());
                }
            }
        }
        // An order that names a strap's piece, which leaves the graph, names
        // a node of the run that stands for it: across y, the landing's via,
        // which stands on the run's line, as the run is straight; along x,
        // the run's end that faces the order's other items.
        for c in &candidates {
            let landed = &landings[c.landed[0]];
            let next = landed.next.as_ref().expect("a candidate's next stop");
            let (left, right) = if landed.edge == Edge::Left {
                (&next.node, &landed.landing)
            } else {
                (&landed.landing, &next.node)
            };
            for o in &mut self.graph.orders {
                let n = o.items.len();
                let along = o.direction.as_known() == Some(order::Direction::LEFT_TO_RIGHT);
                for (k, item) in o.items.iter_mut().enumerate() {
                    if *item != c.span.name {
                        continue;
                    }
                    *item = match (along, k) {
                        (false, _) => landed.landing.clone(),
                        (true, 0) => right.clone(),
                        (true, _) if k + 1 == n => left.clone(),
                        (true, _) => unreachable!("refused as a candidate"),
                    };
                }
            }
        }
        for o in &mut self.graph.orders {
            let renamed: Vec<String> = o
                .items
                .iter()
                .map(|item| {
                    if held_by_via(o, item) {
                        station_slot(item)
                    } else {
                        item.clone()
                    }
                })
                .collect();
            o.items = renamed;
        }
        let mut sites: Vec<graph::Site> = Vec::new();
        let mut takings: Vec<Vec<constructions::Taking>> = Vec::new();
        for c in &candidates {
            match self.rail_end_site(family, c, &landings, &asked) {
                Ok((site, taking)) => {
                    sites.push(site);
                    takings.push(taking);
                }
                Err(e) => {
                    self.fail(landings[c.landed[0]].range, e);
                    return;
                }
            }
        }
        for ((correspondence, a, b), link) in &links {
            let t = &link.transform;
            let keys: Vec<(String, String)> = link.keys.iter().cloned().collect();
            let done = if a == b {
                constructions::chained_images_taking(
                    family,
                    *t,
                    correspondence,
                    (&mut sites[*a], &takings[*a]),
                    None,
                    &keys,
                )
            } else {
                let (head, tail) = sites.split_at_mut(*b);
                constructions::chained_images_taking(
                    family,
                    *t,
                    correspondence,
                    (&mut head[*a], &takings[*a]),
                    Some((&mut tail[0], &takings[*b])),
                    &keys,
                )
            };
            if let Err(e) = done {
                self.fail(landings[candidates[*a].landed[0]].range, e);
                return;
            }
            // The rails' ends' pins, which the correspondence paired and the
            // alternatives that take the rails' metal on hold, paired in
            // their images.
            let onto = sites[*b].name.clone();
            let back = sites[*a].name.clone();
            for (pa, pb) in &link.pins {
                for (s, other, first, second) in [(*a, &onto, pa, pb), (*b, &back, pb, pa)] {
                    let image = sites[s]
                        .images
                        .iter_mut()
                        .find(|x| x.correspondence == *correspondence && x.site == *other);
                    for m in image.into_iter().flat_map(|x| x.alternatives.iter_mut()) {
                        if m.alternative.starts_with(SEPARATE) {
                            m.nodes.push(Pair {
                                first: first.clone(),
                                second: second.clone(),
                                ..Default::default()
                            });
                        }
                    }
                    if a == b {
                        break;
                    }
                }
            }
            // The junctions between two columns, paired as the columns are.
            let between = |s: usize| -> BTreeMap<(String, String), String> {
                let cols = &candidates[s].columns;
                cols.windows(2)
                    .enumerate()
                    .map(|(k, w)| {
                        (
                            (w[0].key.clone(), w[1].key.clone()),
                            format!("{}.between.{k}", candidates[s].site),
                        )
                    })
                    .collect()
            };
            let (from, onto) = (between(*a), between(*b));
            let image: BTreeMap<&str, &str> =
                keys.iter().map(|(x, y)| (x.as_str(), y.as_str())).collect();
            let mut pairs = Vec::new();
            for ((x, y), node) in &from {
                let (ix, iy) = (image[x.as_str()], image[y.as_str()]);
                let there = onto
                    .get(&(ix.to_string(), iy.to_string()))
                    .or_else(|| onto.get(&(iy.to_string(), ix.to_string())));
                if let Some(there) = there {
                    pairs.push((node.clone(), there.clone()));
                }
            }
            if let Some(c) = self
                .graph
                .correspondences
                .iter_mut()
                .find(|c| c.name == *correspondence)
            {
                for (first, second) in pairs {
                    let known = c.pairs.iter().any(|p| {
                        (p.first == first && p.second == second)
                            || (p.first == second && p.second == first)
                    });
                    if !known {
                        c.pairs.push(Pair {
                            first,
                            second,
                            ..Default::default()
                        });
                    }
                }
            }
        }
        // The graph rewritten: the pieces and the rails' ends' pins out,
        // which the sites' alternatives hold, the stations junctions, the
        // junctions between columns in, and the sites.
        let removed: BTreeSet<String> = candidates
            .iter()
            .flat_map(|c| c.pieces.iter().cloned())
            .collect();
        self.graph.segments.retain(|s| !removed.contains(&s.name));
        self.segments.retain(|o| !removed.contains(&o.name));
        let pins: BTreeSet<&str> = candidates
            .iter()
            .flat_map(|c| c.end_pins.iter().map(String::as_str))
            .collect();
        self.graph.nodes.retain(
            |n| !matches!(&n.kind, Some(node::Kind::Pin(p)) if pins.contains(p.name.as_str())),
        );
        for c in &mut self.graph.correspondences {
            c.pairs
                .retain(|p| !pins.contains(p.first.as_str()) && !pins.contains(p.second.as_str()));
        }
        let mut renamed: BTreeMap<String, String> = BTreeMap::new();
        for c in &candidates {
            let landed = &landings[c.landed[0]];
            for col in &c.columns {
                for n in &mut self.graph.nodes {
                    let is = matches!(&n.kind, Some(node::Kind::Via(v)) if v.name == col.station);
                    if is {
                        *n = junction(&col.station, &col.layer);
                    }
                }
                self.vias.remove(&col.station);
                for o in &mut self.nodes {
                    if o.name == col.station {
                        o.what = format!(
                            "the junction where {} joins the rail's metal taken on beyond its \
                             end, or the strap {}, as the lowering chooses",
                            col.key, landed.strap
                        );
                    }
                }
                renamed.insert(col.station.clone(), station_slot(&col.station));
            }
            for k in 0..c.columns.len().saturating_sub(1) {
                let name = format!("{}.between.{k}", c.site);
                self.graph.nodes.push(junction(&name, &landed.layer));
                self.nodes.push(origin(
                    &name,
                    landed.range,
                    format!(
                        "the junction of the strap {}'s run between {} and {}",
                        landed.strap,
                        c.columns[k].key,
                        c.columns[k + 1].key
                    ),
                ));
            }
        }
        for statement in statements.iter_mut() {
            rename_vias(statement, &renamed);
        }
        for (c, site) in candidates.iter().zip(&sites) {
            let landed = &landings[c.landed[0]];
            self.constructions_made.push(site.name.clone());
            self.site_provenance
                .extend(rail_end_origins(landed, c, site));
        }
        self.graph.sites.extend(sites);
    }

    /// The landing `landed`, by its place `i`, as a site may open of it, or
    /// `None` where it can't (the module's documentation).
    fn candidate(&self, i: usize, landed: &Landed) -> Option<Candidate> {
        let next = landed.next.as_ref()?;
        let beyond = self.rail_beyond.get(&(landed.rail, landed.edge))?;
        if beyond.to || beyond.pieces.is_empty() {
            return None;
        }
        let strap_level = self.metal(&landed.layer)?;
        let mut columns: Vec<Column> = Vec::new();
        let mut relation: Option<&'static str> = None;
        for (_, column) in &beyond.pieces {
            let column = (*column)?;
            if landed.listed.contains(&column) {
                return None;
            }
            let at = *self.lines.column.get(&column)?;
            let between = match landed.edge {
                Edge::Left => at > next.bound,
                _ => at < next.bound,
            };
            if !between {
                return None;
            }
            let station = self.stations.get(&(column, landed.rail))?;
            let layer = self.variant.column(column).layer.clone();
            if station.landing
                || station.merged
                || station.rail != Some((landed.rail, Some(landed.edge)))
                || station.bottom != "m1"
                || station.top != layer
            {
                return None;
            }
            let level = self.metal(&layer)?;
            let made = ON_STRAP[match level.cmp(&strap_level) {
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Less => 1,
                std::cmp::Ordering::Greater => 2,
            }];
            if relation.is_some_and(|r| r != made) {
                return None;
            }
            relation = Some(made);
            columns.push(Column {
                at,
                key: self.label(column),
                station: station.name.clone(),
                layer,
                rail: 0,
            });
        }
        columns.sort_by_key(|c| c.at);
        let span = self
            .graph
            .segments
            .iter()
            .find(|s| s.name == next.piece)?
            .clone();
        let ends: BTreeSet<&str> = [span.start.as_str(), span.end.as_str()].into();
        if span.layer != landed.layer
            || ends != BTreeSet::from([landed.landing.as_str(), next.node.as_str()])
        {
            return None;
        }
        let mut pieces: Vec<String> = beyond.pieces.iter().map(|(p, _)| p.clone()).collect();
        let rail_width = self
            .graph
            .segments
            .iter()
            .find(|s| s.name == pieces[0])
            .map_or(0, |s| s.width);
        pieces.push(span.name.clone());
        let stations: BTreeSet<&str> = columns.iter().map(|c| c.station.as_str()).collect();
        // A station that is a via of the graph's, with nothing at it.
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && stations.contains(v.name.as_str())
                && (v.at.is_some() || v.on.is_set())
            {
                return None;
            }
        }
        if self.names_any(&pieces, &stations) || self.names_pin(&beyond.end, &pieces) {
            return None;
        }
        // An order along x that names the strap's piece between its other
        // items, which no node of the run stands for.
        let middle = self.graph.orders.iter().any(|o| {
            let n = o.items.len();
            o.direction.as_known() == Some(order::Direction::LEFT_TO_RIGHT)
                && o.items
                    .iter()
                    .enumerate()
                    .any(|(k, item)| *item == span.name && k != 0 && k + 1 != n)
        });
        if middle {
            return None;
        }
        Some(Candidate {
            landed: vec![i],
            site: format!("{}.run_on", landed.landing),
            columns,
            pieces,
            span,
            rail_widths: vec![rail_width],
            end_pins: vec![beyond.end.clone()],
            on_strap: relation?,
        })
    }

    /// Whether `self.bound_lines` or `self.authored_interface` references any
    /// segment matching `segment_match` or any node/pin matching `node_match`.
    fn interface_or_bound_lines_name(
        &self,
        segment_match: impl Fn(&str) -> bool,
        node_match: impl Fn(&str) -> bool,
    ) -> bool {
        let term_matches = |term: &LineTerm| match &term.kind {
            Some(line_term::Kind::Segment(seg)) => segment_match(seg),
            Some(line_term::Kind::Node(node)) => node_match(node),
            _ => false,
        };
        if self.bound_lines.iter().any(|bl| match &bl.source {
            Some(bound_line::Source::Single(term)) => term_matches(term),
            Some(bound_line::Source::Midpoint(mid)) => {
                mid.first.as_option().is_some_and(&term_matches)
                    || mid.second.as_option().is_some_and(&term_matches)
            }
            Some(bound_line::Source::Mirror(_)) | None => false,
        }) {
            return true;
        }
        let Some(authored) = self.authored_interface.as_ref() else {
            return false;
        };
        let source_matches = |src: &AuthoredLineSource| match &src.kind {
            Some(authored_line_source::Kind::Segments(segs)) => {
                segs.segments.iter().any(|s| segment_match(s))
            }
            _ => false,
        };
        let line_matches = |line: &AuthoredLine| match &line.kind {
            Some(authored_line::Kind::Single(src)) => source_matches(src),
            Some(authored_line::Kind::Midpoint(mid)) => {
                mid.first.as_option().is_some_and(&source_matches)
                    || mid.second.as_option().is_some_and(&source_matches)
            }
            Some(authored_line::Kind::LocalLandmark(_) | authored_line::Kind::Mirror(_)) | None => {
                false
            }
        };
        authored.ports.iter().any(|port| {
            port.pins.iter().any(|pin| {
                pin.leaves.iter().any(|leaf| match &leaf.kind {
                    Some(authored_access_leaf::Kind::Segments(segs)) => {
                        segs.segments.iter().any(|s| segment_match(s))
                    }
                    Some(authored_access_leaf::Kind::Rail(rail)) => {
                        rail.extra_segments.iter().any(|s| segment_match(s))
                    }
                    Some(authored_access_leaf::Kind::PinNode(node)) => node_match(node),
                    Some(authored_access_leaf::Kind::ChildPin(_)) | None => false,
                })
            })
        }) || authored
            .landmarks
            .iter()
            .any(|lm| lm.line.as_option().is_some_and(&line_matches))
            || authored
                .line_positions
                .iter()
                .any(|lp| lp.line.as_option().is_some_and(&line_matches))
    }

    /// Whether anything of the graph but a segment of its own names one of
    /// `pieces`, which leave the graph for a site's, the rail's pieces and
    /// last the strap's, or asks a via of one of `stations`, which become
    /// junctions: an export, a within, a distance, a copper group, a
    /// correspondence, an authored interface or bound line reference of a
    /// piece, or an order of one of the rail's; an access's envelope, bound
    /// line or a within that holds no points, of a station; or a via standing
    /// at or landing on either.
    fn names_any(&self, pieces: &[String], stations: &BTreeSet<&str>) -> bool {
        let g = &self.graph;
        let piece = |n: &str| pieces.iter().any(|p| p == n);
        // The strap's piece, last, which an order may name, as a node of its
        // run stands for it there (`rail_end_sites`).
        let rail = |n: &str| pieces[..pieces.len() - 1].iter().any(|p| p == n);
        self.interface_or_bound_lines_name(piece, |n| stations.contains(n))
            || g.exports
                .iter()
                .any(|e| piece(&e.segment) || e.parts.iter().any(|p| piece(p)))
            || g.orders.iter().any(|o| o.items.iter().any(|i| rail(i)))
            || g.withins
                .iter()
                .any(|w| piece(&w.item) || (!w.points && stations.contains(w.item.as_str())))
            || g.distances
                .iter()
                .any(|d| piece(&d.first) || piece(&d.second))
            || g.copper_groups.iter().any(|c| {
                c.members.iter().chain(&c.area_waived).any(|m| piece(m))
                    || c.members.iter().any(|m| stations.contains(m.as_str()))
            })
            || g.correspondences
                .iter()
                .any(|c| c.pairs.iter().any(|p| piece(&p.first) || piece(&p.second)))
            || g.accesses.iter().any(|a| {
                a.envelope.iter().any(|v| stations.contains(v.as_str()))
                    || stations.contains(a.landing.as_str())
            })
            || g.nodes.iter().any(|n| match &n.kind {
                Some(node::Kind::Via(v)) => {
                    v.at.as_deref().is_some_and(|at| stations.contains(at))
                        || v.on.as_option().is_some_and(|on| {
                            stations.contains(on.first.as_str())
                                || stations.contains(on.second.as_str())
                        })
                }
                _ => false,
            })
    }

    /// Whether `pin`, a rail's end's pin, is no pin of the graph's, or
    /// anything of the graph but `pieces`, its metal taken on, and a
    /// correspondence's pair names it, which leaves the graph for the
    /// site's alternatives that take that metal on: a correspondence's
    /// centre or an authored interface / bound line reference among them.
    fn names_pin(&self, pin: &str, pieces: &[String]) -> bool {
        let g = &self.graph;
        let is_pin = g
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Pin(p)) if p.name == pin));
        !is_pin
            || self.interface_or_bound_lines_name(|_| false, |n| n == pin)
            || g.segments
                .iter()
                .any(|s| (s.start == pin || s.end == pin) && !pieces.contains(&s.name))
            || g.exports
                .iter()
                .any(|e| e.segment == pin || e.parts.iter().any(|p| p == pin))
            || g.orders.iter().any(|o| o.items.iter().any(|i| i == pin))
            || g.withins.iter().any(|w| w.item == pin)
            || g.distances
                .iter()
                .any(|d| d.first == pin || d.second == pin)
            || g.accesses
                .iter()
                .any(|a| a.pin == pin || a.envelope.iter().any(|v| v == pin))
            || g.nodes.iter().any(|n| match &n.kind {
                Some(node::Kind::Via(v)) => {
                    v.at.as_deref() == Some(pin)
                        || v.on
                            .as_option()
                            .is_some_and(|on| on.first == pin || on.second == pin)
                }
                _ => false,
            })
            || g.copper_groups
                .iter()
                .any(|c| c.members.iter().any(|m| m == pin))
            || g.correspondences.iter().any(|c| {
                c.about
                    .as_option()
                    .is_some_and(|a| a.first == pin || a.second == pin)
            })
    }

    /// The site of `c`, of its landings among `landings`, of the family
    /// `family`, `asked` the names that the statements ask a via of, and
    /// what each of its columns takes in each of its alternatives: of one
    /// landing, the rail's metal taken on from its end (`separate_left` or
    /// `separate_right`) or the strap's run, every column alike; of a
    /// span's two, each column its own rail's metal taken on (`separate`)
    /// or every column the strap's run.
    fn rail_end_site(
        &self,
        family: &constructions_rust_proto::ledare::routing::ConstructionFamily,
        c: &Candidate,
        landings: &[Landed],
        asked: &BTreeSet<String>,
    ) -> Result<(graph::Site, Vec<constructions::Taking>), String> {
        let landed: Vec<&Landed> = c.landed.iter().map(|&i| &landings[i]).collect();
        let first = landed[0];
        let next = first.next.as_ref().expect("a candidate's next stop");
        // The span's left and right ends: a landing on a rail's right end
        // is its left.
        let (left_end, right_end) = if first.edge == Edge::Left {
            (&next.node, &first.landing)
        } else {
            (&first.landing, &next.node)
        };
        let k = c.columns.len();
        let mut ends: Vec<String> = Vec::with_capacity(k + 1);
        ends.push(left_end.clone());
        ends.extend((0..k - 1).map(|i| format!("{}.between.{i}", c.site)));
        ends.push(right_end.clone());
        // What a column of each landing's rail takes on its rail's metal.
        let own_separate = |rail: usize| {
            if landed[rail].edge == Edge::Left {
                "separate_left"
            } else {
                "separate_right"
            }
        };
        let separate = |rail: usize| {
            if landed.len() > 1 {
                SEPARATE
            } else {
                own_separate(rail)
            }
        };
        let mut instances: Vec<(String, constructions::Bindings)> = Vec::new();
        for (i, col) in c.columns.iter().enumerate() {
            let rail = col.rail;
            // The metal taken on from the rail's end, or from the via of the
            // column of the same rail next nearer it.
            let nearer = if landed[rail].edge == Edge::Left {
                c.columns.get(i + 1)
            } else {
                i.checked_sub(1).map(|j| &c.columns[j])
            }
            .filter(|other| other.rail == rail);
            let from = match nearer {
                Some(other) => {
                    constructions::chained_item_name(&c.site, separate(rail), &other.key, "v")
                }
                None => c.end_pins[rail].clone(),
            };
            let mut b = constructions::Bindings::new(
                &col.station,
                &first.net,
                &[
                    ("strap_left", &ends[i]),
                    ("strap_right", &ends[i + 1]),
                    ("rail_end", &from),
                    ("station", &col.station),
                    ("rail", "m1"),
                    ("column", &col.layer),
                    ("strap", &first.layer),
                ],
            );
            if c.span.width != 0 {
                b.widths.insert("strap".into(), c.span.width);
            }
            if c.rail_widths[rail] != 0 {
                b.widths.insert("rail".into(), c.rail_widths[rail]);
            }
            b.left_out = ["separate_left", "separate_right"]
                .into_iter()
                .chain(ON_STRAP)
                .filter(|a| *a != own_separate(rail) && *a != c.on_strap)
                .map(String::from)
                .collect();
            b.vias_named = asked.contains(&col.station);
            if nearer.is_none()
                && let Some(pin) = self.graph.nodes.iter().find(
                    |n| matches!(&n.kind, Some(node::Kind::Pin(p)) if p.name == c.end_pins[rail]),
                )
            {
                b.own_nodes.insert("rail_end".into(), pin.clone());
            }
            instances.push((col.key.clone(), b));
        }
        let keys = || instances.iter().map(|(k, _)| k.as_str());
        let takings = if landed.len() > 1 {
            let each = |name: &dyn Fn(usize) -> &'static str| -> BTreeMap<String, String> {
                c.columns
                    .iter()
                    .map(|col| (col.key.clone(), name(col.rail).to_string()))
                    .collect()
            };
            vec![
                constructions::Taking {
                    name: SEPARATE.to_string(),
                    taken: each(&own_separate),
                },
                constructions::Taking {
                    name: c.on_strap.to_string(),
                    taken: each(&|_| c.on_strap),
                },
            ]
        } else {
            constructions::uniformly(family, keys())
        };
        let site = constructions::chained_taking(family, &c.site, &instances, &takings)?;
        Ok((site, takings))
    }
}

/// `candidates` with the two landings at the ends of one span of a strap
/// made one (`spans_joined`), the left one first, its columns those of both
/// left to right, its pieces both rails' and the span: a site of each would
/// rebuild the span with its own columns alone and keep the other's off
/// it. Where the two's columns interleave, or stand on different sides of
/// the strap's layer, neither opens.
fn spans_joined(candidates: Vec<Candidate>, landings: &[Landed]) -> Vec<Candidate> {
    let mut by_span: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for c in candidates {
        if !by_span.contains_key(&c.span.name) {
            order.push(c.span.name.clone());
        }
        by_span.entry(c.span.name.clone()).or_default().push(c);
    }
    let mut joined = Vec::new();
    for span in order {
        let mut group = by_span.remove(&span).expect("a span's candidates");
        if group.len() == 1 {
            joined.extend(group);
            continue;
        }
        if group.len() != 2 {
            continue;
        }
        // The landing on its rail's right end is the span's left one.
        group.sort_by_key(|c| landings[c.landed[0]].edge != Edge::Right);
        let mut right = group.pop().expect("two candidates");
        let mut left = group.pop().expect("two candidates");
        let apart = left.columns.last().map(|c| c.at) < right.columns.first().map(|c| c.at);
        if landings[left.landed[0]].edge != Edge::Right
            || landings[right.landed[0]].edge != Edge::Left
            || !apart
            || left.on_strap != right.on_strap
        {
            continue;
        }
        for col in &mut right.columns {
            col.rail = 1;
        }
        left.pieces.pop();
        left.pieces.append(&mut right.pieces);
        left.columns.append(&mut right.columns);
        left.landed.append(&mut right.landed);
        left.rail_widths.append(&mut right.rail_widths);
        left.end_pins.append(&mut right.end_pins);
        joined.push(left);
    }
    joined
}

/// A junction named `name` on `layer`, as a node.
fn junction(name: &str, layer: &str) -> Node {
    Node {
        kind: Some(node::Kind::Junction(Box::new(Junction {
            name: name.to_string(),
            layer: layer.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The names of vias that `statement` asks a via of: its cuts' and its end
/// pads' places, and a stated side's via.
fn via_names(statement: &Statement) -> Vec<&str> {
    match &statement.kind {
        Some(statement::Kind::SingleCuts(c)) => c.at.iter().map(String::as_str).collect(),
        Some(statement::Kind::TwoCuts(c)) => c.at.iter().map(String::as_str).collect(),
        Some(statement::Kind::NoEndPads(r)) => r.at.iter().map(String::as_str).collect(),
        Some(statement::Kind::Sided(s)) => vec![s.via.as_str()],
        _ => Vec::new(),
    }
}

/// `statement` with each name that it asks a via of that `renamed` maps
/// named as it maps it.
fn rename_vias(statement: &mut Statement, renamed: &BTreeMap<String, String>) {
    let apply = |at: &mut Vec<String>| {
        for name in at {
            if let Some(slot) = renamed.get(name.as_str()) {
                *name = slot.clone();
            }
        }
    };
    match &mut statement.kind {
        Some(statement::Kind::SingleCuts(c)) => apply(&mut c.at),
        Some(statement::Kind::TwoCuts(c)) => apply(&mut c.at),
        Some(statement::Kind::NoEndPads(r)) => apply(&mut r.at),
        Some(statement::Kind::Sided(s)) => {
            if let Some(slot) = renamed.get(s.via.as_str()) {
                s.via = slot.clone();
            }
        }
        _ => {}
    }
}

/// The provenance of `site`, of candidate `c` of `landed`: its name, its
/// slots and each item of each of its alternatives, at the strap.
fn rail_end_origins(landed: &Landed, c: &Candidate, site: &graph::Site) -> Vec<Origin> {
    let of = format!(
        "of the strap {}'s landing on the rail's end and the columns that the rail's metal is \
         taken on to beyond it",
        landed.strap
    );
    let mut found = vec![origin(
        &site.name,
        landed.range,
        format!("the choice {of}: on the rail's metal, or on the strap"),
    )];
    for col in &c.columns {
        found.push(origin(
            &station_slot(&col.station),
            landed.range,
            format!("the via of {}'s join, {of}", col.key),
        ));
    }
    for alternative in &site.alternatives {
        // The rail's end's pin keeps its own provenance, the rail's.
        let names = alternative
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => Some(v.name.as_str()),
                Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
                Some(node::Kind::Boundary(b)) => Some(b.name.as_str()),
                Some(node::Kind::Pin(_)) | None => None,
            })
            .chain(alternative.segments.iter().map(|s| s.name.as_str()));
        for name in names {
            let id = name.rsplit('.').next().unwrap_or(name);
            let what = match id {
                "v" => "the via up from the rail's metal taken on",
                "u" => "the via between the column and the strap",
                "run" => "a piece of the rail's metal taken on",
                _ => "a piece of the strap's run",
            };
            found.push(origin(
                name,
                landed.range,
                format!(
                    "{what}, {of}, if the lowering joins them {}",
                    alternative.name
                ),
            ));
        }
    }
    found
}

#[cfg(test)]
#[path = "rail_end_tests.rs"]
mod tests;
