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
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use buffa::EnumValue;
use exact::Ordered;
use graph_rows::OrderSpaces;
use graph_rust_proto::ledare::routing::SpatialOrder;
use graph_rust_proto::ledare::routing::segment::Direction as Along;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use metric::Solver;
use placing::{Footprint, PieceWidths};
use results::{Clusters, CutChoice, SideDecided};

use super::Context;
use crate::site_locals::shape_key;
use crate::{Assembled, Error};

/// The graph that the alternatives `active` make of the base's `found`, at the
/// solve's `point`, in nm, with the vias that the arrays' rule holds apart
/// there, `clusters`, and each choice of cuts at the option that the solve
/// took, `cuts`.
pub(super) struct Whole<'a, 'r, S: Solver + Clone> {
    pub ctx: &'a Context<'a, S>,
    pub found: &'a Assembled<'r, 'r, S>,
    pub active: &'a [usize],
    pub clusters: &'a Clusters,
    pub cuts: &'a [CutChoice],
    pub point: &'a HashMap<String, i128>,
}

/// A straight run of several segments: their names, along it from the left or
/// the bottom, and whether it is horizontal.
struct Run {
    segments: Vec<String>,
    horizontal: bool,
}

impl<S: Solver + Clone> Whole<'_, '_, S> {
    /// The straight runs of several segments, by each of their segments.
    fn runs(&self) -> HashMap<String, Rc<Run>> {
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
                let along = run[0].direction.as_known();
                let run = Rc::new(Run {
                    horizontal: matches!(along, Some(Along::LEFT | Along::RIGHT)),
                    segments: run.into_iter().map(|s| s.name).collect(),
                });
                for name in &run.segments {
                    found.insert(name.clone(), run.clone());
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
    /// via's pads stand of all of its item, where one holds; else leaves it. A
    /// pad of the base's that an alternative does away with counts too, which
    /// can but leave a side as it was, or give one that holds without it.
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
        // A side of a shape drawn before the routing stays as it was found, of
        // one of several here and of an only one, which has no shape below: the
        // shape is the same in every alternative.
        for SideDecided { side, .. } in sides.iter_mut().filter(|s| s.side.shape.is_none()) {
            let alone = [side.other.clone()];
            let items: &[String] = runs
                .get(&side.other)
                .map_or(&alone[..], |run| &run.segments);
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
    /// first of the four directions that holds. On a layer on which none does,
    /// an order stays as it was found: the drawing proves a pair apart by its
    /// orders, so one left out would be missed even where the two stand far
    /// enough apart.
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
        let runs = self.runs();
        let mut items: BTreeSet<String> = BTreeSet::new();
        for item in orders.iter().filter(|o| is_open(o)).flat_map(|o| &o.items) {
            items.insert(item.clone());
            if let Some(run) = runs.get(item) {
                items.extend(run.segments.first().cloned());
                items.extend(run.segments.last().cloned());
            }
        }
        if items.is_empty() {
            return Ok(orders);
        }
        // The two of an order, a straight run by its first segment.
        let pair_of = |o: &SpatialOrder| -> BTreeSet<String> {
            let named = |item: &String| match runs.get(item) {
                Some(run) => run.segments[0].clone(),
                None => item.clone(),
            };
            o.items.iter().map(named).collect()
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
                let mut stated = SpatialOrder {
                    layers: vec![layer.clone()],
                    ..o.clone()
                };
                for option in directions(&o.items, layer, &runs) {
                    if holds(&option)? {
                        stated = option;
                        break;
                    }
                }
                kept.push(stated);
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

    /// What an order of the solve's own reads of `items`. An alternative that
    /// changes an item has every shape of it there, those of the base that it
    /// leaves among them: so an item's shapes are the base's that no
    /// alternative does away with, as one that wires a via's metal does with
    /// the pad that the via had there alone, and those that each adds. The
    /// rooms are all of theirs, as the drawing holds the bounds that the solve
    /// read of the base's too; two alternatives that each end a wire at one via
    /// may each have a room there that the drawing has not, so an order may give
    /// way for a room alone, to one that holds with the room and without it.
    fn order_spaces(&self, items: &BTreeSet<String>) -> OrderSpaces<'_> {
        let base = &self.found.order_spaces;
        let none = Vec::new();
        let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
        let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
        for item in items {
            let mut kept: Vec<Footprint> = Vec::new();
            let found = match base.own.get(item) {
                Some(own) => own,
                None => {
                    kept.extend(base.rooms.get(item).into_iter().flatten().cloned());
                    base.extents.get(item).unwrap_or(&none)
                }
            };
            let mut shapes = found.clone();
            let of_base: HashSet<_> = found.iter().map(shape_key).collect();
            for &n in self.active {
                let of_item = |(f, _): &&(Footprint, bool)| f.object() == item;
                let of: Vec<_> = (self.ctx.locals[n].order_shapes.iter())
                    .filter(of_item)
                    .collect();
                if of.is_empty() {
                    continue;
                }
                let has: HashSet<_> = of.iter().map(|(f, _)| shape_key(f)).collect();
                shapes.retain(|f| {
                    let key = shape_key(f);
                    !of_base.contains(&key) || has.contains(&key)
                });
                for (f, room) in of {
                    if *room {
                        kept.push(f.clone());
                    } else if !of_base.contains(&shape_key(f)) {
                        shapes.push(f.clone());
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
            clustered: self.clusters.held(self.cuts),
            gaps: RefCell::new(HashMap::new()),
            wide: RefCell::new(HashMap::new()),
            widths: self.widths(),
        }
    }
}

/// The four orders of the two `items` on `layer`, of their own shapes: a
/// straight run goes by its first segment, or, where it comes first along
/// itself, by its last, whose end faces the other (`open_orders::facing_end`).
fn directions(items: &[String], layer: &str, runs: &HashMap<String, Rc<Run>>) -> [SpatialOrder; 4] {
    let [a, b] = items else {
        panic!("an order of two items: {items:?}");
    };
    [
        (Direction::LEFT_TO_RIGHT, a, b),
        (Direction::LEFT_TO_RIGHT, b, a),
        (Direction::BOTTOM_TO_TOP, a, b),
        (Direction::BOTTOM_TO_TOP, b, a),
    ]
    .map(|(direction, low, high)| {
        let across = direction == Direction::LEFT_TO_RIGHT;
        let named = |item: &String, comes_first: bool| match runs.get(item) {
            Some(run) if comes_first && run.horizontal == across => {
                run.segments[run.segments.len() - 1].clone()
            }
            Some(run) => run.segments[0].clone(),
            None => item.clone(),
        };
        SpatialOrder {
            direction: EnumValue::from(direction),
            items: vec![named(low, true), named(high, false)],
            layers: vec![layer.to_string()],
            own: true,
            ..Default::default()
        }
    })
}
