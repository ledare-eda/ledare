// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders that the sites' alternatives' shapes take in the one solve
//! (proposals/done/lowering_construction_choices.md, §2, "Exact gating and sound
//! slacks on dense `open_orders` clearances"): of each pair that an
//! alternative's completion offers (`site_locals`, `offered_pairs`), the
//! relations that its own frozen differences leave it; one exactly where
//! its binary is 1 (`sum_dir z_dir == b`), each relation's rows relaxed by
//! as little as covers every state where its binary is 0, its alternative's
//! own or the alternative's not taken at all, its private coordinates
//! pinned at 0 and the rows' and frames' gaps free, or held by an
//! enforcement literal where no such relaxation fits 64 bits or nothing
//! bounds it (`offered_held`); the alternative ruled out where no relation
//! is left. And the pairs of two orbits' alternatives' shapes, near enough
//! by their alternatives' own bounds (`cross_held`), held apart where both
//! are taken (`b_both`). Each relation taken is an order of the decision's
//! where its binaries are 1 (`Taken`).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use constraints::{Constraints, row};
use exact::{Ordered, floor_div_wide};
use graph_order::UNHELD;
use graph_rows::OrderSpaces;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction as SegDirection;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Pair, Segment, SpatialOrder};
use metric::Solver;
use open_orders::Offered;
use placing::{Expr, Footprint, PieceWidths, Wide};
use reading::{Read, RowsHeld};
use results::{Before, Clusters, CutChoice, Way};
use shapes::Shape;
use sites::Sites;
use spacings::Asked;
use statements::{Relation, Stated};
use tech::Tech;

use crate::Error;
use crate::site_locals::Local;
use crate::site_symmetry::{OWN, both};

/// Terms for `b - a` after `unpinned`, returning empty terms when `a == b`.
fn diff_terms(a: &str, b: &str) -> Vec<(String, i128)> {
    if a == b {
        return Vec::new();
    }
    let mut terms = Vec::new();
    if b != "$zero" {
        terms.push((b.to_string(), 1));
    }
    if a != "$zero" {
        terms.push((a.to_string(), -1));
    }
    terms
}

/// An order that the decision takes where each of `guards` is 1
/// (`Taken`).
pub struct Taken {
    pub guards: Vec<String>,
    pub order: SpatialOrder,
}

/// What the sites' orders state as they go (`Ordering`): the ties of the
/// relations' binaries, the orders that they take, the conjunctions of two
/// alternatives' binaries made so far, and a count of the binaries made.
#[derive(Default)]
pub struct Ordering {
    pub ties: Vec<String>,
    pub taken: Vec<Taken>,
    pub boths: Ordered<(String, String), String>,
    pub made: usize,
}

/// A variable's bounds from the origin, the least and the most, None where
/// nothing bounds it.
pub type Bounds = (Option<i128>, Option<i128>);

/// What bounds a variable where an alternative isn't taken (`Inactive`):
/// its private variables, pinned at 0; the graph's own, by the differences
/// that hold whatever is taken (`uncond`, read lazily); any other, nothing.
pub struct Inactive<'a, S: Solver + Clone> {
    pub uncond: &'a mut Constraints<S>,
    pub known: &'a BTreeSet<String>,
    pub cache: HashMap<String, Bounds>,
}

impl<S: Solver + Clone> Inactive<'_, S> {
    /// `variable`'s bounds where an alternative whose private variables are
    /// `private` isn't taken.
    fn bounds(&mut self, variable: &str, private: &BTreeSet<String>) -> Result<Bounds, Error> {
        if variable == "$zero" || private.contains(variable) {
            return Ok((Some(0), Some(0)));
        }
        if let Some(&at) = self.uncond.pinned.get(variable) {
            return Ok((Some(at.into()), Some(at.into())));
        }
        if !self.known.contains(variable) {
            return Ok((None, None));
        }
        if let Some(found) = self.cache.get(variable) {
            return Ok(*found);
        }
        let found = self.uncond.between("$zero", variable)?;
        self.cache.insert(variable.to_string(), found);
        Ok(found)
    }
}

/// The least that `d.after - d.before` is where its relation isn't taken
/// (`least_off`): of the alternative's own differences, where it is taken
/// and another relation is; and where it isn't taken, as `inactive` bounds
/// its variables. None where nothing bounds it.
fn least_off<S: Solver + Clone>(
    probe: &mut Constraints<S>,
    inactive: &mut Inactive<'_, S>,
    private: &BTreeSet<String>,
    d: &Wide,
) -> Result<Option<i128>, Error> {
    let (on, _) = probe.between(&d.before, &d.after)?;
    let (low_after, _) = inactive.bounds(&d.after, private)?;
    let (_, high_before) = inactive.bounds(&d.before, private)?;
    let off = low_after.zip(high_before).map(|(a, b)| a - b);
    Ok(on.zip(off).map(|(on, off)| on.min(off)))
}

/// `d` as a row held where `z` is 1 (`relaxed`): relaxed by the least
/// slack that covers every state where `z` is 0 (`least`, the least that
/// `d.after - d.before` is there), in grid steps; else, where nothing
/// bounds it or the slack passes 64 bits, held by `z` as its enforcement
/// literal.
fn relaxed<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    d: &Wide,
    z: &str,
    least: Option<i128>,
) -> Result<(), Error> {
    let grid = i128::from(constraints.grid);
    let pin_before = constraints
        .pinned
        .get(d.before.as_str())
        .copied()
        .map(i128::from)
        .unwrap_or(0);
    let pin_after = constraints
        .pinned
        .get(d.after.as_str())
        .copied()
        .map(i128::from)
        .unwrap_or(0);
    let pin_shift = pin_before - pin_after;
    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    let slack = least.map(|least| units - exact::floor_div_wide(least + pin_shift, grid));
    let terms = |extra: Option<(String, i128)>| -> Vec<(String, i128)> {
        let mut terms = diff_terms(&a, &b);
        terms.extend(extra);
        terms
    };
    match slack {
        // It holds wherever the point is.
        Some(slack) if slack <= 0 => Ok(()),
        Some(slack) => {
            match row(
                terms(Some((z.to_string(), -slack))),
                units - slack,
                None,
                &d.reason,
                &d.names,
                "",
                "",
            ) {
                Ok(made) => {
                    constraints.add_row(made);
                    Ok(())
                }
                Err(metric::Error::Refused(_)) => {
                    constraints.add_row(
                        row(terms(None), units, None, &d.reason, &d.names, "", "")?
                            .with_enforcement(z.to_string(), false),
                    );
                    Ok(())
                }
                Err(e) => Err(e.into()),
            }
        }
        None => {
            constraints.add_row(
                row(terms(None), units, None, &d.reason, &d.names, "", "")?
                    .with_enforcement(z.to_string(), false),
            );
            Ok(())
        }
    }
}

/// Whether the differences of `probe` rule `d` out, or prove it
/// (`ruled`): Some(false) where it can't hold, Some(true) where it holds
/// wherever the point is, None else.
fn ruled<S: Solver + Clone>(probe: &mut Constraints<S>, d: &Wide) -> Result<Option<bool>, Error> {
    let (least, most) = probe.between(&d.before, &d.after)?;
    if least.is_some_and(|l| l >= d.distance) {
        return Ok(Some(true));
    }
    if most.is_some_and(|m| m < d.distance) {
        return Ok(Some(false));
    }
    Ok(None)
}

/// The alternative of binary `guard` and private variables `private`'s
/// pairs that its completion offers (`offered`), each held where `guard`
/// is 1 by the relations that its own differences (`probe`) leave it: none
/// where one of them holds wherever the point is; one, its rows held by
/// `guard`; several, one exactly where `guard` is 1, each of their rows
/// relaxed by its binary as little as covers every state where it is 0
/// (`relaxed`); and none left, the alternative ruled out, with why.
#[allow(clippy::too_many_arguments)]
pub fn offered_held<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    probe: &mut Constraints<S>,
    inactive: &mut Inactive<'_, S>,
    guard: &str,
    site: &str,
    private: &BTreeSet<String>,
    offered: &[Offered],
    out: &mut Ordering,
) -> Result<(), Error> {
    'pairs: for relations in offered {
        let mut left: Vec<&(SpatialOrder, Vec<Wide>)> = Vec::new();
        for option in relations {
            let mut holds = true;
            let mut can = true;
            for d in &option.1 {
                match ruled(probe, d)? {
                    Some(true) => {}
                    Some(false) => {
                        can = false;
                        holds = false;
                    }
                    None => holds = false,
                }
            }
            if holds {
                continue 'pairs;
            }
            if can {
                left.push(option);
            }
        }
        let items = relations[0].0.items.join(" and ");
        match left.as_slice() {
            [] => constraints.add_row(row(
                vec![(guard.to_string(), 1)],
                0,
                Some(0),
                &format!(
                    "{items}: no order keeps them apart where site {site}'s alternative draws them"
                ),
                &[site.to_string()],
                "",
                "",
            )?),
            [(order, differences)] => {
                for d in differences {
                    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
                    let terms = diff_terms(&a, &b);
                    constraints.add_row(
                        row(terms, units, None, &d.reason, &d.names, "", "")?
                            .with_enforcement(guard.to_string(), false),
                    );
                }
                out.taken.push(Taken {
                    guards: vec![guard.to_string()],
                    order: order.clone(),
                });
            }
            _ => {
                let n = out.made;
                out.made += 1;
                let mut one: Vec<(String, i128)> = Vec::new();
                for (i, (order, differences)) in left.iter().enumerate() {
                    let z = format!("{OWN}order.{n}.{i}");
                    for d in differences {
                        let least = least_off(probe, inactive, private, d)?;
                        relaxed(constraints, d, &z, least)?;
                    }
                    out.taken.push(Taken {
                        guards: vec![guard.to_string(), z.clone()],
                        order: order.clone(),
                    });
                    one.push((z, 1));
                }
                out.ties
                    .extend(one[1..].iter().rev().map(|(z, _)| z.clone()));
                one.push((guard.to_string(), -1));
                constraints.add_row(row(
                    one,
                    0,
                    Some(0),
                    &format!("{items}: one order where site {site}'s alternative draws them"),
                    &[site.to_string()],
                    "",
                    "",
                )?);
            }
        }
    }
    Ok(())
}

/// What one alternative brings to the pairs of two orbits' (`Side`): its
/// binary, its site, its own shapes and rooms with their precomputed bounds
/// (`boxes`), its assembled Draw own-order extents (`order_shapes` and
/// `order_boxes`, matching `graph_rows::order_differences` for `own: true`),
/// each multi-segment straight run's `(tail_name, is_horizontal)` keyed by its
/// head segment (`run_ends`), its arrays' selection and its pieces' widths.
pub struct Side<'a> {
    pub guard: &'a str,
    pub site: &'a str,
    pub shapes: Vec<(&'a Footprint, bool)>,
    pub boxes: &'a [Boxed],
    pub order_shapes: Vec<(&'a Footprint, bool)>,
    pub order_boxes: &'a [Boxed],
    pub run_ends: &'a Ordered<String, (String, bool)>,
    pub clusters: &'a Clusters,
    pub widths: &'a PieceWidths,
}

/// Map each multi-segment straight run's head segment name to
/// `(tail_segment_name, is_horizontal)` for items in `order_items`, inserting
/// each tail segment into `order_items` so `own_order_shapes` includes the
/// tail's own footprint for `facing_end` orders (`open_orders.rs:1615`).
pub(crate) fn run_ends_of(
    runs: &[Vec<Segment>],
    order_items: &mut BTreeSet<String>,
) -> Ordered<String, (String, bool)> {
    let mut run_ends = Ordered::new();
    for run in runs.iter().filter(|r| r.len() > 1) {
        let head = &run[0].name;
        if order_items.contains(head) {
            let last = &run[run.len() - 1];
            let horiz = matches!(
                last.direction.as_known(),
                Some(SegDirection::LEFT | SegDirection::RIGHT)
            );
            order_items.insert(last.name.clone());
            run_ends.insert(head.clone(), (last.name.clone(), horiz));
        }
    }
    run_ends
}

/// Extract Draw's own-order footprints and rooms (`SpatialOrder { own: true }`)
/// for `items` directly from `spaces` (`own` if present, else `extents` +
/// `rooms`), matching `graph_rows::order_differences`.
pub(crate) fn own_order_shapes(
    spaces: &OrderSpaces<'_>,
    items: &BTreeSet<String>,
) -> Vec<(Footprint, bool)> {
    let mut out = Vec::new();
    for (name, ext) in spaces.extents.iter() {
        if !items.contains(name) {
            continue;
        }
        if let Some(own) = spaces.own.get(name) {
            for f in own {
                out.push((f.clone(), false));
            }
        } else {
            for f in ext {
                out.push((f.clone(), false));
            }
            if let Some(rs) = spaces.rooms.get(name) {
                for f in rs {
                    out.push((f.clone(), true));
                }
            }
        }
    }
    out
}

/// A footprint's box, each edge's least and most from the origin.
pub type Boxed = [Bounds; 4];

/// Precompute each footprint's `[x0, y0, x1, y1]` bounds from `probe` once
/// per live alternative, caching each unique variable's `between("$zero", v)`
/// query so `cross_held` never repeats graph queries across pairs of orbits.
pub fn precompute_boxes<S: Solver + Clone>(
    probe: &mut Constraints<S>,
    shapes: &[(Footprint, bool)],
) -> Result<Vec<Boxed>, Error> {
    let mut cache: HashMap<String, Bounds> = HashMap::new();
    let mut at = |e: &Expr| -> Result<Bounds, Error> {
        let base = if e.variable == "$zero" {
            (Some(0), Some(0))
        } else if let Some(&at) = probe.pinned.get(e.variable.as_str()) {
            (Some(i128::from(at)), Some(i128::from(at)))
        } else if let Some(&found) = cache.get(e.variable.as_str()) {
            found
        } else {
            let found = probe.between("$zero", &e.variable)?;
            cache.insert(e.variable.clone(), found);
            found
        };
        Ok((base.0.map(|v| v + e.offset), base.1.map(|v| v + e.offset)))
    };
    let mut boxes = Vec::with_capacity(shapes.len());
    for (f, _) in shapes {
        boxes.push([at(&f.x0)?, at(&f.y0)?, at(&f.x1)?, at(&f.y1)?]);
    }
    Ok(boxes)
}

/// The rules and the stated spaces that two alternatives' shapes keep
/// (`Spacing`).
pub struct Spacing<'a> {
    pub tech: &'a Tech,
    pub spaced: &'a Asked,
}

/// The space that `a` and `b`, of two orbits' alternatives, keep: the
/// rules' between their layers, their wide metal's, a stated space and the
/// arrays' gap, 0 where they keep none (`gap_of`), as the completion's
/// candidates read it.
fn gap_of(
    spacing: &Spacing<'_>,
    (a, a_room): (&Footprint, bool),
    (b, b_room): (&Footprint, bool),
    clusters: &[&Clusters],
    widths: [&PieceWidths; 2],
) -> Result<i128, Error> {
    let tech = spacing.tech;
    if (a_room || b_room) && (a.net == b.net || !spacing.spaced.room_kept(&a.net, &b.net)) {
        return Ok(0);
    }
    if a.net == b.net && !a.joins.is_disjoint(&b.joins) {
        return Ok(0);
    }
    let mut gap = i128::from(spacing::shapes_space(tech, &a.layer, &b.layer)?);
    if a.layer != b.layer && gap == 0 {
        return Ok(0);
    }
    if a.layer == b.layer && tech.is_conductor(&a.layer) {
        for (f, piece) in [(a, widths[0]), (b, widths[1])] {
            let width = piece.width(f);
            if let Ok(width) = i64::try_from(width)
                && width > 0
            {
                gap = gap.max(i128::from(tech.wide_space(&f.layer, width)?));
            }
        }
    }
    gap = gap.max(i128::from(spacings::least_distance(spacing.spaced, a, b)));
    for c in clusters {
        gap = gap.max(c.index().gap(a, b, None));
    }
    Ok(gap)
}

/// The separation `cross_held` enforces between two footprints under an
/// emitted `SpatialOrder` with `layers` (empty = unlayered, non-empty =
/// same-layer only): `None` when Draw skips the pair (an unkept room pair or a
/// layer mismatch against `layers`), else `Some(kept)` combining Draw's
/// `order_differences` floor (`graph_rows.rs:1577`) with Draw's physical
/// `shapes_space` clearance (`proofs::check_separation`) for unjoined pairs.
fn order_draw_gap(
    spacing: &Spacing<'_>,
    layers: &[String],
    (a, a_room): (&Footprint, bool),
    (b, b_room): (&Footprint, bool),
    clusters: &[&Clusters],
    widths: [&PieceWidths; 2],
) -> Result<Option<i128>, Error> {
    if (a_room || b_room) && (a.net == b.net || !spacing.spaced.room_kept(&a.net, &b.net)) {
        return Ok(None);
    }
    if !layers.is_empty() && (a.layer != b.layer || !layers.contains(&a.layer)) {
        return Ok(None);
    }
    let tech = spacing.tech;
    let base_space = if a.net == b.net && !a.joins.is_disjoint(&b.joins) {
        spacing::layer_space(tech, &a.layer, &b.layer)?
    } else {
        spacing::shapes_space(tech, &a.layer, &b.layer)?
    };
    let mut gap = i128::from(base_space);
    if a.layer == b.layer && tech.is_conductor(&a.layer) {
        for (f, piece) in [(a, widths[0]), (b, widths[1])] {
            let width = piece.width(f);
            if let Ok(width) = i64::try_from(width)
                && width > 0
            {
                gap = gap.max(i128::from(tech.wide_space(&f.layer, width)?));
            }
        }
    }
    gap = gap.max(i128::from(spacings::least_distance(spacing.spaced, a, b)));
    for c in clusters {
        gap = gap.max(c.index().gap(a, b, None));
    }
    Ok(Some(gap.max(i128::from(tech.grid()))))
}

/// The pairs of `first`'s and `second`'s shapes, two orbits' alternatives',
/// held apart where both are taken (`cross_held`), grouped by
/// `(object_a, object_b)` and layer (matching `graph_rows::order_differences`
/// in `draw_pass`):
/// - A group is skipped whenever every clearance-requiring pair (`gap_of > 0`)
///   already clears in at least one direction (matching `open_orders`).
/// - When every cross-layer pair already clears, each remaining same-layer
///   group gets its own `[layer]` 4-way disjunction so pads, cuts, and end-pad
///   rooms on one layer share one direction binary while distinct layers stay
///   independent.
/// - If any cross-layer pair does not already clear, one unlayered
///   (`layers: []`) disjunction is tested and enforced against Draw's exact
///   pair set and grid-floored gaps (`order_draw_gap`), including zero-spacing
///   pairs that `graph_rows::order_differences` holds at one grid step.
pub fn cross_held<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    spacing: &Spacing<'_>,
    first: &Side<'_>,
    second: &Side<'_>,
    cross: &Clusters,
    out: &mut Ordering,
) -> Result<(), Error> {
    let boxes_first = first.boxes;
    let boxes_second = second.boxes;
    let names = vec![first.site.to_string(), second.site.to_string()];
    type ShapeGap = (usize, usize, i128);
    let mut first_by_obj: Ordered<&str, Vec<usize>> = Ordered::new();
    for (i, &(a, _)) in first.shapes.iter().enumerate() {
        first_by_obj.setdefault(a.object(), Vec::new).push(i);
    }
    let mut second_by_obj: Ordered<&str, Vec<usize>> = Ordered::new();
    for (j, &(b, _)) in second.shapes.iter().enumerate() {
        second_by_obj.setdefault(b.object(), Vec::new).push(j);
    }
    let mut first_order_by_obj: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, &(a, _)) in first.order_shapes.iter().enumerate() {
        first_order_by_obj.entry(a.object()).or_default().push(i);
    }
    let mut second_order_by_obj: HashMap<&str, Vec<usize>> = HashMap::new();
    for (j, &(b, _)) in second.order_shapes.iter().enumerate() {
        second_order_by_obj.entry(b.object()).or_default().push(j);
    }
    const DIRS: [(Direction, bool); 4] = [
        (Direction::LEFT_TO_RIGHT, true),
        (Direction::LEFT_TO_RIGHT, false),
        (Direction::BOTTOM_TO_TOP, true),
        (Direction::BOTTOM_TO_TOP, false),
    ];
    fn dir_edges_of<'a>(
        d: usize,
        a: &'a Footprint,
        ab: &Boxed,
        b: &'a Footprint,
        bb: &Boxed,
    ) -> (&'a Expr, Bounds, &'a Expr, Bounds) {
        match d {
            0 => (&a.x1, ab[2], &b.x0, bb[0]),
            1 => (&b.x1, bb[2], &a.x0, ab[0]),
            2 => (&a.y1, ab[3], &b.y0, bb[1]),
            _ => (&b.y1, bb[3], &a.y0, ab[1]),
        }
    }
    let pair_holds = |d: usize, i: usize, j: usize, gap: i128| -> bool {
        let (_, (_, low_most), _, (high_least, _)) = dir_edges_of(
            d,
            first.shapes[i].0,
            &boxes_first[i],
            second.shapes[j].0,
            &boxes_second[j],
        );
        high_least.zip(low_most).is_some_and(|(h, l)| h - l >= gap)
    };
    let order_holds = |d: usize, i: usize, j: usize, gap: i128| -> bool {
        let (_, (_, low_most), _, (high_least, _)) = dir_edges_of(
            d,
            first.order_shapes[i].0,
            &first.order_boxes[i],
            second.order_shapes[j].0,
            &second.order_boxes[j],
        );
        high_least.zip(low_most).is_some_and(|(h, l)| h - l >= gap)
    };
    let order_can = |d: usize, i: usize, j: usize, gap: i128| -> bool {
        let (_, (low_least, _), _, (_, high_most)) = dir_edges_of(
            d,
            first.order_shapes[i].0,
            &first.order_boxes[i],
            second.order_shapes[j].0,
            &second.order_boxes[j],
        );
        high_most.zip(low_least).is_none_or(|(h, l)| h - l >= gap)
    };
    let clusters = [first.clusters, second.clusters, cross];
    let widths = [first.widths, second.widths];
    for (&obj_a, idxs_a) in first_by_obj.iter() {
        for (&obj_b, idxs_b) in second_by_obj.iter() {
            if obj_a == obj_b {
                continue;
            }
            let mut same_layer: Ordered<String, Vec<ShapeGap>> = Ordered::new();
            let mut cross_layer: Vec<ShapeGap> = Vec::new();
            for &i in idxs_a {
                for &j in idxs_b {
                    let gap = gap_of(
                        spacing,
                        first.shapes[i],
                        second.shapes[j],
                        &clusters,
                        widths,
                    )?;
                    if gap == 0 {
                        continue;
                    }
                    let la = &first.shapes[i].0.layer;
                    let lb = &second.shapes[j].0.layer;
                    if la == lb {
                        same_layer
                            .setdefault(la.clone(), Vec::new)
                            .push((i, j, gap));
                    } else {
                        cross_layer.push((i, j, gap));
                    }
                }
            }
            if same_layer.is_empty() && cross_layer.is_empty() {
                continue;
            }
            let needs_unlayered = cross_layer
                .iter()
                .any(|&(i, j, gap)| !(0..4).any(|d| pair_holds(d, i, j, gap)));
            let candidate_layers: Vec<Vec<String>> = if needs_unlayered {
                vec![Vec::new()]
            } else {
                same_layer
                    .iter()
                    .filter(|(_, req)| {
                        req.iter()
                            .any(|&(i, j, gap)| !(0..4).any(|d| pair_holds(d, i, j, gap)))
                    })
                    .map(|(layer, _)| vec![layer.clone()])
                    .collect()
            };
            for layers in candidate_layers {
                // Match `open_orders::facing_end`: when a multi-segment
                // straight run comes BEFORE the other object along the run's
                // own axis, name the run by its tail segment so Draw checks
                // the run's facing end rather than only its head segment.
                let mut open: Vec<(usize, &str, &str, Vec<ShapeGap>)> = Vec::new();
                for (d_idx, &(direction, forward)) in DIRS.iter().enumerate() {
                    let is_x = matches!(direction, Direction::LEFT_TO_RIGHT);
                    let eff_a = if forward
                        && let Some((last, horiz)) = first.run_ends.get(obj_a)
                        && *horiz == is_x
                    {
                        last.as_str()
                    } else {
                        obj_a
                    };
                    let eff_b = if !forward
                        && let Some((last, horiz)) = second.run_ends.get(obj_b)
                        && *horiz == is_x
                    {
                        last.as_str()
                    } else {
                        obj_b
                    };
                    let order_a = first_order_by_obj.get(eff_a).map_or(&[][..], Vec::as_slice);
                    let order_b = second_order_by_obj
                        .get(eff_b)
                        .map_or(&[][..], Vec::as_slice);
                    let mut enforced: Vec<ShapeGap> = Vec::new();
                    for &i in order_a {
                        for &j in order_b {
                            if let Some(kept) = order_draw_gap(
                                spacing,
                                &layers,
                                first.order_shapes[i],
                                second.order_shapes[j],
                                &clusters,
                                widths,
                            )? {
                                enforced.push((i, j, kept));
                            }
                        }
                    }
                    if enforced
                        .iter()
                        .all(|&(i, j, gap)| order_can(d_idx, i, j, gap))
                    {
                        open.push((d_idx, eff_a, eff_b, enforced));
                    }
                }
                let what = if layers.is_empty() {
                    format!("{obj_a} and {obj_b}")
                } else {
                    format!("{obj_a} and {obj_b} on {}", layers.join(", "))
                };
                if open.is_empty() {
                    constraints.add_row(row(
                        vec![(first.guard.to_string(), 1), (second.guard.to_string(), 1)],
                        0,
                        Some(1),
                        &format!("{what}: no order keeps them apart where both are drawn"),
                        &names,
                        "",
                        "",
                    )?);
                    continue;
                }
                let guard = both(
                    constraints,
                    &mut out.boths,
                    first.guard,
                    second.guard,
                    &names,
                )?;
                let n = out.made;
                out.made += 1;
                let mut one: Vec<(String, i128)> = Vec::new();
                for (k, (d_idx, eff_a, eff_b, enforced)) in open.iter().enumerate() {
                    let (direction, forward) = DIRS[*d_idx];
                    let z = if open.len() == 1 {
                        guard.clone()
                    } else {
                        format!("{OWN}order.{n}.{k}")
                    };
                    for &(i, j, gap) in enforced {
                        if order_holds(*d_idx, i, j, gap) {
                            continue;
                        }
                        let (low, _, high, _) = dir_edges_of(
                            *d_idx,
                            first.order_shapes[i].0,
                            &first.order_boxes[i],
                            second.order_shapes[j].0,
                            &second.order_boxes[j],
                        );
                        let d = Wide::new(
                            &low.variable,
                            &high.variable,
                            gap + low.offset - high.offset,
                            &format!("{what}, {gap} nm apart"),
                            &[*eff_a, *eff_b],
                        );
                        let (x, y, units) = constraints.unpinned(&d.before, &d.after, d.distance);
                        let terms = diff_terms(&x, &y);
                        constraints.add_row(
                            row(terms, units, None, &d.reason, &d.names, "", "")?
                                .with_enforcement(z.clone(), false),
                        );
                    }
                    let items = if forward {
                        vec![(*eff_a).to_string(), (*eff_b).to_string()]
                    } else {
                        vec![(*eff_b).to_string(), (*eff_a).to_string()]
                    };
                    let mut guards = vec![first.guard.to_string(), second.guard.to_string()];
                    if open.len() > 1 {
                        guards.push(z.clone());
                        one.push((z, 1));
                    }
                    out.taken.push(Taken {
                        guards,
                        order: SpatialOrder {
                            direction: EnumValue::from(direction),
                            items,
                            layers: layers.clone(),
                            own: true,
                            ..Default::default()
                        },
                    });
                }
                if one.len() > 1 {
                    out.ties
                        .extend(one[1..].iter().rev().map(|(z, _)| z.clone()));
                    one.push((guard, -1));
                    constraints.add_row(row(
                        one,
                        0,
                        Some(0),
                        &format!("{what}: one order where both are drawn"),
                        &names,
                        "",
                        "",
                    )?);
                }
            }
        }
    }
    Ok(())
}

/// Resolve `slot` under `local`'s chosen site alternatives, if `slot` belongs
/// to a site in `local`'s orbit and is bound by `local`'s choice.
fn bound_node<'a>(
    sites: &'a Sites<'a>,
    choice: &[(String, String)],
    slot: &str,
) -> Option<&'a str> {
    let s = sites.slot_site(slot)?;
    let site = &sites.graph.sites[s];
    let alt_name = choice.iter().find(|(sn, _)| sn == &site.name)?.1.as_str();
    let alt = site.alternatives.iter().find(|a| a.name == alt_name)?;
    alt.bindings
        .iter()
        .find(|b| b.slot == slot)
        .map(|b| b.node.as_str())
}

/// The point variable name (`<name>.x` / `<name>.y`) of `node`, resolving
/// `Via.at` to its anchor node as `graph_rows` does.
fn point_of(nodes: &Ordered<String, Node>, name: &str) -> String {
    match nodes.get(name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Via(v)) => v.at.clone().unwrap_or_else(|| name.to_string()),
        _ => name.to_string(),
    }
}

/// Enforce `graph.distances`, `graph.orders` + `Stated::Ordered`,
/// `graph.correspondences.pairs`, and `Stated::Sided` whenever a relation
/// names slots belonging to two distinct orbits (`o1 != o2`). Single-orbit
/// and slot-to-base relations are already materialized in `site_locals::local`;
/// cross-orbit relations drop during single-orbit partial materialization and
/// are restored here guarded by `b_both`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cross_orbit_relations<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    sites: &Sites<'_>,
    stated: &[Stated],
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    spacing: &Spacing<'_>,
    cross: &Clusters,
    locals: &[Local<S>],
    live: &[usize],
    owned: &[(usize, Vec<(Footprint, bool)>)],
    out: &mut Ordering,
    solver: S,
) -> Result<(), Error> {
    let mut orbit_of_site: HashMap<usize, usize> = HashMap::new();
    for (o, orbit) in sites.orbits.iter().enumerate() {
        for &s in &orbit.sites {
            orbit_of_site.insert(s, o);
        }
    }
    let slot_orbit = |name: &str| -> Option<usize> {
        let s = sites.slot_site(name)?;
        orbit_of_site.get(&s).copied()
    };
    let mut by_orbit: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut shapes_by_local: HashMap<usize, &[(Footprint, bool)]> = HashMap::new();
    for (pos, &n) in live.iter().enumerate() {
        by_orbit.entry(locals[n].orbit).or_default().push(n);
        shapes_by_local.insert(n, &owned[pos].1);
    }
    let grid = constraints.grid;

    // 1. Cross-orbit `graph.distances`.
    for dist in &sites.graph.distances {
        let (Some(o1), Some(o2)) = (slot_orbit(&dist.first), slot_orbit(&dist.second)) else {
            continue;
        };
        if o1 == o2 {
            continue;
        }
        let (Some(l1s), Some(l2s)) = (by_orbit.get(&o1), by_orbit.get(&o2)) else {
            continue;
        };
        let axis = if dist.across_y { "y" } else { "x" };
        let label = if dist.label.is_empty() {
            dist.name.as_str()
        } else {
            dist.label.as_str()
        };
        for &i1 in l1s {
            for &i2 in l2s {
                let (l1, l2) = (&locals[i1], &locals[i2]);
                let (Some(n1), Some(n2)) = (
                    bound_node(sites, &l1.choice, &dist.first),
                    bound_node(sites, &l2.choice, &dist.second),
                ) else {
                    continue;
                };
                let p1 = format!("{}.{axis}", point_of(&l1.own_nodes, n1));
                let p2 = format!("{}.{axis}", point_of(&l2.own_nodes, n2));
                let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                let guard = both(constraints, &mut out.boths, &l1.guard, &l2.guard, &names)?;
                for d in graph_rows::distance_differences(dist, &p1, &p2, label, grid) {
                    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
                    let terms = diff_terms(&a, &b);
                    constraints.add_row(
                        row(terms, units, None, &d.reason, &d.names, "", "")?
                            .with_enforcement(guard.clone(), false),
                    );
                }
            }
        }
    }

    // 2. Cross-orbit `graph.orders` and `Stated::Ordered`, assembled edge by
    // edge with `graph_rows::order_differences` for drawing-identical semantics.
    let mut all_orders: Vec<SpatialOrder> = sites.graph.orders.clone();
    for s in stated {
        if let Stated::Ordered(o) = s {
            all_orders.push(open_orders::spatial(o));
        }
    }
    for (ord_idx, order) in all_orders.iter().enumerate() {
        if order.direction.as_known().is_none() {
            continue;
        }
        let label = if !order.label.is_empty() {
            order.label.clone()
        } else if !order.name.is_empty() {
            order.name.clone()
        } else {
            format!("order[{ord_idx}]")
        };
        for pair in order.items.windows(2) {
            let (first_slot, second_slot) = (pair[0].as_str(), pair[1].as_str());
            let (Some(o1), Some(o2)) = (slot_orbit(first_slot), slot_orbit(second_slot)) else {
                continue;
            };
            if o1 == o2 {
                continue;
            }
            let (Some(l1s), Some(l2s)) = (by_orbit.get(&o1), by_orbit.get(&o2)) else {
                continue;
            };
            for &i1 in l1s {
                for &i2 in l2s {
                    let (l1, l2) = (&locals[i1], &locals[i2]);
                    let (Some(n1), Some(n2)) = (
                        bound_node(sites, &l1.choice, first_slot),
                        bound_node(sites, &l2.choice, second_slot),
                    ) else {
                        continue;
                    };
                    let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
                    extents.insert(
                        n1.to_string(),
                        l1.slot_extents.get(n1).cloned().unwrap_or_default(),
                    );
                    extents.insert(
                        n2.to_string(),
                        l2.slot_extents.get(n2).cloned().unwrap_or_default(),
                    );
                    let mut own: Ordered<String, Vec<Footprint>> = Ordered::new();
                    if let Some(fs) = l1.slot_own.get(n1) {
                        own.insert(n1.to_string(), fs.clone());
                    }
                    if let Some(fs) = l2.slot_own.get(n2) {
                        own.insert(n2.to_string(), fs.clone());
                    }
                    let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
                    if let Some(fs) = l1.slot_rooms.get(n1) {
                        rooms.insert(n1.to_string(), fs.clone());
                    }
                    if let Some(fs) = l2.slot_rooms.get(n2) {
                        rooms.insert(n2.to_string(), fs.clone());
                    }
                    let mut widened_by: Ordered<String, String> = Ordered::new();
                    if let Some(w) = l1.slot_widened.get(n1) {
                        widened_by.insert(n1.to_string(), w.clone());
                    }
                    if let Some(w) = l2.slot_widened.get(n2) {
                        widened_by.insert(n2.to_string(), w.clone());
                    }
                    let mut widths = l1.widths.clone().expect("live widths");
                    widths.merge(l2.widths.as_ref().expect("live widths"));
                    let mut clustered = cross.clone();
                    merge_clusters(&mut clustered, &l1.clusters);
                    merge_clusters(&mut clustered, &l2.clusters);
                    let default_space = l1
                        .default_space
                        .into_iter()
                        .chain(l2.default_space)
                        .max()
                        .unwrap_or(0);
                    let order_spaces = OrderSpaces {
                        tech: spacing.tech,
                        extents,
                        own,
                        rooms,
                        widened_by: &widened_by,
                        objects: &read.objects,
                        default_space,
                        spaced: spacing.spaced,
                        clustered,
                        gaps: RefCell::new(HashMap::new()),
                        wide: RefCell::new(HashMap::new()),
                        widths,
                    };
                    let two_order = SpatialOrder {
                        items: vec![n1.to_string(), n2.to_string()],
                        ..order.clone()
                    };
                    let diffs = graph_rows::order_differences(&order_spaces, &two_order, &label)?;
                    if diffs.is_empty() {
                        continue;
                    }
                    let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                    let guard = both(constraints, &mut out.boths, &l1.guard, &l2.guard, &names)?;
                    for d in diffs {
                        let (x, y, units) = constraints.unpinned(&d.before, &d.after, d.distance);
                        if x == y && units <= 0 {
                            continue;
                        }
                        let terms = diff_terms(&x, &y);
                        constraints.add_row(
                            row(terms, units, None, &d.reason, &d.names, "", "")?
                                .with_enforcement(guard.clone(), false),
                        );
                    }
                }
            }
        }
    }

    // 3. Cross-orbit `graph.correspondences.pairs`.
    let pinned_owned: Vec<(String, i64)> = constraints
        .pinned
        .iter()
        .map(|(n, &v)| (n.clone(), v))
        .collect();
    for corr in &sites.graph.correspondences {
        for pair in &corr.pairs {
            let (Some(o1), Some(o2)) = (slot_orbit(&pair.first), slot_orbit(&pair.second)) else {
                continue;
            };
            if o1 == o2 {
                continue;
            }
            let (Some(l1s), Some(l2s)) = (by_orbit.get(&o1), by_orbit.get(&o2)) else {
                continue;
            };
            for &i1 in l1s {
                for &i2 in l2s {
                    let (l1, l2) = (&locals[i1], &locals[i2]);
                    let (Some(n1), Some(n2)) = (
                        bound_node(sites, &l1.choice, &pair.first),
                        bound_node(sites, &l2.choice, &pair.second),
                    ) else {
                        continue;
                    };
                    let mut mini_corr = corr.clone();
                    mini_corr.pairs = vec![Pair {
                        first: n1.to_string(),
                        second: n2.to_string(),
                        ..Default::default()
                    }];
                    let mini_graph = Graph {
                        correspondences: vec![mini_corr],
                        ..Default::default()
                    };
                    let mut mini_nodes = read.nodes.clone();
                    for (k, v) in l1.own_nodes.iter().chain(l2.own_nodes.iter()) {
                        mini_nodes.insert(k.clone(), v.clone());
                    }
                    let pinned_pairs: Vec<(&str, i64)> =
                        pinned_owned.iter().map(|(n, v)| (n.as_str(), *v)).collect();
                    let mut tmp = Constraints::new(grid, &pinned_pairs, solver.clone());
                    let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                    match graph_rows::correspondences(
                        &mut tmp,
                        &mini_graph,
                        &mini_nodes,
                        &read.terminals,
                        &read.pin_sites,
                        &held_rows.pin_rows,
                        &held_rows.pin_frames,
                        &held_rows.rows_at,
                        &[],
                    ) {
                        Ok(()) => {
                            let guard =
                                both(constraints, &mut out.boths, &l1.guard, &l2.guard, &names)?;
                            for e in &tmp.edges {
                                let (a, b, units) = constraints.unpinned(
                                    &e.before,
                                    &e.after,
                                    i128::from(e.distance),
                                );
                                let terms = diff_terms(&a, &b);
                                constraints.add_row(
                                    row(terms, units, None, &e.reason, &e.names, "", &e.source)?
                                        .with_enforcement(guard.clone(), false),
                                );
                            }
                            for r in tmp.sums() {
                                let mut made = r.clone();
                                made.enforcement = Some((guard.clone(), false));
                                constraints.add_row(made);
                            }
                        }
                        Err(_) => {
                            constraints.add_row(row(
                                vec![(l1.guard.clone(), 1), (l2.guard.clone(), 1)],
                                0,
                                Some(1),
                                &format!(
                                    "{}: {} and {} can't hold as counterparts where both are drawn",
                                    corr.name, n1, n2
                                ),
                                &names,
                                "",
                                "",
                            )?);
                        }
                    }
                }
            }
        }
    }

    // 4. Cross-orbit `Stated::Sided`.
    for s in stated {
        let Stated::Sided(sided) = s else { continue };
        let (Some(o1), Some(o2)) = (slot_orbit(&sided.via), slot_orbit(&sided.other)) else {
            continue;
        };
        if o1 == o2 {
            continue;
        }
        let (Some(l1s), Some(l2s)) = (by_orbit.get(&o1), by_orbit.get(&o2)) else {
            continue;
        };
        for &i1 in l1s {
            for &i2 in l2s {
                let (l1, l2) = (&locals[i1], &locals[i2]);
                let (Some(n1), Some(n2)) = (
                    bound_node(sites, &l1.choice, &sided.via),
                    bound_node(sites, &l2.choice, &sided.other),
                ) else {
                    continue;
                };
                let w1 = l1.widths.as_ref().expect("live widths");
                let w2 = l2.widths.as_ref().expect("live widths");
                let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                let mut guard: Option<String> = None;
                for (a, a_room) in shapes_by_local[&i1] {
                    if *a_room || a.object() != n1 || a.layer != sided.layer {
                        continue;
                    }
                    for (b, b_room) in shapes_by_local[&i2] {
                        if *b_room || b.object() != n2 {
                            continue;
                        }
                        let gap = gap_of(
                            spacing,
                            (a, false),
                            (b, false),
                            &[&l1.clusters, &l2.clusters, cross],
                            [w1, w2],
                        )?;
                        if gap == 0 {
                            continue;
                        }
                        let (low, high) = match sided.relation {
                            Relation::LeftOf => (&a.x1, &b.x0),
                            Relation::RightOf => (&b.x1, &a.x0),
                            Relation::Below => (&a.y1, &b.y0),
                            Relation::Above => (&b.y1, &a.y0),
                        };
                        let g = match &guard {
                            Some(g) => g.clone(),
                            None => {
                                let g = both(
                                    constraints,
                                    &mut out.boths,
                                    &l1.guard,
                                    &l2.guard,
                                    &names,
                                )?;
                                guard = Some(g.clone());
                                g
                            }
                        };
                        let distance = gap + low.offset - high.offset;
                        let (x, y, units) =
                            constraints.unpinned(&low.variable, &high.variable, distance);
                        let terms = diff_terms(&x, &y);
                        constraints.add_row(
                            row(
                                terms,
                                units,
                                None,
                                &format!(
                                    "{} {} {} on {}",
                                    n1,
                                    sided.relation.word(),
                                    n2,
                                    sided.layer
                                ),
                                &[n1.to_string(), n2.to_string()],
                                "",
                                "",
                            )?
                            .with_enforcement(g, false),
                        );
                    }
                }
            }
        }
    }

    Ok(())
}

/// Merge `more` into `dst` (pairs, gaps, tight set, and before-cut holders).
fn merge_clusters(dst: &mut Clusters, more: &Clusters) {
    for (layer, pair) in &more.pairs {
        dst.pairs.insert((layer.clone(), pair.clone()));
    }
    for (layer, &gaps) in more.gaps.iter() {
        dst.gaps.insert(layer.clone(), gaps);
    }
    for t in &more.tight {
        dst.tight.insert(t.clone());
    }
    for (key, before) in more.before.iter() {
        let had = dst.before.get(key).cloned().unwrap_or_default();
        let mut holders = had.holders;
        holders.extend(before.holders.iter().cloned());
        dst.before.insert(
            key.clone(),
            Before {
                holders,
                crowded: had.crowded || before.crowded,
            },
        );
    }
}

/// Relative `(anchor_idx, min_low, max_high)` of an axis interval against a
/// `$row.*` or `$frame.*` anchor.
type AnchorRel = (usize, Option<i128>, Option<i128>);

/// One via or drawn-before-routing cut group on an arrayed cut layer, for
/// cross-orbit array-cluster detection and active-set projection.
struct ClusterVia {
    name: String,
    owner_alt: Option<usize>,
    orbit: Option<usize>,
    /// True when this unconditional (`owner_alt: None`) entry replaces a base
    /// via whose cuts on `layer` are overridden identically by every live
    /// alternative of at least one orbit. Unlike unchanged `D_uncond` vias,
    /// clusters involving an `always_site` via are not already enforced by
    /// `D_uncond`.
    always_site: bool,
    /// Orbits whose every live alternative overrides this base via's cuts on
    /// `layer` with identical geometry (non-empty iff `always_site`).
    always_orbits: Vec<usize>,
    is_before: bool,
    before_holders: BTreeSet<String>,
    before_crowded: bool,
    cut_count: i128,
    is_block: bool,
    is_array: bool,
    /// Tight by its fixed cut footprints alone (matching `array_rule::tight`),
    /// which `project` exports to `decided.clusters.tight`; open cut choices
    /// are marked tight by `draw_pass`'s `Clusters::held(chosen_choices)` only
    /// when Decide actually selects a 2-cut option.
    fixed_tight: bool,
    /// Tight either by fixed footprints or because an allowed 2-cut option of
    /// its `CutChoice` can make it tight, used for sound enforcement of newly
    /// triggered cross-orbit / bridged array pairs during Decide.
    can_be_tight: bool,
    bbox: Footprint,
    grown_bbox: Footprint,
    bbox_bounds: Boxed,
    grown_bounds: Boxed,
    /// Relative bounds of `grown_bbox` on X against `$frame.*` anchors and on Y
    /// against `$row.*` anchors, for proving cross-orbit separation across
    /// moving rows/frames without CP-SAT.
    x_rel: Vec<AnchorRel>,
    y_rel: Vec<AnchorRel>,
}

struct LayerClusters {
    layer: String,
    array_space: i64,
    past: i128,
    vias: Vec<ClusterVia>,
    /// Minimal non-empty active-alternative witness sets per triggered pair
    /// `(i, j)`. Empty-witness `(base, base)` / `(base, before)` pairs are
    /// already carried by `D_uncond`'s `orders.clustered`.
    witnesses: Vec<(usize, usize, Vec<BTreeSet<usize>>)>,
}

/// Cross-orbit array-cluster selection (`CrossClusters`): holds the held
/// `Clusters` table read by `cross_held` and `cross_orbit_relations`, and
/// retains per-layer via records so `project` can compute the exact winning
/// `Clusters` for the chosen active alternatives.
#[derive(Default)]
pub(crate) struct CrossClusters {
    pub held: Clusters,
    layers: Vec<LayerClusters>,
}

/// Bounding box of `fs` (all sharing one `(x, y)` variable pair), optionally
/// grown by `grow` nm on all four sides.
fn cuts_bbox(fs: &[Footprint], grow: i128) -> Footprint {
    let f = &fs[0];
    let low = |e: fn(&Footprint) -> i128| fs.iter().map(e).min().expect("cuts");
    let high = |e: fn(&Footprint) -> i128| fs.iter().map(e).max().expect("cuts");
    Footprint {
        x0: Expr::new(&f.x0.variable, low(|g| g.x0.offset) - grow),
        y0: Expr::new(&f.y0.variable, low(|g| g.y0.offset) - grow),
        x1: Expr::new(&f.x1.variable, high(|g| g.x1.offset) + grow),
        y1: Expr::new(&f.y1.variable, high(|g| g.y1.offset) + grow),
        ..f.clone()
    }
}

fn via_compatible(a: &ClusterVia, b: &ClusterVia) -> bool {
    if !a.is_before && !b.is_before && a.name == b.name {
        return false;
    }
    !(a.owner_alt.is_some()
        && b.owner_alt.is_some()
        && a.orbit == b.orbit
        && a.owner_alt != b.owner_alt)
}

fn boxes_near(ab: &Boxed, bb: &Boxed, space: i128) -> bool {
    let apart = bb[0].0.zip(ab[2].1).is_some_and(|(h, l)| h - l >= space)
        || ab[0].0.zip(bb[2].1).is_some_and(|(h, l)| h - l >= space)
        || bb[1].0.zip(ab[3].1).is_some_and(|(h, l)| h - l >= space)
        || ab[1].0.zip(bb[3].1).is_some_and(|(h, l)| h - l >= space);
    !apart
}

/// Union (conservative hull) of two coordinate intervals `a` and `b`.
fn hull_interval(a: Bounds, b: Bounds) -> Bounds {
    (
        a.0.zip(b.0).map(|(x, y)| x.min(y)),
        a.1.zip(b.1).map(|(x, y)| x.max(y)),
    )
}

/// Intersection (tighter bound) of two coordinate intervals `a` and `b`.
fn intersect_interval(a: Bounds, b: Bounds) -> Bounds {
    let lo = match (a.0, b.0) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) | (None, x) => x,
    };
    let hi = match (a.1, b.1) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) | (None, x) => x,
    };
    (lo, hi)
}

fn hull_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        hull_interval(a[0], b[0]),
        hull_interval(a[1], b[1]),
        hull_interval(a[2], b[2]),
        hull_interval(a[3], b[3]),
    ]
}

fn intersect_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        intersect_interval(a[0], b[0]),
        intersect_interval(a[1], b[1]),
        intersect_interval(a[2], b[2]),
        intersect_interval(a[3], b[3]),
    ]
}

/// Conservative union of relative anchor bounds across two alternatives of one
/// orbit: retains only bounds valid in both `a` and `b`.
fn hull_anchor_rel(a: &[AnchorRel], b: &[AnchorRel]) -> Vec<AnchorRel> {
    let mut out = Vec::new();
    for &(idx, a_lo, a_hi) in a {
        if let Some(&(_, b_lo, b_hi)) = b.iter().find(|&&(j, _, _)| j == idx) {
            let (lo, hi) = hull_interval((a_lo, a_hi), (b_lo, b_hi));
            if lo.is_some() || hi.is_some() {
                out.push((idx, lo, hi));
            }
        }
    }
    out
}

/// Tighten `dst` with anchor bounds from `more` (valid across another
/// guaranteed orbit).
fn intersect_anchor_rel(dst: &mut Vec<AnchorRel>, more: &[AnchorRel]) {
    for &(idx, m_lo, m_hi) in more {
        if let Some(entry) = dst.iter_mut().find(|(j, _, _)| *j == idx) {
            let (lo, hi) = intersect_interval((entry.1, entry.2), (m_lo, m_hi));
            entry.1 = lo;
            entry.2 = hi;
        } else {
            dst.push((idx, m_lo, m_hi));
        }
    }
}

/// Whether the pure difference graph of `constraints` proves `a` and `b` at
/// least `space` nm apart on some side (cancelling shared moving row/frame
/// offsets without invoking CP-SAT on guarded sum rows).
fn separated_by_diffs<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    space: i128,
) -> Result<bool, metric::Error> {
    for (low, high) in [
        (&a.x1, &b.x0),
        (&b.x1, &a.x0),
        (&a.y1, &b.y0),
        (&b.y1, &a.y0),
    ] {
        let (least, _) = constraints.between(&low.variable, &high.variable)?;
        if least.is_some_and(|l| l + high.offset - low.offset >= space) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether relative bounds against shared `$row.*` or `$frame.*` anchors prove
/// `a_rel` and `b_rel` at least `space` nm apart via the triangle inequality
/// `b_min + (anchor_b - anchor_a)_min - a_max >= space` (or symmetric).
fn anchors_apart(
    a_rel: &[AnchorRel],
    b_rel: &[AnchorRel],
    diff: &[Vec<Option<i128>>],
    space: i128,
) -> bool {
    for &(u, a_min, a_max) in a_rel {
        for &(w, b_min, b_max) in b_rel {
            if let (Some(am), Some(bm), Some(d)) = (a_max, b_min, diff[u][w])
                && bm + d - am >= space
            {
                return true;
            }
            if let (Some(am), Some(bm), Some(d)) = (a_min, b_max, diff[w][u])
                && am + d - bm >= space
            {
                return true;
            }
        }
    }
    false
}

/// Precompute pairwise unconditional lower bounds `anchors[w] - anchors[u]` on
/// `constraints`.
fn anchor_diffs<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    anchors: &[&str],
) -> Result<Vec<Vec<Option<i128>>>, metric::Error> {
    let n = anchors.len();
    let mut diff = vec![vec![None; n]; n];
    for (u, &au) in anchors.iter().enumerate() {
        diff[u][u] = Some(0);
        for (w, &aw) in anchors.iter().enumerate() {
            if u != w {
                diff[u][w] = constraints.between(au, aw)?.0;
            }
        }
    }
    Ok(diff)
}

/// Precompute `(anchor_idx, min_low, max_high)` of `[low, high]` relative to
/// each anchor in `anchors` on `probe`.
fn anchor_rel<S: Solver + Clone>(
    probe: &mut Constraints<S>,
    anchors: &[&str],
    low: &Expr,
    high: &Expr,
) -> Result<Vec<AnchorRel>, metric::Error> {
    let mut out = Vec::new();
    for (idx, &anchor) in anchors.iter().enumerate() {
        let min_lo = probe
            .between(anchor, &low.variable)?
            .0
            .map(|d| d + low.offset);
        let max_hi = probe
            .between(anchor, &high.variable)?
            .1
            .map(|d| d + high.offset);
        if min_lo.is_some() || max_hi.is_some() {
            out.push((idx, min_lo, max_hi));
        }
    }
    Ok(out)
}

/// Emit a 4-side separation disjunction between cut bboxes `a` and `b` at
/// `gap` nm, optionally guarded by `guard` (and `taken_guards`), recording
/// taken `SpatialOrder` entries in `out`.
#[allow(clippy::too_many_arguments)]
fn separate_bbox_guarded<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    ab: &Boxed,
    b: &Footprint,
    bb: &Boxed,
    gap: i128,
    guard: Option<&str>,
    taken_guards: &[String],
    names: &[String],
    out: &mut Ordering,
) -> Result<(), Error> {
    let sides: [(&Expr, Bounds, &Expr, Bounds, Direction, bool); 4] = [
        (&a.x1, ab[2], &b.x0, bb[0], Direction::LEFT_TO_RIGHT, true),
        (&b.x1, bb[2], &a.x0, ab[0], Direction::LEFT_TO_RIGHT, false),
        (&a.y1, ab[3], &b.y0, bb[1], Direction::BOTTOM_TO_TOP, true),
        (&b.y1, bb[3], &a.y0, ab[1], Direction::BOTTOM_TO_TOP, false),
    ];
    let mut open = Vec::new();
    for (low, (_, low_most), high, (high_least, _), direction, forward) in sides {
        if let (Some(h), Some(l)) = (high_least, low_most)
            && h - l >= gap
        {
            return Ok(());
        }
        open.push((low, high, direction, forward));
    }
    let can = [
        bb[0].1.zip(ab[2].0).is_none_or(|(h, l)| h - l >= gap),
        ab[0].1.zip(bb[2].0).is_none_or(|(h, l)| h - l >= gap),
        bb[1].1.zip(ab[3].0).is_none_or(|(h, l)| h - l >= gap),
        ab[1].1.zip(bb[3].0).is_none_or(|(h, l)| h - l >= gap),
    ];
    let open: Vec<_> = open
        .into_iter()
        .zip(can)
        .filter(|(_, can)| *can)
        .map(|(o, _)| o)
        .collect();
    let what = format!("{} and {} on {}", a.object(), b.object(), a.layer);
    if open.is_empty() {
        let Some(g) = guard else {
            return Err(Error::Layout(format!(
                "{what}: no array-spaced order keeps them apart"
            )));
        };
        constraints.add_row(row(
            vec![(g.to_string(), 1)],
            0,
            Some(0),
            &format!("{what}: no array-spaced order keeps them apart"),
            names,
            "",
            "",
        )?);
        return Ok(());
    }
    let n = out.made;
    out.made += 1;
    let mut one: Vec<(String, i128)> = Vec::new();
    for (k, (low, high, direction, forward)) in open.iter().enumerate() {
        let z = if open.len() == 1 {
            guard.map(str::to_string)
        } else {
            Some(format!("{OWN}array.{n}.{k}"))
        };
        let d = Wide::new(
            &low.variable,
            &high.variable,
            gap + low.offset - high.offset,
            &format!("{what}, array {gap} nm apart"),
            &[a.object(), b.object()],
        );
        let (x, y, units) = constraints.unpinned(&d.before, &d.after, d.distance);
        let terms = diff_terms(&x, &y);
        let mut r = row(terms, units, None, &d.reason, &d.names, "", "")?;
        if let Some(ref z_lit) = z {
            r = r.with_enforcement(z_lit.clone(), false);
        }
        constraints.add_row(r);
        let items = if *forward {
            vec![a.object().to_string(), b.object().to_string()]
        } else {
            vec![b.object().to_string(), a.object().to_string()]
        };
        let mut guards = taken_guards.to_vec();
        if open.len() > 1 {
            let z_lit = z.expect("disjunction indicator");
            guards.push(z_lit.clone());
            one.push((z_lit, 1));
        }
        // `SpatialOrder` only names graph items or placed objects, never the
        // reserved `"existing geometry"` holder of unheld pre-existing shapes.
        if a.object() != UNHELD && b.object() != UNHELD {
            out.taken.push(Taken {
                guards,
                order: SpatialOrder {
                    direction: EnumValue::from(*direction),
                    items,
                    layers: vec![a.layer.clone()],
                    own: true,
                    ..Default::default()
                },
            });
        }
    }
    if one.len() > 1 {
        out.ties
            .extend(one[1..].iter().rev().map(|(z, _)| z.clone()));
        if let Some(g) = guard {
            one.push((g.to_string(), -1));
            constraints.add_row(row(
                one,
                0,
                Some(0),
                &format!("{what}: one array-spaced order where active"),
                names,
                "",
                "",
            )?);
        } else {
            constraints.add_row(row(
                one,
                1,
                Some(1),
                &format!("{what}: one array-spaced order"),
                names,
                "",
                "",
            )?);
        }
    }
    Ok(())
}

/// Detect array-rule clusters across base vias, cuts drawn before the routing,
/// and all live site alternatives (`cross_clusters`), building the held
/// `Clusters` table for `cross_held` / `cross_orbit_relations` and emitting
/// guarded array-spacing disjunctions for any newly-triggered `(base/before,
/// site)` or `(base, base)` pair not already enforced by single-orbit or base
/// `array_rule::selected`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cross_clusters<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    uncond_probe: &mut Constraints<S>,
    rows_at: &Ordered<String, i64>,
    base_footprints: &[Footprint],
    base_before: &[(Footprint, Shape)],
    base_clusters: &Clusters,
    locals: &[Local<S>],
    live: &[usize],
    probes: &mut [Constraints<S>],
    probe_of: &HashMap<usize, usize>,
    all_choices: &[CutChoice],
    out: &mut Ordering,
) -> Result<CrossClusters, Error> {
    let mut arrayed_layers: BTreeSet<String> = BTreeSet::new();
    for f in base_footprints {
        if array_rule::arrayed(tech, &f.layer) {
            arrayed_layers.insert(f.layer.clone());
        }
    }
    for &n in live {
        for f in &locals[n].footprints {
            if array_rule::arrayed(tech, &f.layer) {
                arrayed_layers.insert(f.layer.clone());
            }
        }
    }
    if arrayed_layers.is_empty() {
        return Ok(CrossClusters::default());
    }
    let mut choice_can_two: HashSet<(String, String)> = HashSet::new();
    for c in all_choices {
        for (v, cuts) in &c.members {
            for cut_name in cuts {
                if !array_rule::arrayed(tech, cut_name) {
                    continue;
                }
                let can_two = c.options.iter().any(|opt| {
                    opt.iter().any(|(cut, w)| {
                        cut == cut_name && *w != Way::One && !c.left_out.contains(w)
                    })
                });
                if can_two {
                    choice_can_two.insert((v.clone(), cut_name.clone()));
                }
            }
        }
    }
    let x_anchors: Vec<&str> = rows_at
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| k.starts_with("$frame."))
        .collect();
    let y_anchors: Vec<&str> = rows_at
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| k.starts_with("$row."))
        .collect();
    let x_anchor_diff = anchor_diffs(uncond_probe, &x_anchors)?;
    let y_anchor_diff = anchor_diffs(uncond_probe, &y_anchors)?;
    let mut result = CrossClusters::default();
    let mut and_id = 0usize;
    let mut and_cache: HashMap<Vec<usize>, String> = HashMap::new();
    for layer in arrayed_layers {
        let cut = tech.cut(&layer)?;
        let array_cuts = i128::from(cut.array_cuts);
        let array_space = cut.array_space_nm;
        let past = i128::from(cut.array_reach_nm) + i128::from(tech.grid());
        let single_grow = floor_div_wide(i128::from(cut.size_nm) + i128::from(cut.space_nm) + 1, 2);
        let mut vias: Vec<ClusterVia> = Vec::new();

        // Base routed vias on `layer`.
        let mut base_by_via: Ordered<String, Vec<Footprint>> = Ordered::new();
        for f in base_footprints {
            if f.layer == layer {
                base_by_via
                    .setdefault(f.owner.clone(), Vec::new)
                    .push(f.clone());
            }
        }
        // Collapse base vias whose cuts on `layer` are overridden with the
        // exact same cut geometry by every live alternative of at least one
        // orbit (e.g., dense chains of M4/M5 sites that all form identical
        // `via3`/`via4` arrays) into unconditional `always_site` entries so
        // identical per-orbit cut states never expand the Cartesian product.
        type CutSig = Vec<(
            (String, i128),
            (String, i128),
            (String, i128),
            (String, i128),
        )>;
        let cut_sig = |fs: &[Footprint]| -> CutSig {
            let mut key: CutSig = fs
                .iter()
                .map(|f| {
                    (
                        (f.x0.variable.clone(), f.x0.offset),
                        (f.y0.variable.clone(), f.y0.offset),
                        (f.x1.variable.clone(), f.x1.offset),
                        (f.y1.variable.clone(), f.y1.offset),
                    )
                })
                .collect();
            key.sort();
            key
        };
        let mut live_by_orbit: Ordered<usize, Vec<usize>> = Ordered::new();
        for &n in live {
            live_by_orbit.setdefault(locals[n].orbit, Vec::new).push(n);
        }
        type AlwaysOverride = (CutSig, Vec<Footprint>, Vec<usize>);
        let mut always_base_override: HashMap<String, AlwaysOverride> = HashMap::new();
        let mut conflicted_base_override: HashSet<String> = HashSet::new();
        for (&orb, orb_alts) in live_by_orbit.iter() {
            let first = &locals[orb_alts[0]];
            for (name, fs) in first.changed_base_cuts.iter() {
                if !base_by_via.contains_key(name.as_str())
                    || conflicted_base_override.contains(name.as_str())
                {
                    continue;
                }
                let on_layer: Vec<Footprint> =
                    fs.iter().filter(|f| f.layer == layer).cloned().collect();
                if on_layer.is_empty() {
                    continue;
                }
                let sig = cut_sig(&on_layer);
                let all_match = orb_alts[1..].iter().all(|&m| {
                    locals[m]
                        .changed_base_cuts
                        .get(name.as_str())
                        .is_some_and(|other| {
                            let other_on: Vec<Footprint> =
                                other.iter().filter(|f| f.layer == layer).cloned().collect();
                            !other_on.is_empty() && cut_sig(&other_on) == sig
                        })
                });
                if !all_match {
                    continue;
                }
                if let Some((prev_sig, _, prev_orbs)) = always_base_override.get_mut(name.as_str())
                {
                    if prev_sig != &sig {
                        conflicted_base_override.insert(name.clone());
                    } else if !prev_orbs.contains(&orb) {
                        prev_orbs.push(orb);
                    }
                } else {
                    always_base_override.insert(name.clone(), (sig, on_layer, vec![orb]));
                }
            }
        }
        for name in &conflicted_base_override {
            always_base_override.remove(name.as_str());
        }
        let mut base_boxes_req: Vec<(Footprint, bool)> = Vec::new();
        let mut base_grown_req: Vec<(Footprint, bool)> = Vec::new();
        let mut base_meta: Vec<(String, Vec<Footprint>, Vec<usize>)> = Vec::new();
        for (name, orig_fs) in base_by_via.iter() {
            let (fs, always_orbits) =
                if let Some((_, ov_fs, orbs)) = always_base_override.get(name.as_str()) {
                    (ov_fs.clone(), orbs.clone())
                } else {
                    (orig_fs.clone(), Vec::new())
                };
            let grow = if fs.len() == 1 { single_grow } else { 0 };
            base_boxes_req.push((cuts_bbox(&fs, 0), false));
            base_grown_req.push((cuts_bbox(&fs, grow), false));
            base_meta.push((name.clone(), fs, always_orbits));
        }
        let drawn = array_rule::drawn_groups(tech, &layer, base_before)?;
        for g in &drawn {
            base_boxes_req.push((cuts_bbox(&g.footprints, 0), false));
            base_grown_req.push((cuts_bbox(&g.footprints, 0), false));
        }
        let base_bb = precompute_boxes(uncond_probe, &base_boxes_req)?;
        let base_gb = precompute_boxes(uncond_probe, &base_grown_req)?;
        for (idx, (name, fs, always_orbits)) in base_meta.into_iter().enumerate() {
            let always_site = !always_orbits.is_empty();
            let bbox = base_boxes_req[idx].0.clone();
            let grown_bbox = base_grown_req[idx].0.clone();
            let mut bbox_bounds = base_bb[idx];
            let mut grown_bounds = base_gb[idx];
            let mut x_rel = Vec::new();
            let mut y_rel = Vec::new();
            // For a collapsed `always_site` via, preserve bounds that hold in
            // every live alternative of each overriding orbit (hull across an
            // orbit's alternatives, intersected across orbits and `uncond_probe`).
            for &orb in &always_orbits {
                let orb_alts = live_by_orbit.get(&orb).expect("live orbit");
                let mut orb_bb: Option<Boxed> = None;
                let mut orb_gb: Option<Boxed> = None;
                let mut orb_x_rel: Option<Vec<AnchorRel>> = None;
                let mut orb_y_rel: Option<Vec<AnchorRel>> = None;
                let bb_req = [(bbox.clone(), false)];
                let gb_req = [(grown_bbox.clone(), false)];
                for &a in orb_alts {
                    let probe = &mut probes[probe_of[&a]];
                    let a_bb = precompute_boxes(probe, &bb_req)?[0];
                    let a_gb = precompute_boxes(probe, &gb_req)?[0];
                    let a_xr = anchor_rel(probe, &x_anchors, &grown_bbox.x0, &grown_bbox.x1)?;
                    let a_yr = anchor_rel(probe, &y_anchors, &grown_bbox.y0, &grown_bbox.y1)?;
                    orb_bb = Some(match orb_bb {
                        None => a_bb,
                        Some(acc) => hull_boxed(&acc, &a_bb),
                    });
                    orb_gb = Some(match orb_gb {
                        None => a_gb,
                        Some(acc) => hull_boxed(&acc, &a_gb),
                    });
                    orb_x_rel = Some(match orb_x_rel {
                        None => a_xr,
                        Some(acc) => hull_anchor_rel(&acc, &a_xr),
                    });
                    orb_y_rel = Some(match orb_y_rel {
                        None => a_yr,
                        Some(acc) => hull_anchor_rel(&acc, &a_yr),
                    });
                }
                if let Some(obb) = orb_bb {
                    bbox_bounds = intersect_boxed(&bbox_bounds, &obb);
                }
                if let Some(ogb) = orb_gb {
                    grown_bounds = intersect_boxed(&grown_bounds, &ogb);
                }
                if let Some(oxr) = orb_x_rel {
                    intersect_anchor_rel(&mut x_rel, &oxr);
                }
                if let Some(oyr) = orb_y_rel {
                    intersect_anchor_rel(&mut y_rel, &oyr);
                }
            }
            let fixed_tight = array_rule::tight(&fs, array_space);
            let can_be_tight = fixed_tight
                || (fs.len() == 1 && choice_can_two.contains(&(name.clone(), layer.clone())));
            vias.push(ClusterVia {
                name,
                owner_alt: None,
                orbit: None,
                always_site,
                always_orbits,
                is_before: false,
                before_holders: BTreeSet::new(),
                before_crowded: false,
                cut_count: fs.len() as i128,
                is_block: array_rule::is_block(&fs),
                is_array: array_rule::is_array_on(tech, &layer, &fs),
                fixed_tight,
                can_be_tight,
                bbox,
                grown_bbox,
                bbox_bounds,
                grown_bounds,
                x_rel,
                y_rel,
            });
        }
        let drawn_offset = vias.len();
        for (k, g) in drawn.into_iter().enumerate() {
            let idx = drawn_offset + k;
            let is_block = array_rule::is_block(&g.footprints);
            vias.push(ClusterVia {
                name: format!("$before:{k}"),
                owner_alt: None,
                orbit: None,
                always_site: false,
                always_orbits: Vec::new(),
                is_before: true,
                before_holders: g.holders,
                before_crowded: g.crowded,
                cut_count: g.footprints.len() as i128,
                is_block,
                is_array: g.is_array,
                fixed_tight: g.crowded,
                can_be_tight: g.crowded,
                bbox: base_boxes_req[idx].0.clone(),
                grown_bbox: base_grown_req[idx].0.clone(),
                bbox_bounds: base_bb[idx],
                grown_bounds: base_gb[idx],
                x_rel: Vec::new(),
                y_rel: Vec::new(),
            });
        }

        // Private routed vias (and base vias whose cuts changed in `l`) per
        // live alternative on `layer`.
        for &n in live {
            let l = &locals[n];
            let mut by_via: Ordered<String, Vec<Footprint>> = Ordered::new();
            for f in &l.footprints {
                if f.layer == layer && l.private.contains(&f.owner) {
                    by_via.setdefault(f.owner.clone(), Vec::new).push(f.clone());
                }
            }
            for (name, fs) in l.changed_base_cuts.iter() {
                let on_layer: Vec<Footprint> =
                    fs.iter().filter(|f| f.layer == layer).cloned().collect();
                if on_layer.is_empty() {
                    continue;
                }
                if let Some((always_sig, _, _)) = always_base_override.get(name.as_str())
                    && &cut_sig(&on_layer) == always_sig
                {
                    continue;
                }
                by_via.insert(name.clone(), on_layer);
            }
            if by_via.is_empty() {
                continue;
            }
            let mut req_bb: Vec<(Footprint, bool)> = Vec::new();
            let mut req_gb: Vec<(Footprint, bool)> = Vec::new();
            let mut meta: Vec<(String, Vec<Footprint>)> = Vec::new();
            for (name, fs) in by_via.iter() {
                let grow = if fs.len() == 1 { single_grow } else { 0 };
                req_bb.push((cuts_bbox(fs, 0), false));
                req_gb.push((cuts_bbox(fs, grow), false));
                meta.push((name.clone(), fs.clone()));
            }
            let probe = &mut probes[probe_of[&n]];
            let bb = precompute_boxes(probe, &req_bb)?;
            let gb = precompute_boxes(probe, &req_gb)?;
            for (idx, (name, fs)) in meta.into_iter().enumerate() {
                let fixed_tight = array_rule::tight(&fs, array_space);
                let can_be_tight = fixed_tight
                    || (fs.len() == 1 && choice_can_two.contains(&(name.clone(), layer.clone())));
                let grown = &req_gb[idx].0;
                let x_rel = anchor_rel(probe, &x_anchors, &grown.x0, &grown.x1)?;
                let y_rel = anchor_rel(probe, &y_anchors, &grown.y0, &grown.y1)?;
                vias.push(ClusterVia {
                    name,
                    owner_alt: Some(n),
                    orbit: Some(l.orbit),
                    always_site: false,
                    always_orbits: Vec::new(),
                    is_before: false,
                    before_holders: BTreeSet::new(),
                    before_crowded: false,
                    cut_count: fs.len() as i128,
                    is_block: array_rule::is_block(&fs),
                    is_array: array_rule::is_array_on(tech, &layer, &fs),
                    fixed_tight,
                    can_be_tight,
                    bbox: req_bb[idx].0.clone(),
                    grown_bbox: grown.clone(),
                    bbox_bounds: bb[idx],
                    grown_bounds: gb[idx],
                    x_rel,
                    y_rel,
                });
            }
        }

        let in_base_clusters = |va: &ClusterVia, vb: &ClusterVia| -> bool {
            if va.is_before || vb.is_before {
                let (before_v, routed_v) = if va.is_before { (va, vb) } else { (vb, va) };
                base_clusters
                    .before
                    .get(&(routed_v.name.clone(), layer.clone()))
                    .is_some_and(|b| before_v.before_holders.is_subset(&b.holders))
            } else {
                base_clusters.pairs.contains(&(
                    layer.clone(),
                    BTreeSet::from([va.name.clone(), vb.name.clone()]),
                ))
            }
        };
        let mut vias_within = |i: usize, j: usize, dist: i128| -> Result<bool, Error> {
            let (va, vb) = (&vias[i], &vias[j]);
            if !via_compatible(va, vb) || !boxes_near(&va.grown_bounds, &vb.grown_bounds, dist) {
                return Ok(false);
            }
            match (va.owner_alt, vb.owner_alt) {
                (None, None) => {
                    if separated_by_diffs(uncond_probe, &va.grown_bbox, &vb.grown_bbox, dist)? {
                        return Ok(false);
                    }
                    if va.always_site || vb.always_site {
                        if anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                            || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)
                        {
                            return Ok(false);
                        }
                        let check_orbs: Vec<usize> = match (va.always_site, vb.always_site) {
                            (true, true) => va
                                .always_orbits
                                .iter()
                                .copied()
                                .filter(|o| vb.always_orbits.contains(o))
                                .collect(),
                            (true, false) => va.always_orbits.clone(),
                            (false, true) => vb.always_orbits.clone(),
                            (false, false) => Vec::new(),
                        };
                        for orb in check_orbs {
                            let mut all_sep = true;
                            for &a in live_by_orbit.get(&orb).expect("live orbit") {
                                if !separated_by_diffs(
                                    &mut probes[probe_of[&a]],
                                    &va.grown_bbox,
                                    &vb.grown_bbox,
                                    dist,
                                )? {
                                    all_sep = false;
                                    break;
                                }
                            }
                            if all_sep {
                                return Ok(false);
                            }
                        }
                    }
                    Ok(true)
                }
                (Some(a), Some(b)) if a == b => Ok(!separated_by_diffs(
                    &mut probes[probe_of[&a]],
                    &va.grown_bbox,
                    &vb.grown_bbox,
                    dist,
                )?),
                (None, Some(a)) | (Some(a), None) => {
                    if separated_by_diffs(
                        &mut probes[probe_of[&a]],
                        &va.grown_bbox,
                        &vb.grown_bbox,
                        dist,
                    )? {
                        return Ok(false);
                    }
                    Ok(!(anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                        || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)))
                }
                (Some(_), Some(_)) => {
                    Ok(!(anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                        || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)))
                }
            }
        };

        // Per pair `(i, j)`: `(always_new, witnesses)` where `always_new` is
        // true when an unconditional cluster involving at least one
        // `always_site` via triggers `(i, j)` (not already held by `D_uncond`).
        type PairWitnesses = Ordered<(usize, usize), (bool, Vec<BTreeSet<usize>>)>;
        let mut witnesses: PairWitnesses = Ordered::new();
        let record_witness = |witnesses: &mut PairWitnesses,
                              a: usize,
                              b: usize,
                              w: BTreeSet<usize>,
                              uses_always_site: bool| {
            let key = if a < b { (a, b) } else { (b, a) };
            let entry = witnesses.setdefault(key, || (false, Vec::new()));
            if entry.0 {
                return;
            }
            if w.is_empty() {
                if uses_always_site {
                    entry.0 = true;
                    entry.1.clear();
                    return;
                }
                // An empty witness whose pair is NOT in `D_uncond`'s
                // `base_clusters` (and involves no `always_site` via) is
                // unenforced in base lowering; never record it, lest
                // `∅ ⊆ W` subsume real non-empty bridge witnesses before
                // projection discards empty witnesses.
                if !in_base_clusters(&vias[key.0], &vias[key.1]) {
                    return;
                }
            }
            let list = &mut entry.1;
            if list.iter().any(|existing| existing.is_subset(&w)) {
                return;
            }
            list.retain(|existing| !w.is_subset(existing));
            list.push(w);
        };
        // Rule 1: `array` vs any compatible routed via within `past`.
        // Triggers iff both endpoints are active.
        for i in 0..vias.len() {
            if !vias[i].is_array {
                continue;
            }
            for j in 0..vias.len() {
                if i == j || (vias[i].is_before && vias[j].is_before) {
                    continue;
                }
                let uses_always = vias[i].always_site || vias[j].always_site;
                if vias[i].owner_alt.is_none()
                    && vias[j].owner_alt.is_none()
                    && !uses_always
                    && !in_base_clusters(&vias[i], &vias[j])
                {
                    continue;
                }
                if vias_within(i, j, past)? {
                    let mut w = BTreeSet::new();
                    if let Some(a) = vias[i].owner_alt {
                        w.insert(a);
                    }
                    if let Some(b) = vias[j].owner_alt {
                        w.insert(b);
                    }
                    record_witness(&mut witnesses, i, j, w, uses_always);
                }
            }
        }
        // Rule 2: exact co-active connected components of `blocks`
        // (`array_rule::is_block`), including non-block single-cut bridges
        // between distinct direct block components and completing non-bridge
        // neighbors (mirroring `array_rule::arrays_near`). Using the exact
        // same active-block BFS predicate as `project`: edge `(u, v)` triggers
        // under assignment `A` iff some recorded minimal witness `W` satisfies
        // `W ⊆ A`.
        let blocks: Vec<usize> = (0..vias.len()).filter(|&i| vias[i].is_block).collect();
        let non_blocks: Vec<usize> = (0..vias.len()).filter(|&i| !vias[i].is_block).collect();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (bi, &vi) in blocks.iter().enumerate() {
            for (bj, &vj) in blocks.iter().enumerate().skip(bi + 1) {
                if vias_within(vi, vj, past)? {
                    adj[bi].push(bj);
                    adj[bj].push(bi);
                }
            }
        }
        let mut nb_adj: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (bi, &vi) in blocks.iter().enumerate() {
            for &u in &non_blocks {
                if vias_within(vi, u, past)? {
                    nb_adj[bi].push(u);
                }
            }
        }
        let mut bridge_adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); blocks.len()];
        for &u in &non_blocks {
            let hits: Vec<usize> = (0..blocks.len())
                .filter(|&bi| nb_adj[bi].contains(&u))
                .collect();
            if hits.len() < 2 {
                continue;
            }
            let ub = &vias[u].grown_bbox;
            let u_span = (ub.x1.offset - ub.x0.offset).max(ub.y1.offset - ub.y0.offset);
            let bridge_space =
                2 * i128::from(cut.array_reach_nm) + u_span + i128::from(tech.grid());
            for (hi, &bi) in hits.iter().enumerate() {
                let vi = blocks[bi];
                for &bj in &hits[hi + 1..] {
                    let vj = blocks[bj];
                    if vias[vi].name == vias[vj].name {
                        continue;
                    }
                    if vias_within(vi, vj, bridge_space)? {
                        bridge_adj[bi].push((bj, u));
                        bridge_adj[bj].push((bi, u));
                    }
                }
            }
        }
        let mut comp_of: Vec<Option<usize>> = vec![None; blocks.len()];
        let mut comps: Vec<Vec<usize>> = Vec::new();
        for start in 0..blocks.len() {
            if comp_of[start].is_some() {
                continue;
            }
            let cid = comps.len();
            let mut stack = vec![start];
            comp_of[start] = Some(cid);
            let mut members = Vec::new();
            while let Some(u) = stack.pop() {
                members.push(u);
                for &w in &adj[u] {
                    if comp_of[w].is_none() {
                        comp_of[w] = Some(cid);
                        stack.push(w);
                    }
                }
                for &(w, _) in &bridge_adj[u] {
                    if comp_of[w].is_none() {
                        comp_of[w] = Some(cid);
                        stack.push(w);
                    }
                }
            }
            comps.push(members);
        }
        let threshold = array_cuts * array_cuts;
        let nb_cap = |u: usize| -> i128 {
            if vias[u].is_before {
                vias[u].cut_count
            } else {
                2
            }
        };
        for members in &comps {
            let mut by_orbit: Ordered<usize, BTreeSet<usize>> = Ordered::new();
            for &bi in members {
                if let (Some(orb), Some(alt)) = (vias[blocks[bi]].orbit, vias[blocks[bi]].owner_alt)
                {
                    by_orbit.setdefault(orb, BTreeSet::new).insert(alt);
                }
                for &(_, br) in &bridge_adj[bi] {
                    if let (Some(orb), Some(alt)) = (vias[br].orbit, vias[br].owner_alt) {
                        by_orbit.setdefault(orb, BTreeSet::new).insert(alt);
                    }
                }
            }
            let mut orbit_opts: Vec<Vec<Option<usize>>> = Vec::with_capacity(by_orbit.len());
            for (orb, alts) in by_orbit.iter() {
                let mut opts: Vec<Option<usize>> = Vec::new();
                if live
                    .iter()
                    .any(|&n| locals[n].orbit == *orb && !alts.contains(&n))
                {
                    opts.push(None);
                }
                for &a in alts {
                    opts.push(Some(a));
                }
                orbit_opts.push(opts);
            }
            let state_count: usize = orbit_opts
                .iter()
                .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
                .unwrap_or(usize::MAX);
            if state_count > 512 {
                return Err(Error::Layout(format!(
                    "{layer}: too many interacting site cut-array orbits ({}) in one reach group",
                    by_orbit.len()
                )));
            }
            let mut states: Vec<Vec<Option<usize>>> = vec![Vec::new()];
            for opts in &orbit_opts {
                let mut next = Vec::with_capacity(states.len() * opts.len());
                for prev in &states {
                    for &opt in opts {
                        let mut row = prev.clone();
                        row.push(opt);
                        next.push(row);
                    }
                }
                states = next;
            }
            let member_set: HashSet<usize> = members.iter().copied().collect();
            for state in &states {
                let active_alts: BTreeSet<usize> = state.iter().flatten().copied().collect();
                let overridden_names: HashSet<&str> = vias
                    .iter()
                    .filter(|v| v.owner_alt.is_some_and(|a| active_alts.contains(&a)))
                    .map(|v| v.name.as_str())
                    .collect();
                let is_via_active = |idx: usize| {
                    let v = &vias[idx];
                    match v.owner_alt {
                        Some(a) => active_alts.contains(&a),
                        None => v.is_before || !overridden_names.contains(v.name.as_str()),
                    }
                };
                // First find direct block components (over `adj` alone),
                // matching `parent` in `array_rule::arrays_near`, so a
                // non-block touching two already-adjacent blocks stays a
                // non-bridge neighbor rather than a bridge.
                let mut direct_comp: HashMap<usize, usize> = HashMap::new();
                let mut next_dc = 0usize;
                for &start in members {
                    if !is_via_active(blocks[start]) || direct_comp.contains_key(&start) {
                        continue;
                    }
                    let cid = next_dc;
                    next_dc += 1;
                    let mut stack = vec![start];
                    direct_comp.insert(start, cid);
                    while let Some(u) = stack.pop() {
                        for &nb in &adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && !direct_comp.contains_key(&nb)
                            {
                                direct_comp.insert(nb, cid);
                                stack.push(nb);
                            }
                        }
                    }
                }
                // Then merge distinct direct block components across active
                // single-non-block bridges (`bridge_adj`).
                let mut seen: HashSet<usize> = HashSet::new();
                for &start in members {
                    if !is_via_active(blocks[start]) || !seen.insert(start) {
                        continue;
                    }
                    let mut stack = vec![start];
                    let mut ac = Vec::new();
                    let mut ac_bridges: BTreeSet<usize> = BTreeSet::new();
                    let mut ac_bridge_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
                    // Deduplicate by via name so a base via changed by two
                    // co-active orbits (present in both orbits'
                    // `changed_base_cuts`) is never counted twice.
                    let mut block_cuts_by_name: HashMap<&str, i128> = HashMap::new();
                    let mut bridge_caps_by_name: HashMap<&str, i128> = HashMap::new();
                    while let Some(u) = stack.pop() {
                        ac.push(u);
                        let vu = &vias[blocks[u]];
                        let entry = block_cuts_by_name.entry(vu.name.as_str()).or_insert(0);
                        *entry = (*entry).max(vu.cut_count);
                        for &nb in &adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && seen.insert(nb)
                            {
                                stack.push(nb);
                            }
                        }
                        for &(nb, br) in &bridge_adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && is_via_active(br)
                                && direct_comp.get(&u) != direct_comp.get(&nb)
                                && via_compatible(&vias[blocks[u]], &vias[br])
                                && via_compatible(&vias[blocks[nb]], &vias[br])
                            {
                                ac_bridges.insert(br);
                                ac_bridge_edges.insert((blocks[u], br));
                                ac_bridge_edges.insert((blocks[nb], br));
                                let vbr = &vias[br];
                                let entry =
                                    bridge_caps_by_name.entry(vbr.name.as_str()).or_insert(0);
                                *entry = (*entry).max(nb_cap(br));
                                if seen.insert(nb) {
                                    stack.push(nb);
                                }
                            }
                        }
                    }
                    let num_direct_comps = ac
                        .iter()
                        .filter_map(|bi| direct_comp.get(bi))
                        .collect::<HashSet<_>>()
                        .len();
                    let block_sum: i128 = block_cuts_by_name.values().sum();
                    let bridge_cap: i128 = if num_direct_comps >= 2 {
                        let mut caps: Vec<i128> = bridge_caps_by_name
                            .iter()
                            .filter(|(name, _)| !block_cuts_by_name.contains_key(*name))
                            .map(|(_, &cap)| cap)
                            .collect();
                        caps.sort_unstable_by(|a, b| b.cmp(a));
                        caps.into_iter().take(num_direct_comps - 1).sum()
                    } else {
                        0
                    };
                    let cut_sum = block_sum + bridge_cap;
                    if cut_sum + 2 < threshold {
                        continue;
                    }
                    let mut w: BTreeSet<usize> = ac
                        .iter()
                        .filter_map(|&bi| vias[blocks[bi]].owner_alt)
                        .collect();
                    for &br in &ac_bridges {
                        if let Some(a) = vias[br].owner_alt {
                            w.insert(a);
                        }
                    }
                    let ac_has_always = ac.iter().any(|&bi| vias[blocks[bi]].always_site)
                        || ac_bridges.iter().any(|&br| vias[br].always_site);
                    let ac_set: HashSet<usize> = ac.iter().copied().collect();
                    let record_ac = |witnesses: &mut PairWitnesses,
                                     wit: &BTreeSet<usize>,
                                     uses_always: bool| {
                        for &bi in &ac {
                            for &bj in &adj[bi] {
                                if bi < bj && ac_set.contains(&bj) {
                                    let (vi, vj) = (blocks[bi], blocks[bj]);
                                    if vias[vi].name != vias[vj].name
                                        && !(vias[vi].is_before && vias[vj].is_before)
                                    {
                                        record_witness(witnesses, vi, vj, wit.clone(), uses_always);
                                    }
                                }
                            }
                        }
                        for &(vi, br) in &ac_bridge_edges {
                            if vias[vi].name != vias[br].name
                                && !(vias[vi].is_before && vias[br].is_before)
                            {
                                record_witness(witnesses, vi, br, wit.clone(), uses_always);
                            }
                        }
                    };
                    if cut_sum >= threshold {
                        record_ac(&mut witnesses, &w, ac_has_always);
                        continue;
                    }
                    // Near-completion on bridged block components (mirroring
                    // `array_rule::arrays_near`): when `ac` stands within 2
                    // cuts of `n * n` and compatible non-bridge neighbors
                    // supply the remaining cuts, record `ac`'s pairs and its
                    // edges to those neighbors.
                    let mut near_u: Ordered<usize, Vec<usize>> = Ordered::new();
                    for &bi in &ac {
                        let vi = blocks[bi];
                        for &u in &nb_adj[bi] {
                            if ac_bridges.contains(&u) {
                                continue;
                            }
                            let vu = &vias[u];
                            if block_cuts_by_name.contains_key(vu.name.as_str())
                                || bridge_caps_by_name.contains_key(vu.name.as_str())
                            {
                                continue;
                            }
                            let ok = match (vu.orbit, vu.owner_alt) {
                                (Some(ou), Some(au)) => {
                                    !by_orbit.contains_key(&ou) || active_alts.contains(&au)
                                }
                                _ => vu.is_before || !overridden_names.contains(vu.name.as_str()),
                            };
                            if ok && via_compatible(&vias[vi], vu) {
                                near_u.setdefault(u, Vec::new).push(vi);
                            }
                        }
                    }
                    let mut in_state_u: Vec<usize> = Vec::new();
                    let mut in_state_cap_by_name: HashMap<&str, i128> = HashMap::new();
                    let mut extra_by_orbit: Ordered<usize, Vec<usize>> = Ordered::new();
                    for (&u, hits) in near_u.iter() {
                        let vu = &vias[u];
                        let cap = nb_cap(u);
                        if cut_sum + cap >= threshold {
                            let mut w_u = w.clone();
                            if let Some(au) = vu.owner_alt {
                                w_u.insert(au);
                            }
                            let uses_always = ac_has_always || vu.always_site;
                            record_ac(&mut witnesses, &w_u, uses_always);
                            for &vi in hits {
                                if !(vias[vi].is_before && vu.is_before) {
                                    record_witness(&mut witnesses, vi, u, w_u.clone(), uses_always);
                                }
                            }
                        }
                        match (vu.orbit, vu.owner_alt) {
                            (Some(ou), Some(au)) if !active_alts.contains(&au) => {
                                extra_by_orbit.setdefault(ou, Vec::new).push(u);
                            }
                            _ => {
                                in_state_u.push(u);
                                let e = in_state_cap_by_name.entry(vu.name.as_str()).or_insert(0);
                                *e = (*e).max(cap);
                            }
                        }
                    }
                    let in_state_cap: i128 = in_state_cap_by_name.values().sum();
                    let in_state_has_always =
                        ac_has_always || in_state_u.iter().any(|&u| vias[u].always_site);
                    if cut_sum + in_state_cap >= threshold {
                        record_ac(&mut witnesses, &w, in_state_has_always);
                        for &u in &in_state_u {
                            if let Some(hits) = near_u.get(&u) {
                                for &vi in hits {
                                    if !(vias[vi].is_before && vias[u].is_before) {
                                        record_witness(
                                            &mut witnesses,
                                            vi,
                                            u,
                                            w.clone(),
                                            in_state_has_always,
                                        );
                                    }
                                }
                            }
                        }
                    } else if !extra_by_orbit.is_empty() {
                        // Pick at most one extra-orbit alternative per orbit
                        // when combining with `in_state_u` reaches `threshold`.
                        let extra_lists: Vec<Vec<Option<usize>>> = extra_by_orbit
                            .iter()
                            .map(|(_, us)| {
                                let mut opts = vec![None];
                                opts.extend(us.iter().copied().map(Some));
                                opts
                            })
                            .collect();
                        let extra_count: usize = extra_lists
                            .iter()
                            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
                            .unwrap_or(usize::MAX);
                        if extra_count <= 64 {
                            let mut picks: Vec<Vec<Option<usize>>> = vec![Vec::new()];
                            for opts in &extra_lists {
                                let mut next = Vec::with_capacity(picks.len() * opts.len());
                                for prev in &picks {
                                    for &opt in opts {
                                        let mut row = prev.clone();
                                        row.push(opt);
                                        next.push(row);
                                    }
                                }
                                picks = next;
                            }
                            for pick in picks {
                                let chosen_u: Vec<usize> = pick.into_iter().flatten().collect();
                                if chosen_u.is_empty() {
                                    continue;
                                }
                                let mut cap_map = in_state_cap_by_name.clone();
                                for &u in &chosen_u {
                                    let e = cap_map.entry(vias[u].name.as_str()).or_insert(0);
                                    *e = (*e).max(nb_cap(u));
                                }
                                if cut_sum + cap_map.values().sum::<i128>() >= threshold {
                                    let mut w_ext = w.clone();
                                    for &u in &chosen_u {
                                        if let Some(au) = vias[u].owner_alt {
                                            w_ext.insert(au);
                                        }
                                    }
                                    let uses_always = in_state_has_always
                                        || chosen_u.iter().any(|&u| vias[u].always_site);
                                    record_ac(&mut witnesses, &w_ext, uses_always);
                                    for &u in in_state_u.iter().chain(chosen_u.iter()) {
                                        if let Some(hits) = near_u.get(&u) {
                                            for &vi in hits {
                                                if !(vias[vi].is_before && vias[u].is_before) {
                                                    record_witness(
                                                        &mut witnesses,
                                                        vi,
                                                        u,
                                                        w_ext.clone(),
                                                        uses_always,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut held_vias: HashSet<String> = HashSet::new();
        let mut projected_witnesses: Vec<(usize, usize, Vec<BTreeSet<usize>>)> = Vec::new();
        for (&(i, j), (always_enforced, wlist)) in witnesses.iter() {
            let (va, vb) = (&vias[i], &vias[j]);
            let req_gap =
                if va.can_be_tight || vb.can_be_tight || va.before_crowded || vb.before_crowded {
                    past
                } else {
                    i128::from(array_space)
                };
            if *always_enforced {
                let already = !va.always_site && !vb.always_site && in_base_clusters(va, vb);
                if !already {
                    let pair_names = vec![va.name.clone(), vb.name.clone()];
                    separate_bbox_guarded(
                        constraints,
                        &va.bbox,
                        &va.bbox_bounds,
                        &vb.bbox,
                        &vb.bbox_bounds,
                        req_gap,
                        None,
                        &[],
                        &pair_names,
                        out,
                    )?;
                }
                projected_witnesses.push((i, j, vec![BTreeSet::new()]));
                continue;
            }
            let mut non_empty: Vec<BTreeSet<usize>> = Vec::new();
            for w in wlist {
                if w.is_empty() {
                    // Unconditional base/before pair: already held by `D_uncond`.
                    continue;
                }
                non_empty.push(w.clone());
                // Check if already enforced in `D_uncond` or in a single local's
                // own clusters (so we never duplicate an existing array order).
                let already = match (va.owner_alt, vb.owner_alt) {
                    (None, None) => !va.always_site && !vb.always_site && in_base_clusters(va, vb),
                    (None, Some(a1)) | (Some(a1), None) => {
                        let (base_v, priv_v) = if va.owner_alt.is_none() {
                            (va, vb)
                        } else {
                            (vb, va)
                        };
                        if base_v.is_before {
                            locals[a1]
                                .clusters
                                .before
                                .get(&(priv_v.name.clone(), layer.clone()))
                                .is_some_and(|b| base_v.before_holders.is_subset(&b.holders))
                        } else {
                            !base_v.always_site
                                && locals[a1].clusters.pairs.contains(&(
                                    layer.clone(),
                                    BTreeSet::from([base_v.name.clone(), priv_v.name.clone()]),
                                ))
                        }
                    }
                    (Some(a1), Some(a2)) if a1 == a2 => locals[a1].clusters.pairs.contains(&(
                        layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    )),
                    _ => false,
                };
                if already {
                    continue;
                }
                // When a distinct-orbit pair triggers under exactly its two
                // endpoint alternatives, `cross_held` enforces the `b_both`
                // array spacing directly via `result.held.pairs`.
                if let (Some(a1), Some(a2)) = (va.owner_alt, vb.owner_alt)
                    && locals[a1].orbit != locals[a2].orbit
                    && w.len() == 2
                    && w.contains(&a1)
                    && w.contains(&a2)
                {
                    result.held.pairs.insert((
                        layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    ));
                    held_vias.insert(va.name.clone());
                    held_vias.insert(vb.name.clone());
                    continue;
                }
                let w_alts: Vec<usize> = w.iter().copied().collect();
                let w_guards: Vec<String> =
                    w_alts.iter().map(|&a| locals[a].guard.clone()).collect();
                let w_names: Vec<String> = w_alts
                    .iter()
                    .map(|&a| locals[a].choice[0].0.clone())
                    .collect();
                let trigger = match w_alts.as_slice() {
                    [a] => locals[*a].guard.clone(),
                    [a, b] => both(
                        constraints,
                        &mut out.boths,
                        &locals[*a].guard,
                        &locals[*b].guard,
                        &w_names,
                    )?,
                    _ => {
                        if let Some(existing) = and_cache.get(&w_alts) {
                            existing.clone()
                        } else {
                            let z = format!("{OWN}arr_and.{and_id}");
                            and_id += 1;
                            for g in &w_guards {
                                constraints.add_row(row(
                                    vec![(g.clone(), 1), (z.clone(), -1)],
                                    0,
                                    None,
                                    "array cluster conjunction upper bound",
                                    &w_names,
                                    "",
                                    "",
                                )?);
                            }
                            let mut lower_terms: Vec<(String, i128)> =
                                Vec::with_capacity(w_guards.len() + 1);
                            lower_terms.push((z.clone(), 1));
                            for g in &w_guards {
                                lower_terms.push((g.clone(), -1));
                            }
                            let k = i128::try_from(w_guards.len()).expect("a count");
                            constraints.add_row(row(
                                lower_terms,
                                1 - k,
                                None,
                                "array cluster conjunction lower bound",
                                &w_names,
                                "",
                                "",
                            )?);
                            and_cache.insert(w_alts, z.clone());
                            z
                        }
                    }
                };
                separate_bbox_guarded(
                    constraints,
                    &va.bbox,
                    &va.bbox_bounds,
                    &vb.bbox,
                    &vb.bbox_bounds,
                    req_gap,
                    Some(&trigger),
                    &w_guards,
                    &w_names,
                    out,
                )?;
            }
            if !non_empty.is_empty() {
                projected_witnesses.push((i, j, non_empty));
            }
        }
        if !held_vias.is_empty() {
            result.held.gaps.insert(layer.clone(), (array_space, past));
            for v in &vias {
                if !v.is_before && v.can_be_tight && held_vias.contains(&v.name) {
                    result.held.tight.insert((v.name.clone(), layer.clone()));
                }
            }
        }

        result.layers.push(LayerClusters {
            layer,
            array_space,
            past,
            vias,
            witnesses: projected_witnesses,
        });
    }
    Ok(result)
}

impl CrossClusters {
    /// Project only the winning active alternatives' array clusters into `out`
    /// so `decided.clusters` matches the materialized plain graph.
    pub(crate) fn project(&self, active_set: &HashSet<usize>, out: &mut Clusters) {
        for lc in &self.layers {
            let active_pairs: Vec<(usize, usize)> = lc
                .witnesses
                .iter()
                .filter_map(|(i, j, wlist)| {
                    wlist
                        .iter()
                        .any(|w| w.iter().all(|a| active_set.contains(a)))
                        .then_some((*i, *j))
                })
                .collect();
            if active_pairs.is_empty() {
                continue;
            }
            out.gaps.insert(lc.layer.clone(), (lc.array_space, lc.past));
            for v in &lc.vias {
                if !v.is_before
                    && v.fixed_tight
                    && v.owner_alt.is_none_or(|a| active_set.contains(&a))
                {
                    out.tight.insert((v.name.clone(), lc.layer.clone()));
                }
            }
            for (i, j) in active_pairs {
                let (va, vb) = (&lc.vias[i], &lc.vias[j]);
                if va.is_before || vb.is_before {
                    let (before_v, routed_v) = if va.is_before { (va, vb) } else { (vb, va) };
                    let key = (routed_v.name.clone(), lc.layer.clone());
                    let had = out.before.get(&key).cloned().unwrap_or_default();
                    let mut holders = had.holders;
                    holders.extend(before_v.before_holders.iter().cloned());
                    out.before.insert(
                        key,
                        Before {
                            holders,
                            crowded: had.crowded || before_v.before_crowded,
                        },
                    );
                } else {
                    out.pairs.insert((
                        lc.layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "site_orders_tests.rs"]
mod tests;
