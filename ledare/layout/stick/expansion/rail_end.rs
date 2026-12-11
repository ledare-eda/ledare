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
//! (joins.rs, run.rs), and this records each landing on a rail's end
//! (`Landed`) and what the rail took on beyond each end (`Beyond`). Once
//! the statements are written, each landing whose columns stand between it
//! and the strap's next join along the line, and whose pieces nothing else
//! of the graph names, is rewritten as a site: the strap's piece between
//! the two and the rail's pieces beyond that end leave the graph, each
//! column's station becomes a junction on its own layer, which its segments
//! keep, and the site's alternatives hold the rest, one instance of the
//! family's for each column, one after another along the line, two
//! columns' parts of the strap's run meeting at a junction of the site's
//! between them (`<site>.between.<k>`). The statements that ask a via of a
//! column's join name its instance's via slot (`<station>.station_via`).
//! Where a correspondence maps a site's column onto one that no site
//! holds, or not each of one site's onto each of another's, neither opens,
//! and each keeps the pieces that the text writes.

use std::collections::{BTreeMap, BTreeSet};

use expansion_rust_proto::ledare::stick::Origin;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::spatial_order as order;
use graph_rust_proto::ledare::routing::{self as graph, Junction, Node, Pair, node};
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
/// station and its layer.
struct Column {
    at: X,
    key: String,
    station: String,
    layer: String,
}

/// A landing that may open as a site, with what it rewrites.
struct Candidate {
    landed: usize,
    site: String,
    /// Left to right.
    columns: Vec<Column>,
    /// The rail's pieces beyond the end, and the strap's piece.
    pieces: Vec<String>,
    span: graph::Segment,
    rail_width: i64,
    end_pin: String,
    /// The `on_strap` alternative that the layers make.
    on_strap: &'static str,
}

/// A correspondence's link of two sites: its transform, its pairs of the
/// two's columns' keys, and whether it pairs their rails' ends' pins.
struct Link {
    transform: Transform,
    keys: BTreeSet<(String, String)>,
    pins: bool,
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
                .filter(|(other_group, _)| !group && !other_group)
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
        let mut candidates: Vec<Candidate> = landings
            .iter()
            .enumerate()
            .filter_map(|(i, landed)| self.candidate(i, landed))
            .collect();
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
                        .chain(std::iter::once((s.end_pin.as_str(), (c, None))))
                })
                .collect();
            let mut out: BTreeSet<usize> = BTreeSet::new();
            // Of each correspondence and two sites, the lesser first, its
            // transform, its pairs of columns' keys and whether it pairs
            // their rails' ends' pins.
            let mut links: BTreeMap<(String, usize, usize), Link> = BTreeMap::new();
            for c in &self.graph.correspondences {
                let t = c.transform.as_known().unwrap_or(Transform::MIRROR_X);
                for p in &c.pairs {
                    match (of.get(p.first.as_str()), of.get(p.second.as_str())) {
                        (Some(&(a, ka)), Some(&(b, kb))) => {
                            let (a, ka, b, kb) = if a <= b {
                                (a, ka, b, kb)
                            } else {
                                (b, kb, a, ka)
                            };
                            let link =
                                links.entry((c.name.clone(), a, b)).or_insert_with(|| Link {
                                    transform: t,
                                    keys: BTreeSet::new(),
                                    pins: false,
                                });
                            match (ka, kb) {
                                (Some(ka), Some(kb)) => {
                                    link.keys.insert((ka.to_string(), kb.to_string()));
                                    if a == b {
                                        link.keys.insert((kb.to_string(), ka.to_string()));
                                    }
                                }
                                (None, None) => link.pins = true,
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
                let range = landings[candidates[0].landed].range;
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
            let landed = &landings[c.landed];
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
        for c in &candidates {
            let landed = &landings[c.landed];
            match self.rail_end_site(family, c, landed, &asked) {
                Ok(site) => sites.push(site),
                Err(e) => {
                    self.fail(landed.range, e);
                    return;
                }
            }
        }
        for ((correspondence, a, b), link) in &links {
            let t = &link.transform;
            let keys: Vec<(String, String)> = link.keys.iter().cloned().collect();
            let done = if a == b {
                constructions::chained_images(
                    family,
                    *t,
                    correspondence,
                    &mut sites[*a],
                    None,
                    &keys,
                )
            } else {
                let (head, tail) = sites.split_at_mut(*b);
                constructions::chained_images(
                    family,
                    *t,
                    correspondence,
                    &mut head[*a],
                    Some(&mut tail[0]),
                    &keys,
                )
            };
            if let Err(e) = done {
                self.fail(landings[candidates[*a].landed].range, e);
                return;
            }
            // The rails' ends' pins, which the correspondence paired and the
            // alternatives that take the rail's metal on hold, paired in
            // their images.
            if link.pins {
                let (pa, pb) = (
                    candidates[*a].end_pin.clone(),
                    candidates[*b].end_pin.clone(),
                );
                let onto = sites[*b].name.clone();
                let back = sites[*a].name.clone();
                for (s, other, first, second) in [(*a, &onto, &pa, &pb), (*b, &back, &pb, &pa)] {
                    let image = sites[s]
                        .images
                        .iter_mut()
                        .find(|x| x.correspondence == *correspondence && x.site == *other);
                    for m in image.into_iter().flat_map(|x| x.alternatives.iter_mut()) {
                        if m.alternative.starts_with("separate_") {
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
        let pins: BTreeSet<&str> = candidates.iter().map(|c| c.end_pin.as_str()).collect();
        self.graph.nodes.retain(
            |n| !matches!(&n.kind, Some(node::Kind::Pin(p)) if pins.contains(p.name.as_str())),
        );
        for c in &mut self.graph.correspondences {
            c.pairs
                .retain(|p| !pins.contains(p.first.as_str()) && !pins.contains(p.second.as_str()));
        }
        let mut renamed: BTreeMap<String, String> = BTreeMap::new();
        for c in &candidates {
            let landed = &landings[c.landed];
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
            let landed = &landings[c.landed];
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
            landed: i,
            site: format!("{}.run_on", landed.landing),
            columns,
            pieces,
            span,
            rail_width,
            end_pin: beyond.end.clone(),
            on_strap: relation?,
        })
    }

    /// Whether anything of the graph but a segment of its own names one of
    /// `pieces`, which leave the graph for a site's, the rail's pieces and
    /// last the strap's, or asks a via of one of `stations`, which become
    /// junctions: an export, a within, a distance, a copper group or a
    /// correspondence of a piece, or an order of one of the rail's;
    /// an access's envelope or a within that holds no points, of a station;
    /// or a via standing at or landing on either.
    fn names_any(&self, pieces: &[String], stations: &BTreeSet<&str>) -> bool {
        let g = &self.graph;
        let piece = |n: &str| pieces.iter().any(|p| p == n);
        // The strap's piece, last, which an order may name, as a node of its
        // run stands for it there (`rail_end_sites`).
        let rail = |n: &str| pieces[..pieces.len() - 1].iter().any(|p| p == n);
        g.exports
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
    /// centre among them.
    fn names_pin(&self, pin: &str, pieces: &[String]) -> bool {
        let g = &self.graph;
        let is_pin = g
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Pin(p)) if p.name == pin));
        !is_pin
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

    /// The site of `c`, of `landed`, of the family `family`, `asked` the
    /// names that the statements ask a via of.
    fn rail_end_site(
        &self,
        family: &constructions_rust_proto::ledare::routing::ConstructionFamily,
        c: &Candidate,
        landed: &Landed,
        asked: &BTreeSet<String>,
    ) -> Result<graph::Site, String> {
        let left = landed.edge == Edge::Left;
        let next = landed.next.as_ref().expect("a candidate's next stop");
        let k = c.columns.len();
        let mut ends: Vec<String> = Vec::with_capacity(k + 1);
        ends.push(if left {
            next.node.clone()
        } else {
            landed.landing.clone()
        });
        ends.extend((0..k - 1).map(|i| format!("{}.between.{i}", c.site)));
        ends.push(if left {
            landed.landing.clone()
        } else {
            next.node.clone()
        });
        let separate = if left {
            "separate_left"
        } else {
            "separate_right"
        };
        let left_out: BTreeSet<String> = ["separate_left", "separate_right"]
            .into_iter()
            .chain(ON_STRAP)
            .filter(|a| *a != separate && *a != c.on_strap)
            .map(String::from)
            .collect();
        let mut instances: Vec<(String, constructions::Bindings)> = Vec::new();
        for (i, col) in c.columns.iter().enumerate() {
            // The metal taken on from the rail's end, or from the via of the
            // column next nearer it.
            let from = match (left, i) {
                (true, i) if i + 1 == k => c.end_pin.clone(),
                (true, i) => {
                    constructions::chained_item_name(&c.site, separate, &c.columns[i + 1].key, "v")
                }
                (false, 0) => c.end_pin.clone(),
                (false, i) => {
                    constructions::chained_item_name(&c.site, separate, &c.columns[i - 1].key, "v")
                }
            };
            let mut b = constructions::Bindings::new(
                &col.station,
                &landed.net,
                &[
                    ("strap_left", &ends[i]),
                    ("strap_right", &ends[i + 1]),
                    ("rail_end", &from),
                    ("station", &col.station),
                    ("rail", "m1"),
                    ("column", &col.layer),
                    ("strap", &landed.layer),
                ],
            );
            if c.span.width != 0 {
                b.widths.insert("strap".into(), c.span.width);
            }
            if c.rail_width != 0 {
                b.widths.insert("rail".into(), c.rail_width);
            }
            b.left_out = left_out.clone();
            b.vias_named = asked.contains(&col.station);
            if from == c.end_pin
                && let Some(pin) =
                    self.graph.nodes.iter().find(
                        |n| matches!(&n.kind, Some(node::Kind::Pin(p)) if p.name == c.end_pin),
                    )
            {
                b.own_nodes.insert("rail_end".into(), pin.clone());
            }
            instances.push((col.key.clone(), b));
        }
        constructions::chained(family, &c.site, &instances)
    }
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
