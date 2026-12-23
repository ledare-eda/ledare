// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! CP-SAT solve of the combined site/cut model and projection of the winning
//! alternatives onto the materialized graph (`Projected`).

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use exact::Ordered;
use graph_rust_proto::ledare::routing::SpatialOrder;
use metric::Solver;
use placing::Footprint;
use reading::RowsHeld;
use results::{Clusters, Crossing, CutChoice, DecidedBounds, SideDecided, SideTaken};
use via_rows::CoupledGroup;

use super::choices::{AssembledChoices, filter_coupled_group};
use super::combinations::ComboOutcome;
use super::guards::{fault, set};
use super::locals::KeepOffState;
use super::reconcile::Reconciled;
use super::whole::Whole;
use super::{Context, State};
use crate::site_locals::{NearLocal, own_landings};
use crate::site_orders::{CrossClusters, Ordering};
use crate::{Decided, Discovery, Error, Orders};

/// What the decide pass of a graph of sites decided (`Projected`), of the
/// graph that its choice of alternatives makes.
pub struct Projected {
    pub site_choices: Ordered<String, String>,
    pub decided: Box<Decided>,
    pub choices: Vec<CutChoice>,
    pub coupled: Vec<CoupledGroup>,
    pub dropped_choices: BTreeSet<String>,
    pub dropped_targets: Ordered<String, BTreeSet<String>>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
}

fn clusters_with(clusters: &mut Clusters, more: &Clusters) {
    clusters.pairs.extend(more.pairs.iter().cloned());
    for (layer, gap) in more.gaps.iter() {
        clusters.gaps.setdefault(layer.clone(), || *gap);
    }
    clusters.tight.extend(more.tight.iter().cloned());
    for (key, before) in more.before.iter() {
        let had = clusters.before.setdefault(key.clone(), Default::default);
        had.holders.extend(before.holders.iter().cloned());
        had.crowded |= before.crowded;
    }
}

/// The one solve of a graph of sites (`solve`), as the decide pass's
/// (`crate::decide`), but that it always solves, as the sites' binaries are
/// open wherever nothing else is.
pub(super) fn solve<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    choices: &[CutChoice],
    decision: &via_rows::Decision,
    discovery: &Discovery,
    orders: &Orders,
    held_rows: &RowsHeld<'_>,
    crossed: &BTreeSet<Crossing>,
) -> Result<(Decided, HashMap<String, i128>), Error> {
    if let Some(placed) = crate::placed_in_solve(held_rows) {
        row_places::span_held(placed)?;
    }
    let mut levels: Vec<(String, Vec<(String, i64)>)> = decision
        .levels
        .iter()
        .map(|(name, terms)| {
            (
                name.clone(),
                terms.iter().map(|(n, k)| (n.clone(), *k)).collect(),
            )
        })
        .collect();
    levels.extend(discovery.in_solve.between.iter().cloned());
    let own = &discovery.in_solve.own;
    if !constraints.cell_box.is_empty() && own.iter().any(|v| v == "$floor") {
        constraints.add(
            "$box.bottom",
            "$floor",
            0,
            "the frames' floor within the cell's box",
            &[],
            "",
        )?;
    }
    let preference: Vec<(String, i64)> = decision
        .preference
        .iter()
        .map(|(n, k)| (n.clone(), *k))
        .collect();
    let mut ties: Vec<String> = decision.ties.clone();
    ties.extend(orders.ties.iter().cloned());
    ties.extend(discovery.in_solve.ties.iter().cloned());
    for (_, sides) in &decision.sides {
        ties.extend(sides.iter().skip(1).rev().map(|(_, b)| b.clone()));
    }
    let solved = constraints.decide(&levels, &preference, &ties, true)?;
    let decided: HashMap<String, i128> = solved.iter().cloned().collect();
    let mut chosen: Ordered<String, usize> = Ordered::new();
    for c in choices {
        let options = decision.options.get(&c.name).expect("a choice's options");
        let k = options
            .iter()
            .find(|(_, (b, _))| decided.get(b).copied().unwrap_or(0) > 0)
            .or_else(|| options.iter().next())
            .map(|(k, _)| *k)
            .expect("a choice's option");
        chosen.insert(c.name.clone(), k);
    }
    let levels = crate::decided_levels(constraints, &decided)?;
    let mut found = crate::decided_pass(
        chosen,
        &decided,
        levels,
        &orders.opened,
        held_rows,
        (&orders.clustered, crossed),
    )?;
    found.point = crate::decided_point(constraints, &solved, &held_rows.free_rows, own);
    Ok((found, decided))
}

struct ProjectedChoices {
    kept_choices: Vec<CutChoice>,
    active_coupled: Vec<CoupledGroup>,
    dropped_choices: BTreeSet<String>,
    dropped_targets: Ordered<String, BTreeSet<String>>,
    targets: Ordered<String, BTreeSet<String>>,
    stated: BTreeSet<String>,
    chosen_for_pads: Ordered<String, usize>,
    active_cut_dropped_vias: BTreeSet<String>,
}

fn project_choices_and_targets<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    active: &[usize],
    active_set: &HashSet<usize>,
    combos: &ComboOutcome,
    reconciled: &Reconciled,
    decided: &mut Decided,
) -> ProjectedChoices {
    let mut dropped_choices: BTreeSet<String> = combos.always_dropped_choices.clone();
    dropped_choices.extend(combos.always_dropped_priv_choices.iter().cloned());
    let mut dropped_targets: Ordered<String, BTreeSet<String>> = Ordered::new();
    for &n in active {
        let l = &ctx.locals[n];
        dropped_choices.extend(l.dropped_base_choices.iter().cloned());
        for (v, cuts) in l.dropped_base_cuts.iter() {
            dropped_targets
                .setdefault(v.clone(), BTreeSet::new)
                .extend(cuts.iter().cloned());
        }
    }
    for (combo, dropped) in &combos.joint_dropped_choices {
        if combo.iter().all(|n| active_set.contains(n)) {
            dropped_choices.extend(dropped.iter().cloned());
        }
    }
    for (combo, cuts) in &combos.joint_dropped_cuts {
        if combo.iter().all(|n| active_set.contains(n)) {
            for (v, cs) in cuts.iter() {
                dropped_targets
                    .setdefault(v.clone(), BTreeSet::new)
                    .extend(cs.iter().cloned());
            }
        }
    }
    let dropped_choice_vias: BTreeSet<&str> = ctx
        .given
        .every
        .iter()
        .filter(|bc| dropped_choices.contains(&bc.name))
        .flat_map(|bc| bc.members.iter().map(|(v, _)| v.as_str()))
        .collect();
    let active_cut_dropped_vias: BTreeSet<String> = active
        .iter()
        .flat_map(|&n| {
            ctx.locals[n]
                .dropped_base_cuts
                .iter()
                .map(|(v, _)| v.clone())
        })
        .collect();
    let mut kept_choices: Vec<CutChoice> = Vec::new();
    let mut active_coupled: Vec<CoupledGroup> = Vec::new();
    let mut targets = Ordered::new();
    let mut stated = BTreeSet::new();
    let mut names: HashSet<String> = ctx
        .given
        .every
        .iter()
        .filter(|c| !dropped_choices.contains(&c.name))
        .map(|c| c.name.clone())
        .collect();
    for &n in active {
        let l = &ctx.locals[n];
        for c in &l.choices {
            if !dropped_choices.contains(&c.name) {
                kept_choices.push(c.clone());
                names.insert(c.name.clone());
            }
        }
        for cg in &l.coupled {
            if let Some(filtered) =
                filter_coupled_group(cg, &dropped_choices, &dropped_choices, &dropped_choice_vias)
            {
                active_coupled.push(filtered);
            }
        }
        for (v, cuts) in l.targets.iter() {
            let kept_cuts: BTreeSet<String> = match dropped_targets.get(v.as_str()) {
                Some(lost) => cuts.difference(lost).cloned().collect(),
                None => cuts.clone(),
            };
            if !kept_cuts.is_empty() {
                targets.insert(v.clone(), kept_cuts);
            }
        }
        stated.extend(l.stated.iter().cloned());
    }
    let mut chosen_for_pads = decided.chosen.clone();
    for c_name in &dropped_choices {
        if !chosen_for_pads.contains_key(c_name.as_str())
            && let Some(&k_one) = reconciled
                .base_one_index
                .get(c_name.as_str())
                .or_else(|| reconciled.priv_one_index.get(c_name.as_str()))
        {
            chosen_for_pads.insert(c_name.clone(), k_one);
        }
    }
    let mut chosen: Ordered<String, usize> = Ordered::new();
    for (name, k) in decided.chosen.iter() {
        if names.contains(name) {
            chosen.insert(name.clone(), *k);
        }
    }
    decided.chosen = chosen;
    ProjectedChoices {
        kept_choices,
        active_coupled,
        dropped_choices,
        dropped_targets,
        targets,
        stated,
        chosen_for_pads,
        active_cut_dropped_vias,
    }
}

#[allow(clippy::too_many_arguments)]
fn project_bounds<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &State<'_, '_, S>,
    active: &[usize],
    active_set: &HashSet<usize>,
    reconciled: &Reconciled,
    assembled_choices: &AssembledChoices,
    projected: &ProjectedChoices,
    point: &HashMap<String, i128>,
) -> DecidedBounds {
    let point_ref: HashMap<&str, i128> = point.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let mut bounds = crate::decided_bounds(
        &assembled_choices.read_bounds,
        &projected.chosen_for_pads,
        &state.found.pad_sets,
        &point_ref,
        &state.found.constraints.pinned,
        state.found.constraints.grid,
    );
    if !projected.active_cut_dropped_vias.is_empty() {
        bounds
            .rooms
            .retain(|(via, _)| !projected.active_cut_dropped_vias.contains(via));
    }
    for &n in active {
        let l = &ctx.locals[n];
        if let Some(read_b) = &l.read_bounds {
            let own_read = own_landings(read_b, &l.private);
            bounds.landings.extend(crate::decided_landings(
                &own_read,
                &projected.chosen_for_pads,
                &point_ref,
                &state.found.constraints.pinned,
                state.found.constraints.grid,
            ));
        }
        if let Some(pads) = &l.pads {
            let own = crate::decided_bounds(
                &crate::ReadBounds::default(),
                &projected.chosen_for_pads,
                pads,
                &point_ref,
                &state.found.constraints.pinned,
                state.found.constraints.grid,
            );
            for (via, shape) in own.rooms {
                if l.private.contains(&via)
                    || (projected.active_cut_dropped_vias.contains(&via)
                        && l.dropped_base_cuts.contains_key(via.as_str())
                        && !bounds
                            .rooms
                            .iter()
                            .any(|(v, s)| v == &via && s.layer == shape.layer))
                {
                    bounds.rooms.push((via, shape));
                }
            }
        }
    }
    for ((via, layer), touching) in reconciled.overridden_vias.iter() {
        let hit: Vec<usize> = touching
            .iter()
            .copied()
            .filter(|n| active_set.contains(n))
            .collect();
        let src_pads = match hit.as_slice() {
            [] => continue,
            [n] => ctx.locals[*n].pads.as_ref(),
            _ => reconciled
                .combo_cache
                .get(&hit)
                .and_then(|o| o.as_ref().map(|c| &c.pads)),
        };
        let Some(pads) = src_pads else {
            continue;
        };
        let own = crate::decided_bounds(
            &crate::ReadBounds::default(),
            &projected.chosen_for_pads,
            pads,
            &point_ref,
            &state.found.constraints.pinned,
            state.found.constraints.grid,
        );
        if let Some((_, shape)) = own
            .rooms
            .into_iter()
            .find(|(v, s)| v == via && &s.layer == layer)
        {
            if let Some((_, existing)) = bounds
                .rooms
                .iter_mut()
                .find(|(v, s)| v == via && &s.layer == layer)
            {
                *existing = shape;
            } else {
                bounds.rooms.push((via.clone(), shape));
            }
        }
    }
    DecidedBounds {
        landings: bounds.landings,
        rooms: bounds.rooms,
    }
}

#[allow(clippy::too_many_arguments)]
fn project_sides_and_clusters<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &State<'_, '_, S>,
    orders: &Orders,
    active: &[usize],
    active_set: &HashSet<usize>,
    cross_cl: &CrossClusters,
    assembled_choices: &AssembledChoices,
    point: &HashMap<String, i128>,
) -> Result<(Vec<SideDecided>, Clusters), Error> {
    let point_ref: HashMap<&str, i128> = point.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let base_sides: Vec<(usize, Vec<(usize, String)>)> = assembled_choices
        .decision
        .sides
        .iter()
        .filter(|(i, _)| {
            *i < assembled_choices.base_near
                && assembled_choices.near_guards[*i]
                    .as_deref()
                    .is_none_or(|g| set(point, g))
        })
        .cloned()
        .collect();
    let mut sides = crate::sides_decided(
        ctx.read,
        &state.found,
        &assembled_choices.base,
        &orders.clustered,
        (
            &assembled_choices.near[..assembled_choices.base_near],
            &base_sides,
        ),
        &point_ref,
    )?;
    let mut clusters = orders.clustered.clone();
    for &n in active {
        clusters_with(&mut clusters, &ctx.locals[n].clusters);
    }
    cross_cl.project(active_set, &mut clusters);
    array_rule::gaps_held(&clusters)?;
    for &n in active {
        let l = &ctx.locals[n];
        let widths = l.widths.clone().expect("a live alternative's widths");
        let spaces = sides::Spaces {
            tech: ctx.given.tech,
            spaced: &ctx.read.spaced,
            clustered: &clusters,
            widths: &widths,
        };
        for (
            j,
            NearLocal {
                pair,
                key,
                pads,
                shapes,
            },
        ) in l.near.iter().enumerate()
        {
            let Some(&i) = assembled_choices.local_near_indices.get(&(n, j)) else {
                continue;
            };
            if !assembled_choices.near_guards[i]
                .as_deref()
                .is_none_or(|g| set(point, g))
            {
                continue;
            }
            let Some((_, binaries)) = assembled_choices
                .decision
                .sides
                .iter()
                .find(|(k, _)| *k == i)
            else {
                continue;
            };
            if !binaries.iter().any(|(_, b)| set(point, b)) {
                continue;
            }
            let pads: Vec<&Footprint> = pads.iter().collect();
            let shapes: Vec<(&Footprint, bool)> = shapes.iter().map(|(f, b)| (f, *b)).collect();
            let relation = match sides::key_relation(&pads, &shapes, &point_ref, &spaces)? {
                Some(relation) => relation,
                None => sides::side_at(pair, &point_ref).ok_or_else(|| {
                    fault(format!(
                        "the metric solve's point stands on no side of {}, though it meets \
                         every row: a fault of the solver, not contradictory geometry",
                        pair.why
                    ))
                })?,
            };
            let (via, layer, other, place) = key.clone();
            if sides
                .iter()
                .any(|s| s.side.via == via && s.side.layer == layer && s.side.other == other)
            {
                continue;
            }
            sides.push(SideDecided {
                side: SideTaken {
                    via,
                    layer,
                    other,
                    relation,
                    shape: place.map(|k| i64::try_from(k).expect("a place")),
                },
                open: binaries.len() > 1,
            });
        }
    }
    Ok((sides, clusters))
}

fn project_orders(
    base_orders: &[SpatialOrder],
    ordering: &Ordering,
    point: &HashMap<String, i128>,
) -> Vec<SpatialOrder> {
    let mut orders_taken: Vec<SpatialOrder> = base_orders.to_vec();
    for taken in &ordering.taken {
        if taken.guards.iter().all(|g| set(point, g))
            && !orders_taken.iter().any(|o| {
                o.direction == taken.order.direction
                    && o.items == taken.order.items
                    && o.layers == taken.order.layers
                    && o.meets == taken.order.meets
            })
        {
            orders_taken.push(taken.order.clone());
        }
    }
    let orders_snapshot = orders_taken.clone();
    orders_taken.retain(|a| {
        a.layers.is_empty()
            || !orders_snapshot.iter().any(|b| {
                b.direction == a.direction
                    && b.meets == a.meets
                    && b.items == a.items
                    && b.layers.len() > a.layers.len()
                    && a.layers.iter().all(|l| b.layers.contains(l))
            })
    });
    orders_taken
}

/// Project a solved joint point onto the chosen alternatives' materialized
/// graph (`Projected`).
#[allow(clippy::too_many_arguments)]
pub(super) fn project_solution<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &State<'_, '_, S>,
    orders: &Orders,
    combos: &ComboOutcome,
    reconciled: &Reconciled,
    keep_off: &KeepOffState<S>,
    cross_cl: &CrossClusters,
    assembled_choices: &AssembledChoices,
    deferred_centres: &[String],
    mut decided: Decided,
    point: HashMap<String, i128>,
) -> Result<Projected, Error> {
    decided.found = orders.found.clone();
    let mut site_choices: Ordered<String, String> = Ordered::new();
    for site in &ctx.given.sites.graph.sites {
        let taken: Vec<usize> = (0..site.alternatives.len())
            .filter(|&k| set(&point, &sites::binary(&site.name, k)))
            .collect();
        let [k] = taken.as_slice() else {
            return Err(fault(format!(
                "site {}: the solve took {} of its alternatives, where its row takes one",
                site.name,
                taken.len()
            )));
        };
        site_choices.insert(site.name.clone(), site.alternatives[*k].name.clone());
    }
    let active: Vec<usize> = ctx
        .live
        .iter()
        .copied()
        .filter(|&n| set(&point, &ctx.locals[n].guard))
        .collect();
    let active_set: HashSet<usize> = active.iter().copied().collect();

    let projected =
        project_choices_and_targets(ctx, &active, &active_set, combos, reconciled, &mut decided);
    decided.bounds = project_bounds(
        ctx,
        state,
        &active,
        &active_set,
        reconciled,
        assembled_choices,
        &projected,
        &point,
    );
    let (mut sides, clusters) = project_sides_and_clusters(
        ctx,
        state,
        orders,
        &active,
        &active_set,
        cross_cl,
        assembled_choices,
        &point,
    )?;
    let own = projected.kept_choices.iter().map(CutChoice::every_way);
    let cuts: Vec<CutChoice> = (ctx.given.every.iter().cloned())
        .chain(own)
        .filter_map(|mut c| {
            let taken = c.options[*decided.chosen.get(&c.name)?].clone();
            for (via, cuts) in &mut c.members {
                if let Some(lost) = projected.dropped_targets.get(via.as_str()) {
                    cuts.retain(|cut| !lost.contains(cut));
                }
            }
            Some(CutChoice {
                options: vec![taken],
                ..c
            })
        })
        .collect();
    let whole = Whole {
        ctx,
        found: &state.found,
        active: &active,
        clusters: &clusters,
        cuts: &cuts,
        point: &point,
    };
    whole.sides(&mut sides)?;
    decided.sides = sides;
    decided.orders = whole.orders(project_orders(&decided.orders, &state.ordering, &point))?;
    decided.clusters = clusters;
    let mut crossed: BTreeSet<Crossing> = keep_off.kept.kept.crossed.clone();
    for (g, crossing) in &keep_off.kept.crossed {
        if set(&point, g) {
            crossed.insert(crossing.clone());
        }
    }
    decided.crossings = crossed;

    let mut taken_vars: HashSet<&str> = ctx.uncond.variables.iter().map(String::as_str).collect();
    for &n in &active {
        taken_vars.extend(ctx.locals[n].variables.iter().map(String::as_str));
    }
    for v in deferred_centres {
        taken_vars.insert(v.as_str());
    }
    let active_cross_centres =
        super::bound_lines::active_cross_centre_vars(ctx.given.sites, &site_choices);
    for v in &active_cross_centres {
        taken_vars.insert(v.as_str());
    }
    let mut kept_point = Ordered::new();
    for (name, value) in decided.point.iter() {
        let inactive = ctx.locals.iter().enumerate().any(|(n, _)| {
            !active_set.contains(&n) && ctx.private.get(n).is_some_and(|p| p.contains(name))
        });
        if inactive || !taken_vars.contains(name.as_str()) {
            continue;
        }
        kept_point.insert(name.clone(), *value);
    }
    decided.point = kept_point;

    Ok(Projected {
        site_choices,
        decided: Box::new(decided),
        choices: projected.kept_choices,
        coupled: projected.active_coupled,
        dropped_choices: projected.dropped_choices,
        dropped_targets: projected.dropped_targets,
        targets: projected.targets,
        stated: projected.stated,
    })
}

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;
