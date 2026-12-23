// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Base-order enforcement, conditional-join and local offered-order handling,
//! cross-orbit array-cluster discovery, and cross-orbit shape separation.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, row};
use exact::Ordered;
use graph_footprints::Assembled;
use graph_order::Holders;
use graph_rust_proto::ledare::routing::SpatialOrder;
use metric::Solver;
use open_orders::{Offered, Opening, offered_pairs};
use placing::Footprint;
use results::CutChoice;
use shapes::Shape;

use super::combinations::ComboOutcome;
use super::guards::{add_guarded_wide_row, guarded_edge};
use super::joins::{CondJoinTokens, CrossRunJoins, SiteJoins, inject_cross_pair_joins};
use super::locals::KeepOffState;
use super::reconcile::Reconciled;
use super::{Context, State};
use crate::site_locals::{BaseOrder, Local, Uncond};
use crate::site_orders::{
    Among, Boxed, CrossClusters, Inactive, Ordering, Probes, Side, Spacing, Taken, cross_clusters,
    cross_held, cross_orbit_relations, offered_held, precompute_boxes,
};
use crate::site_symmetry::both;
use crate::{Error, Orders};

fn order_label(order: &SpatialOrder) -> String {
    if !order.label.is_empty() {
        return order.label.clone();
    }
    if order.name.is_empty() {
        "orders[0]".to_string()
    } else {
        format!("order {}", order.name)
    }
}

fn canonical_items(o: &SpatialOrder) -> Vec<String> {
    let mut items = o.items.clone();
    items.sort();
    items
}

fn layers_overlap(a: &[String], b: &[String]) -> bool {
    a.is_empty() || b.is_empty() || a.iter().any(|l| b.contains(l))
}

fn layers_cover(outer: &[String], inner: &[String]) -> bool {
    outer.is_empty() || (!inner.is_empty() && inner.iter().all(|l| outer.contains(l)))
}

fn orders_overlap(a: &SpatialOrder, b: &SpatialOrder) -> bool {
    canonical_items(a) == canonical_items(b) && layers_overlap(&a.layers, &b.layers)
}

fn same_direction_side(a: &SpatialOrder, b: &SpatialOrder) -> bool {
    let strip = |o: &SpatialOrder| SpatialOrder {
        layers: Vec::new(),
        ..o.clone()
    };
    open_orders::same_side(&strip(a), &strip(b))
}

fn rebuild_offered_layers(
    spaces: &graph_rows::OrderSpaces<'_>,
    rels: &Offered,
    layers: &[String],
) -> Result<Offered, Error> {
    let mut out = Vec::with_capacity(rels.len());
    for (o, _) in rels {
        let updated = SpatialOrder {
            layers: layers.to_vec(),
            ..o.clone()
        };
        let label = order_label(&updated);
        let diffs = graph_rows::order_differences(spaces, &updated, &label)?;
        out.push((updated, diffs));
    }
    Ok(out)
}

/// For pairs joined by only some alternatives (`cond_joined`), discover their
/// disjoint-state separation orders once on `D_uncond` without conditional join
/// tokens so `apply_cond_offered` can guard them by `g_disjoint`.
pub(super) fn discover_cond_offered<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    found: &mut Assembled<'_, '_, S>,
    orders: &Orders,
    joins: &SiteJoins,
    tokens: &CondJoinTokens,
    cond_probe: &mut Option<Constraints<S>>,
    big: i128,
) -> Result<Vec<Offered>, Error> {
    if joins.cond_joined.is_empty() {
        return Ok(Vec::new());
    }
    let (read, held_rows) = (ctx.read, ctx.held_rows);
    tokens.remove(found);
    let cond_items: BTreeSet<String> = joins
        .cond_joined
        .iter()
        .flat_map(|((p, _), _)| [p.0.clone(), p.1.clone()])
        .collect();
    let pinned = found.constraints.pinned.clone();
    let moving = |owner: &str, shape: &Shape| {
        placing::moving(
            &pinned,
            owner,
            shape,
            &held_rows.shape_rows,
            &held_rows.shape_tops,
            &held_rows.rows_at,
            &held_rows.shape_frames,
        )
    };
    let rooms = found.pad_sets.rooms();
    let opening = Opening {
        request: read.request,
        graph: &read.graph,
        tech: ctx.given.tech,
        footprints: &found.footprints,
        base_shapes: &read.base_shapes,
        joints: &found.joints,
        own_joints: &found.own_joints,
        objects: &read.objects,
        places: &read.places,
        moving: &moving,
        kind_pads: &found.pad_sets.kind_pads,
        rooms: &rooms,
        room_ways: &found.pad_sets.room_ways,
        spaced: &read.spaced,
        clustered: &orders.clustered,
        terminals: &read.terminals,
        checked_pins: Some(&read.checked_pins),
        continued: &read.continued,
        order_spaces: &found.order_spaces,
        runs: &read.runs,
        big,
        dry: false,
        joined: &tokens.joined_always,
        object_joints: &found.object_joints,
        explain: None,
        keep_open: None,
    };
    let found_cond = offered_pairs(
        cond_probe.as_mut().expect("cond_probe"),
        &opening,
        &|name| cond_items.contains(name),
    )?;
    tokens.restore(found);
    Ok(found_cond)
}

fn base_orders_held<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    held: &[(SpatialOrder, Option<SpatialOrder>)],
    g: &str,
    private: &BTreeSet<String>,
    orders: &[BaseOrder],
) -> Result<(), Error> {
    for b in orders {
        let own = held.iter().any(|(stated, found)| {
            open_orders::same_side(stated, &b.order)
                && found
                    .as_ref()
                    .is_some_and(|f| f.own && open_orders::same_side(f, stated))
        });
        for e in if own { &b.own } else { &b.whole } {
            guarded_edge(constraints, frozen, uncond, g, private, e)?;
        }
    }
    Ok(())
}

fn rebuild_for_local<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    found: &Assembled<'_, '_, S>,
    l: &Local<S>,
    items: &[String],
    src: &Offered,
    layers: &[String],
) -> Result<Offered, Error> {
    let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut own: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut widened_buf: Ordered<String, String> = Ordered::new();
    for item in items {
        if let Some(fs) = l
            .changed_order_extents
            .get(item.as_str())
            .or_else(|| l.slot_extents.get(item.as_str()))
            .or_else(|| found.order_spaces.extents.get(item.as_str()))
        {
            extents.insert(item.clone(), fs.clone());
        } else {
            let fs: Vec<Footprint> = l
                .order_shapes
                .iter()
                .filter(|(f, is_room)| !*is_room && f.object() == item.as_str())
                .map(|(f, _)| f.clone())
                .collect();
            extents.insert(item.clone(), fs);
        }
        if let Some(fs) = l
            .changed_order_own
            .get(item.as_str())
            .or_else(|| l.slot_own.get(item.as_str()))
            .or_else(|| found.order_spaces.own.get(item.as_str()))
        {
            own.insert(item.clone(), fs.clone());
        }
        if let Some(fs) = l
            .changed_order_rooms
            .get(item.as_str())
            .or_else(|| l.slot_rooms.get(item.as_str()))
            .or_else(|| found.order_spaces.rooms.get(item.as_str()))
        {
            rooms.insert(item.clone(), fs.clone());
        } else {
            let rs: Vec<Footprint> = l
                .order_shapes
                .iter()
                .filter(|(f, is_room)| *is_room && f.object() == item.as_str())
                .map(|(f, _)| f.clone())
                .collect();
            if !rs.is_empty() {
                rooms.insert(item.clone(), rs);
            }
        }
        if let Some(w) = l
            .changed_order_widened
            .get(item.as_str())
            .or_else(|| l.slot_widened.get(item.as_str()))
            .or_else(|| found.order_spaces.widened_by.get(item.as_str()))
        {
            widened_buf.insert(item.clone(), w.clone());
        }
    }
    let spaces = graph_rows::OrderSpaces {
        tech: ctx.given.tech,
        extents,
        own,
        rooms,
        widened_by: &widened_buf,
        objects: &ctx.read.objects,
        default_space: l.default_space.unwrap_or(found.order_spaces.default_space),
        spaced: &ctx.read.spaced,
        clustered: l.clusters.clone(),
        gaps: RefCell::new(HashMap::new()),
        wide: RefCell::new(HashMap::new()),
        widths: l
            .widths
            .clone()
            .unwrap_or_else(|| found.order_spaces.widths.clone()),
    };
    rebuild_offered_layers(&spaces, src, layers)
}

/// Synchronize any overlapping base order (stated or open choice) on the same
/// item pair with `l`'s local offered order `rels`, returning `true` when at
/// least one base order overlapped `rels`.
///
/// Matching by overlapping layers (rather than exact layer-set equality) keeps
/// base orders and widened local orders on one direction when `l` introduces
/// additional cut layers (e.g., `["m4", "m5"]` in base vs.
/// `["m4", "m5", "via3", "via4"]` in `l`), projecting the broader order via
/// `ordering.taken` when `rels` adds layers beyond the base order.
fn sync_base_order<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    ordering: &mut Ordering,
    orders: &Orders,
    l: &Local<S>,
    rels: &Offered,
    synced_choices: &mut HashSet<usize>,
) -> Result<bool, Error> {
    let Some((first_o, _)) = rels.first() else {
        return Ok(false);
    };
    let touched = first_o
        .items
        .iter()
        .any(|item| l.changed_base_vias.contains(item));
    let mut matched = false;
    for base_o in orders
        .opened
        .stated
        .iter()
        .filter(|o| orders_overlap(o, first_o))
    {
        matched = true;
        let covered = layers_cover(&base_o.layers, &first_o.layers);
        if !touched && covered {
            continue;
        }
        if let Some((ro, edges)) = rels.iter().find(|(ro, _)| same_direction_side(ro, base_o)) {
            for d in edges {
                add_guarded_wide_row(constraints, &l.guard, false, d)?;
            }
            if !covered {
                ordering.taken.push(Taken {
                    guards: vec![l.guard.clone()],
                    order: ro.clone(),
                });
            }
        } else {
            constraints.add_row(row(
                vec![(l.guard.clone(), 1)],
                0,
                Some(0),
                &format!(
                    "site {}'s alternative {} conflicts with forced base order on {}",
                    l.choice[0].0,
                    l.choice[0].1,
                    base_o.items.join(" and ")
                ),
                &[l.choice[0].0.clone()],
                "",
                "",
            )?);
        }
    }
    for (idx, opts) in orders.opened.choices.iter().enumerate() {
        let Some((_, base_first)) = opts.first() else {
            continue;
        };
        if !orders_overlap(base_first, first_o) {
            continue;
        }
        matched = true;
        synced_choices.insert(idx);
        let covered = layers_cover(&base_first.layers, &first_o.layers);
        if !touched && covered {
            continue;
        }
        for (b_dir, base_o) in opts {
            if let Some((ro, edges)) = rels.iter().find(|(ro, _)| same_direction_side(ro, base_o)) {
                let lit = both(
                    constraints,
                    &mut ordering.boths,
                    &l.guard,
                    b_dir,
                    &[l.choice[0].0.clone()],
                )?;
                for d in edges {
                    add_guarded_wide_row(constraints, &lit, false, d)?;
                }
                if !covered {
                    ordering.taken.push(Taken {
                        guards: vec![l.guard.clone(), b_dir.clone()],
                        order: ro.clone(),
                    });
                }
            } else {
                constraints.add_row(row(
                    vec![(l.guard.clone(), -1), (b_dir.clone(), -1)],
                    -1,
                    None,
                    &format!(
                        "site {}'s alternative {} cannot take base order on {}",
                        l.choice[0].0,
                        l.choice[0].1,
                        base_o.items.join(" and ")
                    ),
                    &[l.choice[0].0.clone()],
                    "",
                    "",
                )?);
            }
        }
    }
    Ok(matched)
}

fn apply_cond_offered<S: Solver + Clone>(
    state: &mut State<'_, '_, S>,
    cond_probe: &mut Option<Constraints<S>>,
    inactive: &mut Inactive<'_, S>,
    joins: &SiteJoins,
    cond_offered: Vec<Offered>,
) -> Result<(), Error> {
    let Some(probe_cond) = cond_probe.as_mut() else {
        return Ok(());
    };
    let empty_priv = BTreeSet::new();
    for rels in cond_offered {
        let Some((first_o, _)) = rels.first() else {
            continue;
        };
        let [a, b] = first_o.items.as_slice() else {
            continue;
        };
        if first_o.layers.is_empty() {
            continue;
        }
        let p = graph_rows::pair(a, b);
        let cond_ms: Vec<String> = first_o
            .layers
            .iter()
            .filter(|m| joins.cond_joined.contains_key(&(p.clone(), (*m).clone())))
            .cloned()
            .collect();
        if cond_ms.is_empty() {
            continue;
        }
        if cond_ms.len() == 1 {
            let cj = joins
                .cond_joined
                .get(&(p, cond_ms[0].clone()))
                .expect("cond_joined");
            offered_held(
                &mut state.found.constraints,
                probe_cond,
                inactive,
                &cj.g_disjoint,
                &cj.site,
                &empty_priv,
                &[rels],
                &mut state.ordering,
            )?;
            continue;
        }
        let non_cond: Vec<String> = first_o
            .layers
            .iter()
            .filter(|m| !cond_ms.contains(m))
            .cloned()
            .collect();
        let mut all_g: Vec<String> = Vec::with_capacity(cond_ms.len());
        let mut first_site = String::new();
        for m in &cond_ms {
            let cj = joins
                .cond_joined
                .get(&(p.clone(), m.clone()))
                .expect("cond_joined");
            if first_site.is_empty() {
                first_site = cj.site.clone();
            }
            all_g.push(cj.g_disjoint.clone());
            let mut layers_m = non_cond.clone();
            layers_m.push(m.clone());
            let rels_m = rebuild_offered_layers(&state.found.order_spaces, &rels, &layers_m)?;
            offered_held(
                &mut state.found.constraints,
                probe_cond,
                inactive,
                &cj.g_disjoint,
                &cj.site,
                &empty_priv,
                &[rels_m],
                &mut state.ordering,
            )?;
        }
        let g_all = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &all_g,
            "base pair all-disjoint order",
            std::slice::from_ref(&first_site),
        )?;
        offered_held(
            &mut state.found.constraints,
            probe_cond,
            inactive,
            &g_all,
            &first_site,
            &empty_priv,
            &[rels],
            &mut state.ordering,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_local_offered<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    orders: &Orders,
    keep_off: &mut KeepOffState<S>,
    inactive: &mut Inactive<'_, S>,
    joins: &SiteJoins,
    cross_runs: &CrossRunJoins<'_>,
) -> Result<(), Error> {
    for &n in ctx.live {
        let l = &ctx.locals[n];
        let mut filtered = Vec::new();
        let mut cond_extra: Vec<(String, Offered)> = Vec::new();
        let mut synced_choices: HashSet<usize> = HashSet::new();
        for raw_rels in &l.offered {
            let Some((raw_first, _)) = raw_rels.first() else {
                filtered.push(raw_rels.clone());
                continue;
            };
            let mut rels_owned: Option<Offered> = None;
            if let [a, b] = raw_first.items.as_slice()
                && !raw_first.layers.is_empty()
            {
                let p = graph_rows::pair(a, b);
                let is_pair_base = !l.private.contains(a) && !l.private.contains(b);
                let priv_always = cross_runs.priv_always_joined.get(&n);
                let layer_always_joined = |m: &str| -> bool {
                    (is_pair_base && joins.always_joined.get(&p).is_some_and(|ls| ls.contains(m)))
                        || priv_always.is_some_and(|s| s.contains(&(p.clone(), m.to_string())))
                };
                if raw_first.layers.iter().any(|m| layer_always_joined(m)) {
                    let kept_ls: Vec<String> = raw_first
                        .layers
                        .iter()
                        .filter(|m| !layer_always_joined(m))
                        .cloned()
                        .collect();
                    if kept_ls.is_empty() {
                        continue;
                    }
                    rels_owned = Some(rebuild_for_local(
                        ctx,
                        &state.found,
                        l,
                        &raw_first.items,
                        raw_rels,
                        &kept_ls,
                    )?);
                }
                let cur = rels_owned.as_ref().unwrap_or(raw_rels);
                let cur_first = &cur[0].0;
                let cond_ms: Vec<String> = cur_first
                    .layers
                    .iter()
                    .filter(|m| {
                        (is_pair_base
                            && joins
                                .cond_joined
                                .get(&(p.clone(), (*m).clone()))
                                .is_some_and(|cj| !cj.join_alts.contains(&n)))
                            || cross_runs.priv_cond_joined.contains_key(&(
                                n,
                                p.clone(),
                                (*m).clone(),
                            ))
                    })
                    .cloned()
                    .collect();
                if !cond_ms.is_empty() {
                    let non_cond: Vec<String> = cur_first
                        .layers
                        .iter()
                        .filter(|m| !cond_ms.contains(m))
                        .cloned()
                        .collect();
                    if is_pair_base && !non_cond.is_empty() {
                        let rels_base = rebuild_for_local(
                            ctx,
                            &state.found,
                            l,
                            &cur_first.items,
                            cur,
                            &non_cond,
                        )?;
                        sync_base_order(
                            &mut state.found.constraints,
                            &mut state.ordering,
                            orders,
                            l,
                            &rels_base,
                            &mut synced_choices,
                        )?;
                    }
                    let mut g_lits = vec![l.guard.clone()];
                    for m in &cond_ms {
                        if is_pair_base
                            && let Some(cj) = joins.cond_joined.get(&(p.clone(), m.clone()))
                            && !cj.join_alts.contains(&n)
                        {
                            for (&o, lit) in cj.orbit_not_joined.iter() {
                                if o != l.orbit {
                                    g_lits.push(lit.clone());
                                }
                            }
                        }
                        if let Some(extra) =
                            cross_runs.priv_cond_joined.get(&(n, p.clone(), m.clone()))
                        {
                            g_lits.extend(extra.iter().cloned());
                        }
                    }
                    let g_full = state.guards.and_lits(
                        &mut state.found.constraints,
                        &mut state.ordering.boths,
                        &g_lits,
                        "local order site-disjoint state",
                        std::slice::from_ref(&l.choice[0].0),
                    )?;
                    cond_extra.push((g_full, cur.clone()));
                    continue;
                }
            }
            let rels = rels_owned.as_ref().unwrap_or(raw_rels);
            if !sync_base_order(
                &mut state.found.constraints,
                &mut state.ordering,
                orders,
                l,
                rels,
                &mut synced_choices,
            )? {
                filtered.push(rels.clone());
            }
        }
        // Any remaining base open-order choice touching a via widened by `l`
        // (even if `l.offered` had no overlapping entry because `l`'s own
        // constraints already proved those layers apart) must still enforce
        // `l`'s widened footprints on whichever base direction Decide picks.
        for (idx, opts) in orders.opened.choices.iter().enumerate() {
            if synced_choices.contains(&idx) {
                continue;
            }
            let Some((_, base_first)) = opts.first() else {
                continue;
            };
            if !base_first
                .items
                .iter()
                .any(|item| l.changed_base_vias.contains(item))
            {
                continue;
            }
            let src: Offered = opts.iter().map(|(_, o)| (o.clone(), Vec::new())).collect();
            let rebuilt = rebuild_for_local(
                ctx,
                &state.found,
                l,
                &base_first.items,
                &src,
                &base_first.layers,
            )?;
            sync_base_order(
                &mut state.found.constraints,
                &mut state.ordering,
                orders,
                l,
                &rebuilt,
                &mut synced_choices,
            )?;
        }
        offered_held(
            &mut state.found.constraints,
            &mut keep_off.probes[keep_off.probe_of[&n]],
            inactive,
            &l.guard,
            &l.choice[0].0,
            &ctx.private[n],
            &filtered,
            &mut state.ordering,
        )?;
        for (g_full, rels) in cond_extra {
            offered_held(
                &mut state.found.constraints,
                &mut keep_off.probes[keep_off.probe_of[&n]],
                inactive,
                &g_full,
                &l.choice[0].0,
                &ctx.private[n],
                &[rels],
                &mut state.ordering,
            )?;
        }
    }
    Ok(())
}

fn make_side<'a, S: Solver + Clone>(
    local: &'a Local<S>,
    shapes: &'a [(Footprint, bool)],
    boxes: &'a [Boxed],
    order_shapes: &'a [(Footprint, bool)],
    order_boxes: &'a [Boxed],
) -> Side<'a> {
    Side {
        guard: &local.guard,
        site: &local.choice[0].0,
        shapes: shapes.iter().map(|(f, r)| (f, *r)).collect(),
        boxes,
        order_shapes: order_shapes.iter().map(|(f, r)| (f, *r)).collect(),
        order_boxes,
        run_ends: &local.run_ends,
        clusters: &local.clusters,
        widths: local.widths.as_ref().expect("live widths"),
    }
}

fn apply_cross_orbit_separations<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    keep_off: &mut KeepOffState<S>,
    joins: &SiteJoins,
    cross_runs: &CrossRunJoins<'_>,
    cross_cl: &CrossClusters,
) -> Result<(), Error> {
    let spacing = Spacing {
        tech: ctx.given.tech,
        spaced: &ctx.read.spaced,
    };
    let mut live_boxes: Vec<Vec<Boxed>> = Vec::with_capacity(ctx.live.len());
    let mut live_order_boxes: Vec<Vec<Boxed>> = Vec::with_capacity(ctx.live.len());
    for (x, &n) in ctx.live.iter().enumerate() {
        live_boxes.push(precompute_boxes(
            &mut keep_off.probes[keep_off.probe_of[&n]],
            &keep_off.owned[x].1,
        )?);
        live_order_boxes.push(precompute_boxes(
            &mut keep_off.probes[keep_off.probe_of[&n]],
            &ctx.locals[n].order_shapes,
        )?);
    }
    for (x, &n) in ctx.live.iter().enumerate() {
        for (y, &m) in ctx.live.iter().enumerate().skip(x + 1) {
            if ctx.locals[n].orbit == ctx.locals[m].orbit {
                continue;
            }
            let has_pair_joins = !joins.always_joined.is_empty()
                || !ctx.locals[n].base_joined_layers.is_empty()
                || !ctx.locals[m].base_joined_layers.is_empty()
                || (!ctx.locals[n].own_segments.is_empty()
                    && !ctx.locals[m].own_segments.is_empty());
            if has_pair_joins {
                let mut owned_n = keep_off.owned[x].1.clone();
                let mut owned_m = keep_off.owned[y].1.clone();
                let mut order_n = ctx.locals[n].order_shapes.clone();
                let mut order_m = ctx.locals[m].order_shapes.clone();
                inject_cross_pair_joins(
                    ctx.read,
                    &joins.always_joined,
                    cross_runs,
                    &ctx.locals[n],
                    &ctx.locals[m],
                    [&mut owned_n, &mut owned_m, &mut order_n, &mut order_m],
                );
                let first = make_side(
                    &ctx.locals[n],
                    &owned_n,
                    &live_boxes[x],
                    &order_n,
                    &live_order_boxes[x],
                );
                let second = make_side(
                    &ctx.locals[m],
                    &owned_m,
                    &live_boxes[y],
                    &order_m,
                    &live_order_boxes[y],
                );
                cross_held(
                    &mut state.found.constraints,
                    &spacing,
                    &first,
                    &second,
                    &cross_cl.held,
                    &mut state.ordering,
                )?;
            } else {
                let first = make_side(
                    &ctx.locals[n],
                    &keep_off.owned[x].1,
                    &live_boxes[x],
                    &ctx.locals[n].order_shapes,
                    &live_order_boxes[x],
                );
                let second = make_side(
                    &ctx.locals[m],
                    &keep_off.owned[y].1,
                    &live_boxes[y],
                    &ctx.locals[m].order_shapes,
                    &live_order_boxes[y],
                );
                cross_held(
                    &mut state.found.constraints,
                    &spacing,
                    &first,
                    &second,
                    &cross_cl.held,
                    &mut state.ordering,
                )?;
            }
        }
    }
    cross_orbit_relations(
        &mut state.found.constraints,
        ctx.given.sites,
        &ctx.given.request.stated,
        ctx.read,
        ctx.held_rows,
        &spacing,
        &cross_cl.held,
        ctx.locals,
        ctx.live,
        &keep_off.owned,
        &mut state.ordering,
        ctx.solver.clone(),
    )
}

/// Apply all base, conditional-join, local, cross-orbit cluster, and
/// cross-orbit separation orders, returning the cross-orbit array-cluster
/// descriptor for final projection.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_orders_and_cross_separations<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    uncond_clusters: &mut Constraints<S>,
    cond_probe: &mut Option<Constraints<S>>,
    orders: &Orders,
    cond_offered: Vec<Offered>,
    combos: &ComboOutcome,
    reconciled: &Reconciled,
    keep_off: &mut KeepOffState<S>,
    joins: &SiteJoins,
    cross_runs: &CrossRunJoins<'_>,
) -> Result<CrossClusters, Error> {
    for &n in ctx.live {
        base_orders_held(
            &mut state.found.constraints,
            &mut state.frozen,
            ctx.uncond,
            &orders.opened.held,
            &ctx.locals[n].guard,
            &ctx.private[n],
            &ctx.locals[n].base_orders,
        )?;
    }
    for (st_lit, touching) in reconciled.combined.iter() {
        let Some(Some(combination)) = reconciled.combo_cache.get(touching) else {
            continue;
        };
        base_orders_held(
            &mut state.found.constraints,
            &mut state.frozen,
            ctx.uncond,
            &orders.opened.held,
            st_lit,
            &BTreeSet::new(),
            &combination.base_orders,
        )?;
    }
    {
        let mut frozen = std::mem::replace(
            &mut state.frozen,
            state.found.constraints.copy_of_differences(),
        );
        let res = {
            let mut inactive = Inactive {
                uncond: &mut frozen,
                known: &ctx.uncond.variables,
                cache: HashMap::new(),
            };
            apply_cond_offered(state, cond_probe, &mut inactive, joins, cond_offered).and_then(
                |()| {
                    apply_local_offered(
                        ctx,
                        state,
                        orders,
                        keep_off,
                        &mut inactive,
                        joins,
                        cross_runs,
                    )
                },
            )
        };
        state.frozen = frozen;
        res?;
    }
    let holders = Holders::of(&ctx.read.objects, &ctx.read.places);
    let base_before_cuts: Vec<(Footprint, Shape)> = ctx
        .read
        .base_shapes
        .iter()
        .filter(|s| ctx.read.tech.is_cut(&s.layer))
        .map(|s| {
            (
                state.found.moving(ctx.held_rows, holders.holder(s), s),
                s.clone(),
            )
        })
        .collect();
    let mut all_choices_for_clusters: Vec<CutChoice> = ctx
        .given
        .every
        .iter()
        .filter(|c| !combos.always_dropped_choices.contains(&c.name))
        .cloned()
        .collect();
    for &n in ctx.live {
        all_choices_for_clusters.extend(
            ctx.locals[n]
                .choices
                .iter()
                .filter(|c| !combos.always_dropped_priv_choices.contains(&c.name))
                .map(CutChoice::every_way),
        );
    }
    let cross_cl = cross_clusters(
        &Among {
            tech: ctx.given.tech,
            rows_at: &ctx.held_rows.rows_at,
            base_footprints: &state.found.footprints,
            base_before: &base_before_cuts,
            base_clusters: &orders.clustered,
            locals: ctx.locals,
            live: ctx.live,
            all_choices: &all_choices_for_clusters,
        },
        &mut state.found.constraints,
        &mut Probes {
            uncond: uncond_clusters,
            each: &mut keep_off.probes,
            probe_of: &keep_off.probe_of,
        },
        &mut state.ordering,
    )?;
    apply_cross_orbit_separations(ctx, state, keep_off, joins, cross_runs, &cross_cl)?;
    Ok(cross_cl)
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
