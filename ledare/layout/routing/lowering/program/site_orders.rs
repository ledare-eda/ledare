// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders that the sites' alternatives' shapes take in the one solve
//! (proposals/lowering_construction_choices.md, §2, "Exact gating and sound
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

use std::collections::{BTreeSet, HashMap};

use buffa::EnumValue;
use constraints::{Constraints, row};
use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Pair, SpatialOrder};
use metric::Solver;
use open_orders::Offered;
use placing::{Expr, Footprint, PieceWidths, Wide};
use reading::{Read, RowsHeld};
use results::Clusters;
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
    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    let slack = least.map(|least| units - exact::floor_div_wide(least, grid));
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
/// binary, its site, its shapes and rooms with their precomputed bounds
/// (`boxes`), its arrays' selection and its pieces' widths.
pub struct Side<'a> {
    pub guard: &'a str,
    pub site: &'a str,
    pub shapes: Vec<(&'a Footprint, bool)>,
    pub boxes: &'a [Boxed],
    pub clusters: &'a Clusters,
    pub widths: &'a PieceWidths,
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
    clusters: [&Clusters; 2],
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

/// The pairs of `first`'s and `second`'s shapes, two orbits' alternatives',
/// held apart where both are taken (`cross_held`): those that their own
/// bounds bring within the space that they keep, each by one of the four
/// relations that those bounds leave, one exactly where both binaries are
/// (`b_both`), each held by its binary as its enforcement literal, the two
/// ruled out together where none is left. Each relation taken is an order
/// of their objects on their layers.
pub fn cross_held<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    spacing: &Spacing<'_>,
    first: &Side<'_>,
    second: &Side<'_>,
    out: &mut Ordering,
) -> Result<(), Error> {
    let boxes_first = first.boxes;
    let boxes_second = second.boxes;
    let names = vec![first.site.to_string(), second.site.to_string()];
    for (i, &(a, a_room)) in first.shapes.iter().enumerate() {
        for (j, &(b, b_room)) in second.shapes.iter().enumerate() {
            let gap = gap_of(
                spacing,
                (a, a_room),
                (b, b_room),
                [first.clusters, second.clusters],
                [first.widths, second.widths],
            )?;
            if gap == 0 {
                continue;
            }
            let (ab, bb) = (&boxes_first[i], &boxes_second[j]);
            // a left of b, right of it, below it, above it: each `high -
            // low >= gap`, by the two edges' bounds.
            let sides: [(&Expr, Bounds, &Expr, Bounds, Direction, bool); 4] = [
                (&a.x1, ab[2], &b.x0, bb[0], Direction::LEFT_TO_RIGHT, true),
                (&b.x1, bb[2], &a.x0, ab[0], Direction::LEFT_TO_RIGHT, false),
                (&a.y1, ab[3], &b.y0, bb[1], Direction::BOTTOM_TO_TOP, true),
                (&b.y1, bb[3], &a.y0, ab[1], Direction::BOTTOM_TO_TOP, false),
            ];
            let mut open = Vec::new();
            let mut apart = false;
            for (low, (_, low_most), high, (high_least, _), direction, forward) in sides {
                if let (Some(h), Some(l)) = (high_least, low_most)
                    && h - l >= gap
                {
                    apart = true;
                    break;
                }
                open.push((low, high, direction, forward));
            }
            if apart {
                continue;
            }
            // Those that their bounds can't hold.
            let ab_most = |k: usize| ab[k].1;
            let bb_most = |k: usize| bb[k].1;
            let ab_least = |k: usize| ab[k].0;
            let bb_least = |k: usize| bb[k].0;
            let can = [
                bb_most(0)
                    .zip(ab_least(2))
                    .is_none_or(|(h, l)| h - l >= gap),
                ab_most(0)
                    .zip(bb_least(2))
                    .is_none_or(|(h, l)| h - l >= gap),
                bb_most(1)
                    .zip(ab_least(3))
                    .is_none_or(|(h, l)| h - l >= gap),
                ab_most(1)
                    .zip(bb_least(3))
                    .is_none_or(|(h, l)| h - l >= gap),
            ];
            let open: Vec<_> = open
                .into_iter()
                .zip(can)
                .filter(|(_, can)| *can)
                .map(|(o, _)| o)
                .collect();
            let what = format!("{} and {} on {}", a.object(), b.object(), a.layer);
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
            let layers = if a.layer == b.layer {
                vec![a.layer.clone()]
            } else {
                vec![a.layer.clone(), b.layer.clone()]
            };
            let n = out.made;
            out.made += 1;
            let mut one: Vec<(String, i128)> = Vec::new();
            for (k, (low, high, direction, forward)) in open.iter().enumerate() {
                let z = if open.len() == 1 {
                    guard.clone()
                } else {
                    format!("{OWN}order.{n}.{k}")
                };
                let d = Wide::new(
                    &low.variable,
                    &high.variable,
                    gap + low.offset - high.offset,
                    &format!("{what}, {gap} nm apart"),
                    &[a.object(), b.object()],
                );
                let (x, y, units) = constraints.unpinned(&d.before, &d.after, d.distance);
                let terms = diff_terms(&x, &y);
                constraints.add_row(
                    row(terms, units, None, &d.reason, &d.names, "", "")?
                        .with_enforcement(z.clone(), false),
                );
                let items = if *forward {
                    vec![a.object().to_string(), b.object().to_string()]
                } else {
                    vec![b.object().to_string(), a.object().to_string()]
                };
                let mut guards = vec![first.guard.to_string(), second.guard.to_string()];
                if open.len() > 1 {
                    guards.push(z.clone());
                    one.push((z, 1));
                }
                out.taken.push(Taken {
                    guards,
                    order: SpatialOrder {
                        direction: EnumValue::from(*direction),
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

    // 2. Cross-orbit `graph.orders` and `Stated::Ordered`.
    let mut all_orders: Vec<SpatialOrder> = sites.graph.orders.clone();
    for s in stated {
        if let Stated::Ordered(o) = s {
            all_orders.push(open_orders::spatial(o));
        }
    }
    for order in &all_orders {
        let Some(dir) = order.direction.as_known() else {
            continue;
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
                    let w1 = l1.widths.as_ref().expect("live widths");
                    let w2 = l2.widths.as_ref().expect("live widths");
                    let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                    let mut guard: Option<String> = None;
                    for (a, a_room) in shapes_by_local[&i1] {
                        if a.object() != n1
                            || (!order.layers.is_empty() && !order.layers.contains(&a.layer))
                        {
                            continue;
                        }
                        for (b, b_room) in shapes_by_local[&i2] {
                            if b.object() != n2
                                || (!order.layers.is_empty() && !order.layers.contains(&b.layer))
                            {
                                continue;
                            }
                            let gap = gap_of(
                                spacing,
                                (a, *a_room),
                                (b, *b_room),
                                [&l1.clusters, &l2.clusters],
                                [w1, w2],
                            )?;
                            if gap == 0 {
                                continue;
                            }
                            let (low, high) = match dir {
                                Direction::LEFT_TO_RIGHT => (&a.x1, &b.x0),
                                Direction::BOTTOM_TO_TOP => (&a.y1, &b.y0),
                                Direction::TOP_TO_BOTTOM => (&b.y1, &a.y0),
                                Direction::DIRECTION_UNSPECIFIED => continue,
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
                                    &format!("{} and {} ordered on {}", n1, n2, a.layer),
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
                            [&l1.clusters, &l2.clusters],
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
