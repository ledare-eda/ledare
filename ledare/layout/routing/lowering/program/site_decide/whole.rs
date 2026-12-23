// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sides and the orders that a solve of sites took, as they hold in the
//! graph that its choice makes (`Whole`), which the draw pass draws. The solve
//! finds each of them among the shapes of the base, or of one alternative.
//! Another alternative may make more of an item: a site's segment takes on a
//! wire of the base, both then one straight run, or a site's wide wire widens
//! the pads of a via of the base. A pad right of the wire's end, and above it,
//! isn't right of the run, though it is above it; the solve holds the pad and
//! the segment apart by a relation of their own, at whose point the draw pass
//! would find the first broken.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use buffa::EnumValue;
use exact::Ordered;
use graph_rows::OrderSpaces;
use graph_rust_proto::ledare::routing::SpatialOrder;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use metric::Solver;
use placing::{Footprint, PieceWidths};
use results::{Clusters, SideDecided};

use super::Context;
use crate::{Assembled, Error};

/// The graph that the alternatives `active` make of the base's `found`, at the
/// solve's `point`, in nm, with the vias that the arrays' rule holds apart
/// there, `clusters`.
pub(super) struct Whole<'a, 'r, S: Solver + Clone> {
    pub ctx: &'a Context<'a, S>,
    pub found: &'a Assembled<'r, 'r, S>,
    pub active: &'a [usize],
    pub clusters: &'a Clusters,
    pub point: &'a HashMap<String, i128>,
}

impl<S: Solver + Clone> Whole<'_, '_, S> {
    /// The names of the segments of each straight run of several, by each of
    /// them.
    fn runs(&self) -> HashMap<String, Rc<Vec<String>>> {
        let read = self.ctx.read;
        let mut segments = read.graph.segments.clone();
        let mut alias = read.alias.clone();
        for &n in self.active {
            let l = &self.ctx.locals[n];
            segments.extend(l.own_segments.iter().cloned());
            for (node, point) in l.own_alias.iter() {
                alias.insert(node.clone(), point.clone());
            }
        }
        let mut found = HashMap::new();
        // A cycle is the reading's to refuse, of the graph as chosen.
        for run in graph_rows::straight_runs(&segments, &alias).unwrap_or_default() {
            if run.len() > 1 {
                let names: Rc<Vec<String>> = Rc::new(run.into_iter().map(|s| s.name).collect());
                for name in names.iter() {
                    found.insert(name.clone(), names.clone());
                }
            }
        }
        found
    }

    /// The widths at which the base's shapes and the alternatives' are read.
    fn widths(&self) -> PieceWidths {
        let mut widths = self.found.order_spaces.widths.clone();
        for &n in self.active {
            widths.merge(self.ctx.locals[n].widths.as_ref().expect("live widths"));
        }
        widths
    }

    /// Gives each of `sides` the first side of the four on which all of its
    /// via's pads stand of all of its item, where one holds; else leaves it.
    pub(super) fn sides(&self, sides: &mut [SideDecided]) -> Result<(), Error> {
        let tech = self.ctx.given.tech;
        let (runs, widths) = (self.runs(), self.widths());
        let spaces = sides::Spaces {
            tech,
            spaced: &self.ctx.read.spaced,
            clustered: self.clusters,
            widths: &widths,
        };
        let point: HashMap<&str, i128> = self.point.iter().map(|(n, v)| (&n[..], *v)).collect();
        let own = self.active.iter().map(|&n| &self.ctx.locals[n].footprints);
        let drawn: Vec<&Vec<Footprint>> =
            std::iter::once(&self.found.footprints).chain(own).collect();
        // A side of one of several shapes drawn before the routing names a
        // shape that no alternative changes.
        for SideDecided { side, .. } in sides.iter_mut().filter(|s| s.side.shape.is_none()) {
            let alone = [side.other.clone()];
            let items: &[String] = runs.get(&side.other).map_or(&alone, |run| run);
            let mut shapes = Vec::new();
            for footprints in &drawn {
                for item in items {
                    let of = crate::routed_shapes(tech, footprints, &side.layer, item)?;
                    shapes.extend(of.into_iter().map(|f| (f, false)));
                }
            }
            if shapes.is_empty() {
                continue;
            }
            let pads: Vec<&Footprint> = drawn
                .iter()
                .flat_map(|footprints| crate::pads_of(footprints, &side.via, &side.layer))
                .collect();
            if let Some(relation) = sides::key_relation(&pads, &shapes, &point, &spaces)? {
                side.relation = relation;
            }
        }
        Ok(())
    }

    /// `orders`, with those of the solve's own that the point breaks, of two
    /// items as the alternatives make them, stated as the point has the two on
    /// each layer: by another of `orders` that says so already, else by the
    /// first of the four directions that holds. A layer on which none does is
    /// left out, for the drawing's proof to judge.
    pub(super) fn orders(&self, orders: Vec<SpatialOrder>) -> Result<Vec<SpatialOrder>, Error> {
        let made: BTreeSet<&str> = self
            .active
            .iter()
            .flat_map(|&n| &self.ctx.locals[n].order_shapes)
            .map(|(f, _)| f.object())
            .collect();
        let authored = &self.ctx.given.sites.graph.orders;
        let is_open = |o: &SpatialOrder| {
            o.own
                && !o.meets
                && o.items.len() == 2
                && !o.layers.is_empty()
                && o.items.iter().any(|item| made.contains(&item[..]))
                && !authored.contains(o)
        };
        let items: BTreeSet<&String> = orders
            .iter()
            .filter(|o| is_open(o))
            .flat_map(|o| &o.items)
            .collect();
        if items.is_empty() {
            return Ok(orders);
        }
        // A straight run goes by its first segment, or by its last in an order
        // that it is the first of along itself (`open_orders::facing_end`).
        let runs = self.runs();
        let pair_of = |o: &SpatialOrder| -> BTreeSet<String> {
            let first = |item: &String| runs.get(item).map_or(item, |run| &run[0]).clone();
            o.items.iter().map(first).collect()
        };
        let spaces = self.order_spaces(&items);
        let holds = |o: &SpatialOrder| -> Result<bool, Error> {
            let differences = graph_rows::order_differences(&spaces, o, "a site's order")?;
            Ok(differences
                .iter()
                .all(|d| match (self.at(&d.before), self.at(&d.after)) {
                    (Some(before), Some(after)) => after - before >= d.distance,
                    _ => true,
                }))
        };
        let mut kept: Vec<SpatialOrder> = Vec::new();
        let mut broken: Vec<SpatialOrder> = Vec::new();
        for o in orders {
            if is_open(&o) && !holds(&o)? {
                broken.push(o);
            } else {
                kept.push(o);
            }
        }
        for o in broken {
            for layer in &o.layers {
                let said = |k: &SpatialOrder| {
                    k.own && !k.meets && k.layers.contains(layer) && pair_of(k) == pair_of(&o)
                };
                if kept.iter().any(said) {
                    continue;
                }
                for option in directions(&o.items, layer) {
                    if holds(&option)? {
                        kept.push(option);
                        break;
                    }
                }
            }
        }
        Ok(kept)
    }

    /// What `variable` is at the point; None of one that the solve doesn't
    /// have.
    fn at(&self, variable: &str) -> Option<i128> {
        if variable == "$zero" {
            return Some(0);
        }
        let pinned = &self.found.constraints.pinned;
        self.point
            .get(variable)
            .copied()
            .or_else(|| pinned.get(variable).map(|&v| v.into()))
    }

    /// What an order of the solve's own reads of `items`: each item's shapes,
    /// the base's and those that each alternative makes of it.
    fn order_spaces(&self, items: &BTreeSet<&String>) -> OrderSpaces<'_> {
        let base = &self.found.order_spaces;
        let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
        let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
        for &item in items {
            let (mut shapes, mut kept) = (Vec::new(), Vec::new());
            if let Some(own) = base.own.get(item) {
                shapes.extend(own.iter().cloned());
            } else {
                shapes.extend(base.extents.get(item).into_iter().flatten().cloned());
                kept.extend(base.rooms.get(item).into_iter().flatten().cloned());
            }
            for &n in self.active {
                for (f, room) in &self.ctx.locals[n].order_shapes {
                    if f.object() == item {
                        if *room { &mut kept } else { &mut shapes }.push(f.clone());
                    }
                }
            }
            extents.insert(item.clone(), shapes);
            rooms.insert(item.clone(), kept);
        }
        let own_space = |n: &usize| self.ctx.locals[*n].default_space;
        OrderSpaces {
            tech: self.ctx.given.tech,
            extents,
            own: Ordered::new(),
            rooms,
            widened_by: base.widened_by,
            objects: &self.ctx.read.objects,
            default_space: self
                .active
                .iter()
                .filter_map(own_space)
                .fold(base.default_space, i64::max),
            spaced: &self.ctx.read.spaced,
            clustered: self.clusters.clone(),
            gaps: RefCell::new(HashMap::new()),
            wide: RefCell::new(HashMap::new()),
            widths: self.widths(),
        }
    }
}

/// The four orders of the two `items` on `layer`, of their own shapes.
fn directions(items: &[String], layer: &str) -> [SpatialOrder; 4] {
    let turned: Vec<String> = items.iter().rev().cloned().collect();
    [
        (Direction::LEFT_TO_RIGHT, items.to_vec()),
        (Direction::LEFT_TO_RIGHT, turned.clone()),
        (Direction::BOTTOM_TO_TOP, items.to_vec()),
        (Direction::BOTTOM_TO_TOP, turned),
    ]
    .map(|(direction, items)| SpatialOrder {
        direction: EnumValue::from(direction),
        items,
        layers: vec![layer.to_string()],
        own: true,
        ..Default::default()
    })
}
