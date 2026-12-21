// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Assembling base and site-local near pairs, cut choices, coupled groups,
//! guarded option rows, and the combined site/cut objective
//! (`choose_cuts_guarded`), plus post-solve coupled-choice merging.

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_footprints::Assembled;
use metric::Solver;
use placing::Footprint;
use results::CutChoice;
use shapes::Shape;
use statements::single_vias;
use via_rows::{
    CoupledGroup, GuardedSiteChoice, Guards, OptionRows, Pick, choose_cuts_guarded,
    merge_coupled_component,
};

use super::combinations::ComboOutcome;
use super::guards::add_guarded_wide_row;
use super::joins::{CondJoinTokens, CrossRunJoins, SiteJoins};
use super::locals::KeepOffState;
use super::reconcile::{Reconciled, narrow_cut_choice};
use super::{Context, State};
use crate::site_locals::Local;
use crate::site_symmetry::{both, tiers};
use crate::{Error, Orders};

/// Prepared cut-choice model returned by `assemble_cut_choices` for solving
/// and projection.
pub(super) struct AssembledChoices {
    pub(super) base: Vec<(Footprint, Shape)>,
    pub(super) read_bounds: crate::ReadBounds,
    pub(super) near: Vec<sides::NearPair>,
    pub(super) near_guards: Vec<Option<String>>,
    pub(super) base_near: usize,
    pub(super) local_near_indices: HashMap<(usize, usize), usize>,
    pub(super) choices: Vec<CutChoice>,
    pub(super) decision: via_rows::Decision,
}

/// Filter a `CoupledGroup` against dropped base/private choice names and their
/// dropped member vias, returning `None` when the whole group is dropped.
pub(super) fn filter_coupled_group(
    cg: &CoupledGroup,
    dropped_base: &BTreeSet<String>,
    dropped_priv: &BTreeSet<String>,
    dropped_base_vias: &BTreeSet<&str>,
) -> Option<CoupledGroup> {
    if cg
        .priv_choice
        .as_ref()
        .is_some_and(|p| dropped_priv.contains(p))
    {
        return None;
    }
    if !cg.base_choices.iter().any(|b| dropped_base.contains(b)) {
        return Some(cg.clone());
    }
    let kept_bases: Vec<String> = cg
        .base_choices
        .iter()
        .filter(|b| !dropped_base.contains(*b))
        .cloned()
        .collect();
    if kept_bases.is_empty() {
        return None;
    }
    let members: Vec<(String, BTreeSet<String>)> = cg
        .combined
        .members
        .iter()
        .filter(|(v, _)| !dropped_base_vias.contains(v.as_str()))
        .cloned()
        .collect();
    if members.is_empty() {
        return None;
    }
    let mut combined = cg.combined.clone();
    combined.members = members;
    Some(CoupledGroup {
        base_choices: kept_bases,
        combined,
        ..cg.clone()
    })
}

fn discover_base_near_pairs<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    found: &mut Assembled<'_, '_, S>,
    base: &[(Footprint, Shape)],
    orders: &Orders,
) -> Result<Vec<sides::NearPair>, Error> {
    let found_near = crate::near_pairs(ctx.read, found, base, ctx.given.every, &orders.clustered)?;
    let spaces = sides::Spaces {
        tech: ctx.given.tech,
        spaced: &ctx.read.spaced,
        clustered: &orders.clustered,
        widths: &found.order_spaces.widths,
    };
    let mut near = sides::without_dominated(
        found_near,
        &found.footprints,
        &orders.opened.choice_bounds,
        &found.constraints.pinned,
        &spaces,
        &found.pad_sets.kind_pads,
    )?;
    if crate::stating_sides(ctx.read) {
        let held = crate::held_sides(ctx.read, found, base, &orders.clustered, &[])?;
        for pair in &mut near {
            let (place, _) = crate::side_key(ctx.read, found, base, pair)?;
            pair.stated = held.contains(&crate::key_of(pair, place));
        }
    }
    Ok(near)
}

struct BaseNear {
    near: Vec<sides::NearPair>,
    near_guards: Vec<Option<String>>,
    read_bounds: crate::ReadBounds,
}

#[allow(clippy::too_many_arguments)]
fn collect_base_near_pairs<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    base: &[(Footprint, Shape)],
    orders: &Orders,
    combos: &ComboOutcome,
    joins: &SiteJoins,
    tokens: &CondJoinTokens,
    base_via_choice: &HashMap<&str, &str>,
    big: i128,
    room: bool,
) -> Result<BaseNear, Error> {
    let mut near = if ctx.given.every.is_empty() {
        Vec::new()
    } else {
        discover_base_near_pairs(ctx, &mut state.found, base, orders)?
    };
    if room {
        row_places::room_rules(
            &mut state.found.constraints,
            ctx.given.tech,
            ctx.placed,
            big,
        )?;
    } else {
        row_places::later(
            &mut state.found.constraints,
            ctx.given.tech,
            ctx.placed,
            &ctx.held_rows.row_names,
            big,
            false,
        )?;
    }
    let (_, read_bounds) = crate::bounds_by_option(&mut state.found, big)?;
    near.retain(|pair| {
        base_via_choice
            .get(pair.via.as_str())
            .is_none_or(|c| !combos.always_dropped_choices.contains(*c))
    });
    let mut near_guards: Vec<Option<String>> = near
        .iter()
        .map(|pair| {
            base_via_choice
                .get(pair.via.as_str())
                .and_then(|c| combos.base_keep_guard.get(*c).cloned())
        })
        .collect();
    if !joins.cond_joined.is_empty() && !ctx.given.every.is_empty() {
        tokens.remove(&mut state.found);
        let cond_near = discover_base_near_pairs(ctx, &mut state.found, base, orders)?;
        tokens.restore(&mut state.found);
        for pair in cond_near {
            if base_via_choice
                .get(pair.via.as_str())
                .is_some_and(|c| combos.always_dropped_choices.contains(*c))
            {
                continue;
            }
            let Some(other) = pair.other.as_ref() else {
                continue;
            };
            let key = (
                graph_rows::pair(&pair.via, other.object()),
                pair.layer.clone(),
            );
            let Some(cj) = joins.cond_joined.get(&key) else {
                continue;
            };
            let mut g = cj.g_disjoint.clone();
            if let Some(g_keep) = base_via_choice
                .get(pair.via.as_str())
                .and_then(|c| combos.base_keep_guard.get(*c))
            {
                g = both(
                    &mut state.found.constraints,
                    &mut state.ordering.boths,
                    &g,
                    g_keep,
                    std::slice::from_ref(&cj.site),
                )?;
            }
            near.push(pair);
            near_guards.push(Some(g));
        }
    }
    Ok(BaseNear {
        near,
        near_guards,
        read_bounds,
    })
}

#[allow(clippy::too_many_arguments)]
fn append_local_near_pairs<S: Solver + Clone>(
    n: usize,
    l: &Local<S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    joins: &SiteJoins,
    cross_runs: &CrossRunJoins<'_>,
    base_via_choice: &HashMap<&str, &str>,
    priv_via_choice: &HashMap<&str, &str>,
    near: &mut Vec<sides::NearPair>,
    near_guards: &mut Vec<Option<String>>,
    local_near_indices: &mut HashMap<(usize, usize), usize>,
) -> Result<(), Error> {
    for (j, local_near) in l.near.iter().enumerate() {
        let base_choice = base_via_choice.get(local_near.pair.via.as_str()).copied();
        if base_choice.is_some_and(|c| combos.always_dropped_choices.contains(c)) {
            continue;
        }
        let priv_choice = priv_via_choice.get(local_near.pair.via.as_str()).copied();
        if priv_choice.is_some_and(|c| combos.always_dropped_priv_choices.contains(c)) {
            continue;
        }
        let mut g_lits = vec![l.guard.clone()];
        if let Some(g_keep) = base_choice.and_then(|c| combos.base_keep_guard.get(c)) {
            g_lits.push(g_keep.clone());
        }
        if let Some(g_keep) = priv_choice.and_then(|c| combos.priv_keep_guard.get(c)) {
            g_lits.push(g_keep.clone());
        }
        if let Some(other) = local_near.pair.other.as_ref() {
            let p = graph_rows::pair(&local_near.pair.via, other.object());
            if joins
                .always_joined
                .get(&p)
                .is_some_and(|ls| ls.contains(&local_near.pair.layer))
                || cross_runs
                    .priv_always_joined
                    .get(&n)
                    .is_some_and(|s| s.contains(&(p.clone(), local_near.pair.layer.clone())))
            {
                continue;
            }
            if let Some(cj) = joins
                .cond_joined
                .get(&(p.clone(), local_near.pair.layer.clone()))
                && !cj.join_alts.contains(&n)
            {
                for (&o, lit) in cj.orbit_not_joined.iter() {
                    if o != l.orbit {
                        g_lits.push(lit.clone());
                    }
                }
            }
            if let Some(extra) =
                cross_runs
                    .priv_cond_joined
                    .get(&(n, p, local_near.pair.layer.clone()))
            {
                g_lits.extend(extra.iter().cloned());
            }
        }
        let g_near = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &g_lits,
            "local near pair guard",
            std::slice::from_ref(&l.choice[0].0),
        )?;
        local_near_indices.insert((n, j), near.len());
        near.push(local_near.pair.clone());
        near_guards.push(Some(g_near));
    }
    Ok(())
}

struct MergedCutInputs {
    choices: Vec<CutChoice>,
    guard_of: Ordered<String, String>,
    option_rows: OptionRows,
    guarded_barred: Vec<(String, Pick, String)>,
    coupled: Vec<CoupledGroup>,
    single_all: BTreeSet<String>,
    edges: Ordered<String, Vec<String>>,
    ordered: graph_rust_proto::ledare::routing::Graph,
    local_near_indices: HashMap<(usize, usize), usize>,
}

/// Rewrites one `GuardedSiteChoice` against dropped/conditionally-dropped base
/// and private cut choices, preserving `Way::One` nonrectangular site choices
/// whenever their cut choice collapses to single-cut.
fn append_reconciled_site_choice<S: Solver + Clone>(
    sc: &GuardedSiteChoice,
    local_guard: Option<&str>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    reconciled: &Reconciled,
    out: &mut Vec<GuardedSiteChoice>,
) -> Result<(), Error> {
    let mut kept_pick: Pick = Vec::with_capacity(sc.pick.len());
    let mut guard_lits: Vec<String> = sc.guard.iter().cloned().collect();
    for (name, k) in &sc.pick {
        if combos.always_dropped_choices.contains(name) {
            if reconciled.base_one_index.get(name.as_str()) != Some(k) {
                return Ok(());
            }
        } else if combos.always_dropped_priv_choices.contains(name) {
            if reconciled.priv_one_index.get(name.as_str()) != Some(k) {
                return Ok(());
            }
            if let Some(lg) = local_guard {
                guard_lits.push(lg.to_string());
            }
        } else {
            kept_pick.push((name.clone(), *k));
        }
    }
    let combined_guard = if guard_lits.is_empty() {
        None
    } else {
        Some(state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &guard_lits,
            "site choice guard",
            &sc.names,
        )?)
    };
    let mut primary = sc.clone();
    primary.pick = kept_pick.clone();
    primary.guard = combined_guard.clone();
    out.push(primary);

    // If a surviving single-choice `Way::One` pick can be conditionally dropped
    // (either via `base_keep_guard == 0` or `priv_drop_combo_lits == 1`), its
    // cut-choice option binary becomes 0 in the dropped branch; add a companion
    // site choice guarded by the drop condition so containment still holds.
    if let [(choice_name, k)] = kept_pick.as_slice() {
        if reconciled.base_one_index.get(choice_name.as_str()) == Some(k)
            && let Some(g_keep) = combos.base_keep_guard.get(choice_name.as_str())
        {
            let not_keep = state.guards.not_lit(
                &mut state.found.constraints,
                g_keep,
                "dropped base cut-choice site guard",
                &sc.names,
            )?;
            let mut lits = guard_lits.clone();
            lits.push(not_keep);
            let drop_guard = state.guards.and_lits(
                &mut state.found.constraints,
                &mut state.ordering.boths,
                &lits,
                "dropped base cut-choice site guard",
                &sc.names,
            )?;
            let mut companion = sc.clone();
            companion.pick.clear();
            companion.guard = Some(drop_guard);
            companion.name = format!("{}.drop", sc.name);
            out.push(companion);
        } else if reconciled.priv_one_index.get(choice_name.as_str()) == Some(k)
            && let Some(drop_lits) = combos.priv_drop_combo_lits.get(choice_name.as_str())
        {
            for (idx, drop_lit) in drop_lits.iter().enumerate() {
                let mut lits = guard_lits.clone();
                if let Some(lg) = local_guard {
                    lits.push(lg.to_string());
                }
                lits.push(drop_lit.clone());
                let drop_guard = state.guards.and_lits(
                    &mut state.found.constraints,
                    &mut state.ordering.boths,
                    &lits,
                    "dropped private cut-choice site guard",
                    &sc.names,
                )?;
                let mut companion = sc.clone();
                companion.pick.clear();
                companion.guard = Some(drop_guard);
                companion.name = format!("{}.drop.{idx}", sc.name);
                out.push(companion);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn merge_live_local_choices<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    reconciled: &mut Reconciled,
    joins: &SiteJoins,
    cross_runs: &CrossRunJoins<'_>,
    base_via_choice: &HashMap<&str, &str>,
    near: &mut Vec<sides::NearPair>,
    near_guards: &mut Vec<Option<String>>,
) -> Result<MergedCutInputs, Error> {
    let mut choices: Vec<CutChoice> = ctx
        .given
        .every
        .iter()
        .filter(|c| !combos.always_dropped_choices.contains(&c.name))
        .map(
            |c| match reconciled.always_narrowed_choices.get(c.name.as_str()) {
                Some(lost) => narrow_cut_choice(c, lost),
                None => c.clone(),
            },
        )
        .collect();
    let mut guard_of: Ordered<String, String> = Ordered::new();
    for (bc_name, g_keep) in combos.base_keep_guard.iter() {
        guard_of.insert(bc_name.clone(), g_keep.clone());
    }
    let mut option_rows: OptionRows = state.found.option_rows.clone();
    option_rows.joint.retain(|(pick, _)| {
        !pick
            .iter()
            .any(|(name, _)| combos.always_dropped_choices.contains(name))
    });
    option_rows.barred.retain(|(pick, _)| {
        !pick
            .iter()
            .any(|(name, _)| combos.always_dropped_choices.contains(name))
    });
    let base_site_choices = std::mem::take(&mut option_rows.site_choices);
    for sc in base_site_choices {
        append_reconciled_site_choice(
            &sc,
            None,
            state,
            combos,
            reconciled,
            &mut option_rows.site_choices,
        )?;
    }
    for (g, pick, diffs) in &reconciled.guarded_joint {
        if let [(bc_name, k)] = pick.as_slice()
            && combos.always_dropped_choices.contains(bc_name)
            && reconciled.base_one_index.get(bc_name.as_str()) == Some(k)
        {
            for d in diffs {
                add_guarded_wide_row(&mut state.found.constraints, g, false, d)?;
            }
        }
    }
    reconciled.guarded_joint.retain(|(_, pick, _)| {
        !pick
            .iter()
            .any(|(name, _)| combos.always_dropped_choices.contains(name))
    });
    let mut guarded_barred: Vec<(String, Pick, String)> =
        std::mem::take(&mut reconciled.partial_guarded_barred)
            .into_iter()
            .filter(|(_, pick, _)| {
                !pick
                    .iter()
                    .any(|(name, _)| combos.always_dropped_choices.contains(name))
            })
            .collect();
    let always_dropped_vias: BTreeSet<&str> = ctx
        .given
        .every
        .iter()
        .filter(|bc| combos.always_dropped_choices.contains(&bc.name))
        .flat_map(|bc| bc.members.iter().map(|(v, _)| v.as_str()))
        .collect();
    let mut coupled: Vec<CoupledGroup> = Vec::new();
    let mut single_all: BTreeSet<String> = single_vias(&ctx.given.base.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut edges = state.found.pad_sets.edge_vars.clone();
    let mut ordered = ctx.read.graph.clone();
    let mut local_near_indices: HashMap<(usize, usize), usize> = HashMap::new();
    for &n in ctx.live {
        let l = &ctx.locals[n];
        let mut priv_via_choice: HashMap<&str, &str> = HashMap::new();
        for c in &l.choices {
            for (v, _) in &c.members {
                priv_via_choice.insert(v.as_str(), c.name.as_str());
            }
            if combos.always_dropped_priv_choices.contains(&c.name) {
                continue;
            }
            let g_c = combos
                .priv_keep_guard
                .get(c.name.as_str())
                .cloned()
                .unwrap_or_else(|| l.guard.clone());
            guard_of.insert(c.name.clone(), g_c);
            choices.push(c.every_way());
        }
        for cg in &l.coupled {
            if let Some(filtered) = filter_coupled_group(
                cg,
                &combos.always_dropped_choices,
                &combos.always_dropped_priv_choices,
                &always_dropped_vias,
            ) {
                coupled.push(filtered);
            }
        }
        single_all.extend(l.stated.iter().cloned());
        for (name, options) in l.option_rows.by.iter() {
            if !combos.always_dropped_priv_choices.contains(name) {
                option_rows.by.insert(name.clone(), options.clone());
            }
        }
        for (name, dropped) in l.option_rows.dropped.iter() {
            if !combos.always_dropped_priv_choices.contains(name) {
                option_rows.dropped.insert(name.clone(), dropped.clone());
            }
        }
        option_rows.joint.extend(
            l.option_rows
                .joint
                .iter()
                .filter(|(pick, _)| {
                    !pick
                        .iter()
                        .any(|(name, _)| combos.always_dropped_priv_choices.contains(name))
                })
                .cloned(),
        );
        option_rows.barred.extend(
            l.option_rows
                .barred
                .iter()
                .filter(|(pick, _)| {
                    !pick
                        .iter()
                        .any(|(name, _)| combos.always_dropped_priv_choices.contains(name))
                })
                .cloned(),
        );
        for sc in &l.option_rows.site_choices {
            append_reconciled_site_choice(
                sc,
                Some(l.guard.as_str()),
                state,
                combos,
                reconciled,
                &mut option_rows.site_choices,
            )?;
        }
        guarded_barred.extend(
            l.guarded_barred
                .iter()
                .filter(|(_, pick, _)| {
                    !pick.iter().any(|(name, _)| {
                        combos.always_dropped_choices.contains(name)
                            || combos.always_dropped_priv_choices.contains(name)
                    }) && !matches!(
                        pick.as_slice(),
                        [(name, _)] if reconciled.reconciled_partial_choices.contains(name)
                    )
                })
                .cloned(),
        );
        for (via, vars) in l.edge_vars.iter() {
            edges.insert(via.clone(), vars.clone());
        }
        append_local_near_pairs(
            n,
            l,
            state,
            combos,
            joins,
            cross_runs,
            base_via_choice,
            &priv_via_choice,
            near,
            near_guards,
            &mut local_near_indices,
        )?;
        for (site, alternative) in &l.choice {
            let s = &ctx.given.sites.graph.sites[ctx.given.sites.place(site).expect("a site")];
            let a = s
                .alternatives
                .iter()
                .find(|a| &a.name == alternative)
                .expect("an alternative");
            ordered.nodes.extend(a.nodes.iter().cloned());
        }
    }
    Ok(MergedCutInputs {
        choices,
        guard_of,
        option_rows,
        guarded_barred,
        coupled,
        single_all,
        edges,
        ordered,
        local_near_indices,
    })
}

/// Assemble base and site-local near pairs, cut choices, option rows, and the
/// guarded cut-choice objective + tie-breakers (`choose_cuts_guarded`).
#[allow(clippy::too_many_arguments)]
pub(super) fn assemble_cut_choices<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    orders: &Orders,
    combos: &ComboOutcome,
    reconciled: &mut Reconciled,
    keep_off: &KeepOffState<S>,
    joins: &SiteJoins,
    tokens: &CondJoinTokens,
    cross_runs: &CrossRunJoins<'_>,
    big: i128,
    room: bool,
) -> Result<AssembledChoices, Error> {
    let base = crate::base_footprints(ctx.read, ctx.held_rows, &state.found);
    let mut base_via_choice: HashMap<&str, &str> = HashMap::new();
    for bc in ctx.given.every {
        for (v, _) in &bc.members {
            base_via_choice.insert(v.as_str(), bc.name.as_str());
        }
    }
    let BaseNear {
        mut near,
        mut near_guards,
        read_bounds,
    } = collect_base_near_pairs(
        ctx,
        state,
        &base,
        orders,
        combos,
        joins,
        tokens,
        &base_via_choice,
        big,
        room,
    )?;
    let base_near = near.len();
    let merged = merge_live_local_choices(
        ctx,
        state,
        combos,
        reconciled,
        joins,
        cross_runs,
        &base_via_choice,
        &mut near,
        &mut near_guards,
    )?;
    let mut orbit_live: HashMap<usize, usize> = HashMap::new();
    for &n in ctx.live {
        *orbit_live.entry(ctx.locals[n].orbit).or_insert(0) += 1;
    }
    let mut decision = choose_cuts_guarded(
        &mut state.found.constraints,
        &merged.ordered,
        &merged.choices,
        &merged.option_rows,
        &merged.edges,
        &near,
        big,
        &Guards {
            choices: Some(&merged.guard_of),
            near: &near_guards,
            single: Some(&merged.single_all),
            guarded_joint: &reconciled.guarded_joint,
            guarded_barred: &merged.guarded_barred,
            coupled: &merged.coupled,
            orbit_live: Some(&orbit_live),
        },
    )?;
    let (preference, site_ties) = tiers(ctx.given.sites, &decision.preference);
    decision.preference = preference;
    let mut ties = site_ties;
    ties.extend(decision.ties.iter().cloned());
    ties.extend(state.ordering.ties.iter().cloned());
    ties.extend(keep_off.kept.binaries.iter().cloned());
    decision.ties = ties;
    Ok(AssembledChoices {
        base,
        read_bounds,
        near,
        near_guards,
        base_near,
        local_near_indices: merged.local_near_indices,
        choices: merged.choices,
        decision,
    })
}

/// Replace constituent base and private cut choices with their combined
/// `CutChoice` for every active [`CoupledGroup`], remapping `chosen` to the
/// matching cut way in the combined choice's expanded options so `draw_pass`
/// and `levels_at` see the same grouping as the materialized plain graph.
pub fn merge_coupled_choices(
    choices: &mut Vec<CutChoice>,
    chosen: &mut Ordered<String, usize>,
    coupled: &[CoupledGroup],
) {
    if coupled.is_empty() {
        return;
    }
    let mut via_order_owned: HashMap<String, usize> = HashMap::new();
    for c in choices.iter() {
        for (v, _) in &c.members {
            let next = via_order_owned.len();
            via_order_owned.entry(v.clone()).or_insert(next);
        }
    }
    let via_order: HashMap<&str, usize> = via_order_owned
        .iter()
        .map(|(k, &v)| (k.as_str(), v))
        .collect();
    let mut seen = vec![false; coupled.len()];
    for start in 0..coupled.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut indices = Vec::new();
        while let Some(u) = stack.pop() {
            indices.push(u);
            for v in 0..coupled.len() {
                if seen[v] {
                    continue;
                }
                if coupled[u]
                    .base_choices
                    .iter()
                    .any(|b| coupled[v].base_choices.contains(b))
                {
                    seen[v] = true;
                    stack.push(v);
                }
            }
        }
        indices.sort_unstable();
        let component: Vec<&CoupledGroup> = indices.iter().map(|&i| &coupled[i]).collect();
        let merged = merge_coupled_component(&component, &via_order);
        let target_vias: BTreeSet<&str> = merged.members.iter().map(|(v, _)| v.as_str()).collect();
        let mut target_names: BTreeSet<&str> = BTreeSet::new();
        for cg in &component {
            target_names.extend(cg.base_choices.iter().map(String::as_str));
            if let Some(p) = &cg.priv_choice {
                target_names.insert(p.as_str());
            }
        }
        let mut removed: Vec<CutChoice> = Vec::new();
        let mut kept: Vec<CutChoice> = Vec::with_capacity(choices.len());
        for c in choices.drain(..) {
            let hit = target_names.contains(c.name.as_str())
                || c.members
                    .iter()
                    .any(|(v, _)| target_vias.contains(v.as_str()));
            if hit {
                removed.push(c);
            } else {
                kept.push(c);
            }
        }
        *choices = kept;
        let solved_way = removed.iter().find_map(|c| {
            let k = *chosen.get(c.name.as_str())?;
            let expanded = c.every_way();
            expanded.options.get(k).map(|o| results::way(o))
        });
        let removed_names: HashSet<String> = removed.into_iter().map(|c| c.name).collect();
        let mut next_chosen: Ordered<String, usize> = Ordered::new();
        for (name, k) in chosen.iter() {
            if !removed_names.contains(name) {
                next_chosen.insert(name.clone(), *k);
            }
        }
        if let Some(w) = solved_way {
            let expanded = merged.every_way();
            let k_comb = expanded
                .options
                .iter()
                .position(|opt| results::way(opt) == w)
                .unwrap_or(0);
            next_chosen.insert(merged.name.clone(), k_comb);
        }
        *chosen = next_chosen;
        choices.push(merged);
    }
}

#[cfg(test)]
#[path = "choices_tests.rs"]
mod tests;
