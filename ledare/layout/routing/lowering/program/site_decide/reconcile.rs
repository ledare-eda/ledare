// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reconciling base cut choices and `$pad.*`/`$room.*` edge variables across
//! live site alternatives: partially dropped base choices, multi-orbit edge
//! overrides, relaxing and rebounding `" by its cuts"` constraints, pinning
//! dropped edge variables (collapsing replaced fixed-footprint pads), and
//! enforcing `width` consumption across site alternatives.

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, row};
use exact::Ordered;
use metric::Solver;
use placing::Wide;
use results::CutChoice;
use via_rows::{OptionRows, Pick};

use super::combinations::{Combination, ComboCache, ComboOutcome};
use super::guards::{add_guarded_wide_row, edge_var_of, enumerate_touching_states, via_layer_of};
use super::{Context, State};
use crate::Error;
use crate::site_locals::{Local, Uncond};

/// Outputs of base-choice and edge-variable reconciliation needed by later
/// ordering, choice-assembly, and projection passes.
pub(super) struct Reconciled {
    pub(super) guarded_joint: Vec<(String, Pick, Vec<Wide>)>,
    pub(super) partial_guarded_barred: Vec<(String, Pick, String)>,
    pub(super) reconciled_partial_choices: BTreeSet<String>,
    pub(super) always_narrowed_choices: Ordered<String, BTreeSet<(String, String)>>,
    pub(super) overridden_vias: Ordered<(String, String), BTreeSet<usize>>,
    pub(super) base_one_index: HashMap<String, usize>,
    pub(super) priv_one_index: HashMap<String, usize>,
    pub(super) combined: Ordered<String, Vec<usize>>,
    pub(super) combo_cache: ComboCache,
}

/// Narrow `bc` by dropping any `(via, cut)` pair in `lost`, rebuilding its
/// options over the surviving cut layers.
pub(super) fn narrow_cut_choice(bc: &CutChoice, lost: &BTreeSet<(String, String)>) -> CutChoice {
    let members: Vec<(String, BTreeSet<String>)> = bc
        .members
        .iter()
        .filter_map(|(v, cs)| {
            let kept: BTreeSet<String> = cs
                .iter()
                .filter(|cut| !lost.contains(&(v.clone(), (*cut).clone())))
                .cloned()
                .collect();
            (!kept.is_empty()).then(|| (v.clone(), kept))
        })
        .collect();
    if members.is_empty() {
        return bc.clone();
    }
    let cuts: BTreeSet<String> = members
        .iter()
        .flat_map(|(_, cs)| cs.iter().cloned())
        .collect();
    let options: Vec<Vec<(String, results::Way)>> = bc
        .options
        .iter()
        .map(|opt| {
            let w = results::way(opt);
            cuts.iter().map(|cut| (cut.clone(), w)).collect()
        })
        .collect();
    CutChoice {
        members,
        options,
        ..bc.clone()
    }
}

fn snapshot_base_one_diffs(
    every: &[CutChoice],
    option_rows: &OptionRows,
) -> (HashMap<String, Vec<Wide>>, HashMap<String, usize>) {
    let mut base_one_edge_diffs: HashMap<String, Vec<Wide>> = HashMap::new();
    let mut base_one_index: HashMap<String, usize> = HashMap::new();
    for bc in every {
        if let Some(k_one) = bc
            .options
            .iter()
            .position(|o| results::way(o) == results::Way::One)
        {
            base_one_index.insert(bc.name.clone(), k_one);
            if let Some(slot) = option_rows
                .by
                .get(bc.name.as_str())
                .and_then(|opts| opts.get(k_one))
            {
                let diffs: Vec<Wide> = slot
                    .iter()
                    .filter(|d| edge_var_of(d).is_some())
                    .cloned()
                    .collect();
                base_one_edge_diffs.insert(bc.name.clone(), diffs);
            }
        }
    }
    (base_one_edge_diffs, base_one_index)
}

fn collect_replaced_pad_layers<S: Solver + Clone>(
    ctx: &Context<'_, S>,
) -> HashMap<(String, String), BTreeSet<usize>> {
    let mut repl_alts: HashMap<(String, String), BTreeSet<usize>> = HashMap::new();
    for &n in ctx.live {
        let l = &ctx.locals[n];
        for f in &l.footprints {
            if l.changed_base_vias.contains(&f.owner)
                && !f.x0.variable.starts_with("$pad.")
                && !f.x0.variable.starts_with("$room.")
                && !f.y0.variable.starts_with("$pad.")
                && !f.y0.variable.starts_with("$room.")
            {
                repl_alts
                    .entry((f.owner.clone(), f.layer.clone()))
                    .or_default()
                    .insert(n);
            }
        }
    }
    repl_alts
}

fn record_slot_evs(
    slots: &[Vec<Wide>],
    uncond: &Uncond,
    modified_evs: &mut BTreeSet<String>,
    ev_vls: &mut BTreeSet<(String, String)>,
) {
    for slot in slots {
        for d in slot {
            if let Some(ev) = edge_var_of(d) {
                if uncond.variables.contains(ev) {
                    modified_evs.insert(ev.to_string());
                }
                if let Some(vl) = via_layer_of(ev) {
                    ev_vls.insert(vl);
                }
            }
        }
    }
}

fn relax_by_cuts<S: Solver + Clone>(
    state: &mut State<'_, '_, S>,
    evs: &BTreeSet<String>,
) -> Result<(), Error> {
    let drop_stale = |a: &str, b: &str, reason: &str| {
        reason.ends_with(" by its cuts") && (evs.contains(a) || evs.contains(b))
    };
    state.found.constraints.relax_edges(drop_stale)?;
    state.frozen.relax_edges(drop_stale)?;
    Ok(())
}

fn find_joint_partial_orbits<S: Solver + Clone>(
    bc: &CutChoice,
    locals: &[Local<S>],
    combos: &ComboOutcome,
) -> BTreeSet<usize> {
    let mut orbits: BTreeSet<usize> = BTreeSet::new();
    for (combo, cuts_map) in &combos.joint_dropped_cuts {
        let fully_dropped = combos
            .joint_dropped_choices
            .iter()
            .any(|(c, names)| c == combo && names.contains(&bc.name));
        if !fully_dropped
            && bc.members.iter().any(|(v, cs)| {
                cuts_map.get(v.as_str()).is_some_and(|lost| {
                    cs.intersection(lost).any(|cut| {
                        !combo.iter().any(|&n| {
                            locals[n]
                                .dropped_base_cuts
                                .get(v.as_str())
                                .is_some_and(|s| s.contains(cut))
                        })
                    })
                })
            })
        {
            for &n in combo {
                orbits.insert(locals[n].orbit);
            }
        }
    }
    orbits
}

#[allow(clippy::type_complexity)]
fn collect_extra_touching_for_choice<S: Solver + Clone>(
    bc: &CutChoice,
    ctx: &Context<'_, S>,
    partial_alts: &BTreeSet<usize>,
) -> (
    BTreeSet<usize>,
    HashMap<usize, Vec<Vec<Wide>>>,
    HashMap<usize, Ordered<usize, String>>,
) {
    let mut extra_touching: BTreeSet<usize> = BTreeSet::new();
    let mut extra_joint_by_alt: HashMap<usize, Vec<Vec<Wide>>> = HashMap::new();
    let mut extra_barred_by_alt: HashMap<usize, Ordered<usize, String>> = HashMap::new();
    for &n in ctx.live {
        if partial_alts.contains(&n) {
            continue;
        }
        for (_, pick, diffs) in &ctx.locals[n].guarded_joint {
            if let [(bn, k)] = pick.as_slice()
                && bn == &bc.name
            {
                extra_touching.insert(n);
                let slots = extra_joint_by_alt
                    .entry(n)
                    .or_insert_with(|| vec![Vec::new(); bc.options.len()]);
                if let Some(slot) = slots.get_mut(*k) {
                    slot.extend(diffs.iter().cloned());
                }
            }
        }
        for (_, pick, why) in &ctx.locals[n].guarded_barred {
            if let [(bn, k)] = pick.as_slice()
                && bn == &bc.name
            {
                extra_touching.insert(n);
                extra_barred_by_alt
                    .entry(n)
                    .or_default()
                    .insert(*k, why.clone());
            }
        }
    }
    (extra_touching, extra_joint_by_alt, extra_barred_by_alt)
}

fn record_always_narrowed_cuts<S: Solver + Clone>(
    bc: &CutChoice,
    all_orbits: &[usize],
    ctx: &Context<'_, S>,
    always_narrowed_choices: &mut Ordered<String, BTreeSet<(String, String)>>,
) {
    for &o in all_orbits {
        let live_o: Vec<usize> = ctx
            .live
            .iter()
            .copied()
            .filter(|&m| ctx.locals[m].orbit == o)
            .collect();
        if live_o.is_empty() {
            continue;
        }
        for (v, cuts) in &bc.members {
            for cut in cuts {
                if live_o.iter().all(|&m| {
                    ctx.locals[m]
                        .dropped_base_cuts
                        .get(v.as_str())
                        .is_some_and(|lost| lost.contains(cut))
                }) {
                    always_narrowed_choices
                        .setdefault(bc.name.clone(), BTreeSet::new)
                        .insert((v.clone(), cut.clone()));
                }
            }
        }
    }
}

struct PartialScratch<'a> {
    base_one_edge_diffs: &'a HashMap<String, Vec<Wide>>,
    repl_alts: &'a HashMap<(String, String), BTreeSet<usize>>,
    guarded_joint: Vec<(String, Pick, Vec<Wide>)>,
    partial_guarded_barred: Vec<(String, Pick, String)>,
    reconciled_partial_choices: BTreeSet<String>,
    partial_modified_evs: BTreeSet<String>,
    partial_dropped_evs: Vec<(String, Wide)>,
    always_narrowed_choices: Ordered<String, BTreeSet<(String, String)>>,
    overridden_vias: Ordered<(String, String), BTreeSet<usize>>,
    combo_cache: ComboCache,
    combined: Ordered<String, Vec<usize>>,
}

impl PartialScratch<'_> {
    fn emit_partial_state_opts(
        &mut self,
        bc_name: &str,
        g: &str,
        by_slots: &[Vec<Wide>],
        dropped_map: Option<&Ordered<usize, String>>,
        fill_missing_alts: Option<&[usize]>,
        uncond: &Uncond,
    ) {
        for (k, slot) in by_slots.iter().enumerate() {
            let mut diffs = slot.clone();
            if let Some(active) = fill_missing_alts
                && let Some(one_diffs) = self.base_one_edge_diffs.get(bc_name)
            {
                let present: HashSet<&str> = slot.iter().filter_map(edge_var_of).collect();
                for d in one_diffs {
                    if let Some(ev) = edge_var_of(d)
                        && !present.contains(ev)
                        && uncond.variables.contains(ev)
                    {
                        let replaced = via_layer_of(ev).is_some_and(|vl| {
                            self.repl_alts
                                .get(&vl)
                                .is_some_and(|rs| active.iter().any(|a| rs.contains(a)))
                        });
                        let mut filled = d.clone();
                        if replaced {
                            filled.distance = 0;
                        }
                        diffs.push(filled);
                    }
                }
            }
            if !diffs.is_empty() {
                self.guarded_joint
                    .push((g.to_string(), vec![(bc_name.to_string(), k)], diffs));
            }
        }
        if let Some(dm) = dropped_map {
            for (&k, why) in dm.iter() {
                self.partial_guarded_barred.push((
                    g.to_string(),
                    vec![(bc_name.to_string(), k)],
                    why.clone(),
                ));
            }
        }
    }
}

fn reconcile_single_partial_choice<S: Solver + Clone>(
    bc: &CutChoice,
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    scratch: &mut PartialScratch<'_>,
) -> Result<(), Error> {
    let partial_alts: BTreeSet<usize> = ctx
        .live
        .iter()
        .copied()
        .filter(|&n| {
            ctx.locals[n]
                .partial_base_option_rows
                .contains_key(&bc.name)
        })
        .collect();
    let joint_partial_orbits = find_joint_partial_orbits(bc, ctx.locals, combos);
    if partial_alts.is_empty() && joint_partial_orbits.is_empty() {
        return Ok(());
    }
    scratch.reconciled_partial_choices.insert(bc.name.clone());
    let (extra_touching, extra_joint_by_alt, extra_barred_by_alt) =
        collect_extra_touching_for_choice(bc, ctx, &partial_alts);
    scratch
        .guarded_joint
        .retain(|(_, pick, _)| !matches!(pick.as_slice(), [(bn, _)] if bn == &bc.name));
    let mut touching: BTreeSet<usize> = partial_alts.union(&extra_touching).copied().collect();
    for &o in &joint_partial_orbits {
        for &n in ctx.live {
            if ctx.locals[n].orbit == o {
                touching.insert(n);
            }
        }
    }
    let all_orbits: Vec<usize> = touching
        .iter()
        .map(|&n| ctx.locals[n].orbit)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let orig_by = state
        .found
        .option_rows
        .by
        .get(bc.name.as_str())
        .cloned()
        .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
    let orig_dropped = state
        .found
        .option_rows
        .dropped
        .get(bc.name.as_str())
        .cloned()
        .unwrap_or_default();
    let mut all_ev_vls: BTreeSet<(String, String)> = BTreeSet::new();
    record_slot_evs(
        &orig_by,
        ctx.uncond,
        &mut scratch.partial_modified_evs,
        &mut all_ev_vls,
    );
    for &n in &partial_alts {
        if let Some(opts) = ctx.locals[n].partial_base_option_rows.get(bc.name.as_str()) {
            record_slot_evs(
                opts,
                ctx.uncond,
                &mut scratch.partial_modified_evs,
                &mut all_ev_vls,
            );
        }
    }
    for slots in extra_joint_by_alt.values() {
        record_slot_evs(
            slots,
            ctx.uncond,
            &mut scratch.partial_modified_evs,
            &mut all_ev_vls,
        );
    }
    for vl in all_ev_vls {
        scratch
            .overridden_vias
            .setdefault(vl, BTreeSet::new)
            .extend(touching.iter().copied());
    }
    record_always_narrowed_cuts(bc, &all_orbits, ctx, &mut scratch.always_narrowed_choices);

    let single_live_orbit_alt = if all_orbits.len() == 1 {
        let live_o: Vec<usize> = ctx
            .live
            .iter()
            .copied()
            .filter(|&m| ctx.locals[m].orbit == all_orbits[0])
            .collect();
        (live_o.len() == 1 && partial_alts.contains(&live_o[0])).then(|| live_o[0])
    } else {
        None
    };
    if let Some(n) = single_live_orbit_alt {
        let new_by = ctx.locals[n]
            .partial_base_option_rows
            .get(bc.name.as_str())
            .cloned()
            .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
        let new_evs: BTreeSet<String> = new_by
            .iter()
            .flat_map(|slot| slot.iter().filter_map(edge_var_of).map(str::to_string))
            .collect();
        state.found.option_rows.by.insert(bc.name.clone(), new_by);
        let dropped = ctx.locals[n]
            .partial_base_option_dropped
            .get(bc.name.as_str())
            .cloned()
            .unwrap_or_default();
        state
            .found
            .option_rows
            .dropped
            .insert(bc.name.clone(), dropped);
        if let Some(one_diffs) = scratch.base_one_edge_diffs.get(bc.name.as_str()) {
            for d in one_diffs {
                if let Some(ev) = edge_var_of(d)
                    && !new_evs.contains(ev)
                {
                    scratch
                        .partial_dropped_evs
                        .push((bc.name.clone(), d.clone()));
                }
            }
        }
        return Ok(());
    }

    state
        .found
        .option_rows
        .by
        .insert(bc.name.clone(), vec![Vec::new(); bc.options.len()]);
    state
        .found
        .option_rows
        .dropped
        .insert(bc.name.clone(), Ordered::new());
    let states = enumerate_touching_states(
        ctx,
        state,
        &all_orbits,
        &touching,
        256,
        "base choice partial-drop untouched-orbit indicator",
        "base choice partial-drop state",
        |_| {
            format!(
                "{}: too many orbits ({}) modifying partially dropped cuts",
                bc.name,
                all_orbits.len()
            )
        },
    )?;
    for st in states {
        match st.active.as_slice() {
            [] => scratch.emit_partial_state_opts(
                &bc.name,
                &st.lit,
                &orig_by,
                Some(&orig_dropped),
                None,
                ctx.uncond,
            ),
            [n] if partial_alts.contains(n) => {
                let new_by = ctx.locals[*n]
                    .partial_base_option_rows
                    .get(bc.name.as_str())
                    .cloned()
                    .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
                let new_dropped = ctx.locals[*n]
                    .partial_base_option_dropped
                    .get(bc.name.as_str());
                scratch.emit_partial_state_opts(
                    &bc.name,
                    &st.lit,
                    &new_by,
                    new_dropped,
                    Some(st.active.as_slice()),
                    ctx.uncond,
                );
            }
            [n] => {
                let mut merged_by = orig_by.clone();
                if let Some(extra_slots) = extra_joint_by_alt.get(n) {
                    for (k, extra_diffs) in extra_slots.iter().enumerate() {
                        if extra_diffs.is_empty() {
                            continue;
                        }
                        let ov_evs: HashSet<&str> =
                            extra_diffs.iter().filter_map(edge_var_of).collect();
                        if let Some(slot) = merged_by.get_mut(k) {
                            slot.retain(|d| edge_var_of(d).is_none_or(|ev| !ov_evs.contains(ev)));
                            slot.extend(extra_diffs.iter().cloned());
                        }
                    }
                }
                let mut merged_dropped = orig_dropped.clone();
                if let Some(extra_bar) = extra_barred_by_alt.get(n) {
                    for (&k, why) in extra_bar.iter() {
                        merged_dropped.insert(k, why.clone());
                    }
                }
                scratch.emit_partial_state_opts(
                    &bc.name,
                    &st.lit,
                    &merged_by,
                    Some(&merged_dropped),
                    None,
                    ctx.uncond,
                );
            }
            _ => match scratch.combo_cache.get_or_build(ctx, &st.active)? {
                None => {
                    state.found.constraints.add_row(row(
                        vec![(st.lit, 1)],
                        0,
                        Some(0),
                        &format!(
                            "{}: co-active site overrides on partially dropped cuts conflict",
                            bc.name
                        ),
                        &st.names,
                        "",
                        "",
                    )?);
                }
                Some(Combination {
                    option_rows: combo_opts,
                    ..
                }) => {
                    let combo_by = combo_opts.by.get(bc.name.as_str()).cloned();
                    let combo_dropped = combo_opts.dropped.get(bc.name.as_str()).cloned();
                    scratch.combined.insert(st.lit.clone(), st.active.clone());
                    if let Some(combo_by) = combo_by {
                        scratch.emit_partial_state_opts(
                            &bc.name,
                            &st.lit,
                            &combo_by,
                            combo_dropped.as_ref(),
                            Some(st.active.as_slice()),
                            ctx.uncond,
                        );
                    }
                }
            },
        }
    }
    Ok(())
}

fn reconcile_overridden_edges<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    overridden: &Ordered<(String, usize, String), BTreeSet<usize>>,
    base_one_index: &HashMap<String, usize>,
    guard_to_local: &HashMap<String, usize>,
    scratch: &mut PartialScratch<'_>,
) -> Result<BTreeSet<(String, String)>, Error> {
    let mut overridden_dropped_one: BTreeSet<(String, String)> = BTreeSet::new();
    for ((base_name, k, ev), edge_touching) in overridden.iter() {
        if scratch.reconciled_partial_choices.contains(base_name) {
            continue;
        }
        if combos.always_dropped_choices.contains(base_name) {
            if base_one_index.get(base_name.as_str()) != Some(k) {
                continue;
            }
            overridden_dropped_one.insert((base_name.clone(), ev.clone()));
        }
        let touching = via_layer_of(ev)
            .and_then(|vl| scratch.overridden_vias.get(&vl))
            .unwrap_or(edge_touching)
            .clone();
        let Some(base_slot) = state
            .found
            .option_rows
            .by
            .get_mut(base_name.as_str())
            .and_then(|opts| opts.get_mut(*k))
        else {
            continue;
        };
        let mut moved: Vec<Wide> = Vec::new();
        let mut kept: Vec<Wide> = Vec::with_capacity(base_slot.len());
        for d in base_slot.drain(..) {
            if edge_var_of(&d) == Some(ev.as_str()) {
                moved.push(d);
            } else {
                kept.push(d);
            }
        }
        *base_slot = kept;
        if moved.is_empty() {
            continue;
        }
        let orbits: Vec<usize> = touching
            .iter()
            .map(|&n| ctx.locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if orbits.len() == 1 {
            for &m in ctx.live {
                if ctx.locals[m].orbit == orbits[0] && !edge_touching.contains(&m) {
                    scratch.guarded_joint.push((
                        ctx.locals[m].guard.clone(),
                        vec![(base_name.clone(), *k)],
                        moved.clone(),
                    ));
                }
            }
            continue;
        }
        let mut single_ev: HashMap<usize, Vec<Wide>> = HashMap::new();
        for (g, pick, diffs) in scratch.guarded_joint.iter_mut() {
            if let [(bn, pk)] = pick.as_slice()
                && bn == base_name
                && pk == k
                && let Some(&n) = guard_to_local.get(g.as_str())
                && touching.contains(&n)
            {
                let mut pulled: Vec<Wide> = Vec::new();
                let mut rest: Vec<Wide> = Vec::with_capacity(diffs.len());
                for d in diffs.drain(..) {
                    if edge_var_of(&d) == Some(ev.as_str()) {
                        pulled.push(d);
                    } else {
                        rest.push(d);
                    }
                }
                *diffs = rest;
                if !pulled.is_empty() {
                    single_ev.entry(n).or_default().extend(pulled);
                }
            }
        }
        scratch
            .guarded_joint
            .retain(|(_, _, diffs)| !diffs.is_empty());
        let states = enumerate_touching_states(
            ctx,
            state,
            &orbits,
            &touching,
            256,
            "base via override untouched-orbit indicator",
            "base via override state",
            |_| {
                format!(
                    "{base_name}: too many orbits ({}) overriding {ev}",
                    orbits.len()
                )
            },
        )?;
        for st in states {
            match st.active.as_slice() {
                [] => {
                    scratch.guarded_joint.push((
                        st.lit,
                        vec![(base_name.clone(), *k)],
                        moved.clone(),
                    ));
                }
                [n] => {
                    let diffs = single_ev.get(n).unwrap_or(&moved);
                    scratch.guarded_joint.push((
                        st.lit,
                        vec![(base_name.clone(), *k)],
                        diffs.clone(),
                    ));
                }
                _ => match scratch.combo_cache.get_or_build(ctx, &st.active)? {
                    None => {
                        state.found.constraints.add_row(row(
                            vec![(st.lit, 1)],
                            0,
                            Some(0),
                            &format!("{base_name}: co-active site overrides on {ev} conflict"),
                            &st.names,
                            "",
                            "",
                        )?);
                    }
                    Some(Combination {
                        option_rows: combo_opts,
                        ..
                    }) => {
                        let combo_diffs: Vec<Wide> = combo_opts
                            .by
                            .get(base_name.as_str())
                            .and_then(|o| o.get(*k))
                            .map(|slot| {
                                slot.iter()
                                    .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                                    .cloned()
                                    .collect()
                            })
                            .unwrap_or_default();
                        scratch.combined.insert(st.lit.clone(), st.active.clone());
                        if !combo_diffs.is_empty() {
                            scratch.guarded_joint.push((
                                st.lit,
                                vec![(base_name.clone(), *k)],
                                combo_diffs,
                            ));
                        }
                    }
                },
            }
        }
    }
    Ok(overridden_dropped_one)
}

fn relax_and_rebound_edges<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    guarded_joint: &[(String, Pick, Vec<Wide>)],
    overridden_evs: &BTreeSet<String>,
) -> Result<(), Error> {
    if overridden_evs.is_empty() {
        return Ok(());
    }
    relax_by_cuts(state, overridden_evs)?;
    for ev in overridden_evs {
        if !ctx.uncond.variables.contains(ev.as_str()) {
            continue;
        }
        let mut states_ev: Vec<Vec<Wide>> = Vec::new();
        for (_, opts) in state.found.option_rows.by.iter() {
            for slot in opts {
                let here: Vec<Wide> = slot
                    .iter()
                    .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                    .cloned()
                    .collect();
                if !here.is_empty() {
                    states_ev.push(here);
                }
            }
        }
        for (_, _, diffs) in guarded_joint {
            let here: Vec<Wide> = diffs
                .iter()
                .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                .cloned()
                .collect();
            if !here.is_empty() {
                states_ev.push(here);
            }
        }
        for d in via_rows::edge_bounds(&states_ev) {
            state
                .found
                .constraints
                .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
            state
                .frozen
                .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
        }
    }
    Ok(())
}

fn pin_edge_diff<S: Solver + Clone>(
    state: &mut State<'_, '_, S>,
    collapsed_evs: &BTreeSet<String>,
    d: &Wide,
) -> Result<(), Error> {
    let dist = if edge_var_of(d).is_some_and(|ev| collapsed_evs.contains(ev)) {
        0
    } else {
        d.distance
    };
    state
        .found
        .constraints
        .add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
    state
        .frozen
        .add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
    Ok(())
}

fn pin_base_dropped_edge_vars<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
    scratch: &PartialScratch<'_>,
    overridden_dropped_one: &BTreeSet<(String, String)>,
) -> Result<(), Error> {
    let mut always_replaced_pad_layers: BTreeSet<(String, String)> = BTreeSet::new();
    if !combos.always_dropped_choices.is_empty() || !scratch.partial_dropped_evs.is_empty() {
        for (vl, alts) in scratch.repl_alts {
            let orbits: BTreeSet<usize> = alts.iter().map(|&n| ctx.locals[n].orbit).collect();
            if orbits.iter().any(|&o| {
                ctx.live
                    .iter()
                    .filter(|&&m| ctx.locals[m].orbit == o)
                    .all(|m| alts.contains(m))
            }) {
                always_replaced_pad_layers.insert(vl.clone());
            }
        }
    }
    let mut collapsed_evs: BTreeSet<String> = BTreeSet::new();
    for bc_name in &combos.always_dropped_choices {
        if let Some(diffs) = scratch.base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                if let Some(ev) = edge_var_of(d)
                    && !overridden_dropped_one.contains(&(bc_name.clone(), ev.to_string()))
                    && via_layer_of(ev).is_some_and(|vl| always_replaced_pad_layers.contains(&vl))
                {
                    collapsed_evs.insert(ev.to_string());
                }
            }
        }
    }
    for (_, d) in &scratch.partial_dropped_evs {
        if let Some(ev) = edge_var_of(d)
            && via_layer_of(ev).is_some_and(|vl| always_replaced_pad_layers.contains(&vl))
        {
            collapsed_evs.insert(ev.to_string());
        }
    }
    if !collapsed_evs.is_empty() {
        relax_by_cuts(state, &collapsed_evs)?;
    }
    for bc_name in &combos.always_dropped_choices {
        if let Some(diffs) = scratch.base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                if !edge_var_of(d).is_some_and(|ev| {
                    overridden_dropped_one.contains(&(bc_name.clone(), ev.to_string()))
                }) {
                    pin_edge_diff(state, &collapsed_evs, d)?;
                }
            }
        }
    }
    for (_, d) in &scratch.partial_dropped_evs {
        pin_edge_diff(state, &collapsed_evs, d)?;
    }
    for (bc_name, g_keep) in combos.base_keep_guard.iter() {
        if let Some(diffs) = scratch.base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                add_guarded_wide_row(&mut state.found.constraints, g_keep, true, d)?;
            }
        }
    }
    Ok(())
}

fn pin_priv_dropped_edge_vars<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    constraints: &mut Constraints<S>,
    combos: &ComboOutcome,
) -> Result<HashMap<String, usize>, Error> {
    let mut priv_one_index: HashMap<String, usize> = HashMap::new();
    for &n in ctx.live {
        let l = &ctx.locals[n];
        for c in &l.choices {
            let expanded = c.every_way();
            let Some(k_one) = expanded
                .options
                .iter()
                .position(|o| results::way(o) == results::Way::One)
            else {
                continue;
            };
            priv_one_index.insert(c.name.clone(), k_one);
            let Some(slot) = l
                .option_rows
                .by
                .get(c.name.as_str())
                .and_then(|opts| opts.get(k_one))
            else {
                continue;
            };
            let one_diffs: Vec<&Wide> = slot.iter().filter(|d| edge_var_of(d).is_some()).collect();
            if combos.always_dropped_priv_choices.contains(&c.name) {
                for d in &one_diffs {
                    add_guarded_wide_row(constraints, &l.guard, false, d)?;
                }
            } else if let Some(drop_lits) = combos.priv_drop_combo_lits.get(c.name.as_str()) {
                for drop_lit in drop_lits {
                    for d in &one_diffs {
                        add_guarded_wide_row(constraints, drop_lit, false, d)?;
                    }
                }
            }
        }
    }
    Ok(priv_one_index)
}

/// Top-level entry point reconciling partial base drops, overridden base edge
/// variables, widened `edge_bounds`, and dropped edge-variable pinning before
/// keep-off and order discovery.
pub(super) fn reconcile_base_choices_and_edges<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &ComboOutcome,
) -> Result<Reconciled, Error> {
    let mut guarded_joint: Vec<(String, Pick, Vec<Wide>)> = Vec::new();
    let mut overridden: Ordered<(String, usize, String), BTreeSet<usize>> = Ordered::new();
    let mut overridden_vias: Ordered<(String, String), BTreeSet<usize>> = Ordered::new();
    for &n in ctx.live {
        guarded_joint.extend(ctx.locals[n].guarded_joint.iter().cloned());
        for (_, pick, diffs) in &ctx.locals[n].guarded_joint {
            if let [(base_name, k)] = pick.as_slice() {
                for d in diffs {
                    if let Some(ev) = edge_var_of(d) {
                        overridden
                            .setdefault((base_name.clone(), *k, ev.to_string()), BTreeSet::new)
                            .insert(n);
                        if let Some(vl) = via_layer_of(ev) {
                            overridden_vias.setdefault(vl, BTreeSet::new).insert(n);
                        }
                    }
                }
            }
        }
    }
    let guard_to_local: HashMap<String, usize> = ctx
        .live
        .iter()
        .map(|&n| (ctx.locals[n].guard.clone(), n))
        .collect();
    let (base_one_edge_diffs, base_one_index) =
        snapshot_base_one_diffs(ctx.given.every, &state.found.option_rows);
    let repl_alts = collect_replaced_pad_layers(ctx);
    let mut scratch = PartialScratch {
        base_one_edge_diffs: &base_one_edge_diffs,
        repl_alts: &repl_alts,
        guarded_joint,
        partial_guarded_barred: Vec::new(),
        reconciled_partial_choices: BTreeSet::new(),
        partial_modified_evs: BTreeSet::new(),
        partial_dropped_evs: Vec::new(),
        always_narrowed_choices: Ordered::new(),
        overridden_vias,
        combo_cache: ComboCache::default(),
        combined: Ordered::new(),
    };
    for bc in ctx.given.every {
        if !combos.always_dropped_choices.contains(&bc.name) {
            reconcile_single_partial_choice(bc, ctx, state, combos, &mut scratch)?;
        }
    }
    let overridden_dropped_one = reconcile_overridden_edges(
        ctx,
        state,
        combos,
        &overridden,
        &base_one_index,
        &guard_to_local,
        &mut scratch,
    )?;

    let mut overridden_evs: BTreeSet<String> = overridden
        .iter()
        .map(|((_, _, ev), _)| ev.clone())
        .collect();
    overridden_evs.extend(scratch.partial_modified_evs.iter().cloned());
    relax_and_rebound_edges(ctx, state, &scratch.guarded_joint, &overridden_evs)?;
    pin_base_dropped_edge_vars(ctx, state, combos, &scratch, &overridden_dropped_one)?;
    let priv_one_index = pin_priv_dropped_edge_vars(ctx, &mut state.found.constraints, combos)?;

    Ok(Reconciled {
        guarded_joint: scratch.guarded_joint,
        partial_guarded_barred: scratch.partial_guarded_barred,
        reconciled_partial_choices: scratch.reconciled_partial_choices,
        always_narrowed_choices: scratch.always_narrowed_choices,
        overridden_vias: scratch.overridden_vias,
        base_one_index,
        priv_one_index,
        combined: scratch.combined,
        combo_cache: scratch.combo_cache,
    })
}

/// Every authored `width` statement unused by `D_uncond` must be consumed by
/// at least one selected site alternative so `draw_pass`'s complete-graph
/// `widths::sized` check never refuses a Decide winner.
pub(super) fn check_unused_widths<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    let tech = ctx.given.tech;
    let base_widths = widths::used_names(&ctx.read.graph, &ctx.read.nets, tech);
    for w in &ctx.given.request.graph.widths {
        if base_widths.contains(&w.name) {
            continue;
        }
        let consumers: Vec<(String, i128)> = ctx
            .live
            .iter()
            .filter(|&&n| ctx.locals[n].widths_used.contains(&w.name))
            .map(|&n| (ctx.locals[n].guard.clone(), 1))
            .collect();
        if consumers.is_empty() {
            return Err(Error::Layout(widths::unused_message(w, tech)));
        }
        let site_names: Vec<String> = ctx
            .live
            .iter()
            .filter(|&&n| ctx.locals[n].widths_used.contains(&w.name))
            .map(|&n| ctx.locals[n].choice[0].0.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        constraints.add_row(row(
            consumers,
            1,
            None,
            &format!(
                "width {}: at least one site alternative carries a sized segment",
                w.name
            ),
            &site_names,
            "",
            "",
        )?);
    }
    Ok(())
}

#[cfg(test)]
#[path = "reconcile_tests.rs"]
mod tests;
