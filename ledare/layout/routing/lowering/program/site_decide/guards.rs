// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Guard-literal caching, orbit-state Cartesian enumeration, and guarded row
//! helpers shared across `site_decide`.

use std::collections::{BTreeSet, HashMap};

use constraints::{Constraints, Edge, row};
use exact::Ordered;
use metric::Solver;
use placing::Wide;

use super::{Context, State};
use crate::Error;
use crate::site_locals::{Local, Uncond};
use crate::site_symmetry::{OWN, both};

/// Deduplicating cache for boolean guard combinations (`OR` of alternatives,
/// `OR` of disjoint literals, and `AND` of literals).
#[derive(Default)]
pub(super) struct GuardCache {
    none: HashMap<Vec<usize>, String>,
    or: HashMap<Vec<String>, String>,
    and: HashMap<Vec<String>, String>,
    not: HashMap<String, String>,
    id: usize,
}

impl GuardCache {
    pub(super) fn or_alts<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        locals: &[Local<S>],
        alts: &[usize],
        reason: &str,
    ) -> Result<String, Error> {
        match alts {
            [] => unreachable!("or_alts requires at least one alternative"),
            [one] => Ok(locals[*one].guard.clone()),
            _ => {
                let key = alts.to_vec();
                if let Some(existing) = self.none.get(&key) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_none.{}", self.id);
                self.id += 1;
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(alts.len() + 1);
                terms.push((z.clone(), 1));
                for &m in alts {
                    terms.push((locals[m].guard.clone(), -1));
                }
                let names = vec![locals[alts[0]].choice[0].0.clone()];
                constraints.add_row(row(terms, 0, Some(0), reason, &names, "", "")?);
                self.none.insert(key, z.clone());
                Ok(z)
            }
        }
    }

    pub(super) fn or_disjoint<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        lits: &[String],
        reason: &str,
        names: &[String],
    ) -> Result<String, Error> {
        match lits {
            [] => unreachable!("or_disjoint requires at least one literal"),
            [one] => Ok(one.clone()),
            _ => {
                let key = lits.to_vec();
                if let Some(existing) = self.or.get(&key) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_or.{}", self.id);
                self.id += 1;
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
                terms.push((z.clone(), 1));
                for lit in lits {
                    terms.push((lit.clone(), -1));
                }
                constraints.add_row(row(terms, 0, Some(0), reason, names, "", "")?);
                self.or.insert(key, z.clone());
                Ok(z)
            }
        }
    }

    pub(super) fn and_lits<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        boths: &mut Ordered<(String, String), String>,
        lits: &[String],
        reason: &str,
        names: &[String],
    ) -> Result<String, Error> {
        let mut uniq: Vec<String> = Vec::with_capacity(lits.len());
        for lit in lits {
            if !uniq.contains(lit) {
                uniq.push(lit.clone());
            }
        }
        match uniq.as_slice() {
            [] => unreachable!("and_lits requires at least one literal"),
            [one] => Ok(one.clone()),
            [a, b] => both(constraints, boths, a, b, names),
            _ => {
                if let Some(existing) = self.and.get(&uniq) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_and.{}", self.id);
                self.id += 1;
                for lit in &uniq {
                    constraints.add_row(row(
                        vec![(lit.clone(), 1), (z.clone(), -1)],
                        0,
                        None,
                        &format!("{reason} upper bound"),
                        names,
                        "",
                        "",
                    )?);
                }
                let mut lower_terms: Vec<(String, i128)> = Vec::with_capacity(uniq.len() + 1);
                lower_terms.push((z.clone(), 1));
                for lit in &uniq {
                    lower_terms.push((lit.clone(), -1));
                }
                let cnt = i128::try_from(uniq.len()).expect("a count");
                constraints.add_row(row(
                    lower_terms,
                    1 - cnt,
                    None,
                    &format!("{reason} lower bound"),
                    names,
                    "",
                    "",
                )?);
                self.and.insert(uniq, z.clone());
                Ok(z)
            }
        }
    }

    pub(super) fn not_lit<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        lit: &str,
        reason: &str,
        names: &[String],
    ) -> Result<String, Error> {
        if let Some(existing) = self.not.get(lit) {
            return Ok(existing.clone());
        }
        let z = format!("{OWN}ov_not.{}", self.id);
        self.id += 1;
        constraints.add_row(row(
            vec![(z.clone(), 1), (lit.to_string(), 1)],
            1,
            Some(1),
            reason,
            names,
            "",
            "",
        )?);
        self.not.insert(lit.to_string(), z.clone());
        Ok(z)
    }
}

/// One enumerated multi-orbit state over a set of touching alternatives: its
/// conjunction literal, the active touching alternatives in this state, and
/// their site names (for constraint diagnostics).
pub(super) struct TouchingState {
    pub(super) lit: String,
    pub(super) active: Vec<usize>,
    pub(super) names: Vec<String>,
}

/// Cartesian product of `groups`, returning `Err(count)` when the total number
/// of combinations exceeds `limit`.
pub(super) fn cartesian_product<T: Clone>(
    groups: &[Vec<T>],
    limit: usize,
) -> Result<Vec<Vec<T>>, usize> {
    let state_count: usize = groups
        .iter()
        .try_fold(1usize, |acc, g| acc.checked_mul(g.len()))
        .unwrap_or(usize::MAX);
    if state_count > limit {
        return Err(state_count);
    }
    let mut states: Vec<Vec<T>> = vec![Vec::new()];
    for group in groups {
        let mut next = Vec::with_capacity(states.len() * group.len());
        for prev in &states {
            for item in group {
                let mut s = prev.clone();
                s.push(item.clone());
                next.push(s);
            }
        }
        states = next;
    }
    Ok(states)
}

/// Enumerate every mutually exclusive state across `orbits` distinguishing
/// each alternative in `touching` from all untouched live alternatives of its
/// orbit, returning each state's conjunction literal (`TouchingState`).
#[allow(clippy::too_many_arguments)]
pub(super) fn enumerate_touching_states<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    orbits: &[usize],
    touching: &BTreeSet<usize>,
    limit: usize,
    untouched_reason: &str,
    state_reason: &str,
    too_many_msg: impl FnOnce(usize) -> String,
) -> Result<Vec<TouchingState>, Error> {
    let mut orbit_opts: Vec<Vec<(Option<usize>, String)>> = Vec::with_capacity(orbits.len());
    for &o in orbits {
        let mut opts_o: Vec<(Option<usize>, String)> = Vec::new();
        let untouched: Vec<usize> = ctx
            .live
            .iter()
            .copied()
            .filter(|&m| ctx.locals[m].orbit == o && !touching.contains(&m))
            .collect();
        if !untouched.is_empty() {
            let u = state.guards.or_alts(
                &mut state.found.constraints,
                ctx.locals,
                &untouched,
                untouched_reason,
            )?;
            opts_o.push((None, u));
        }
        for &n in touching {
            if ctx.locals[n].orbit == o {
                opts_o.push((Some(n), ctx.locals[n].guard.clone()));
            }
        }
        orbit_opts.push(opts_o);
    }
    let raw_states = cartesian_product(&orbit_opts, limit)
        .map_err(|count| Error::Layout(too_many_msg(count)))?;
    let mut out = Vec::with_capacity(raw_states.len());
    for raw in raw_states {
        let lits: Vec<String> = raw.iter().map(|(_, lit)| lit.clone()).collect();
        let active: Vec<usize> = raw.iter().filter_map(|(on, _)| *on).collect();
        let names: Vec<String> = active
            .iter()
            .map(|&n| ctx.locals[n].choice[0].0.clone())
            .collect();
        let lit = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &lits,
            state_reason,
            &names,
        )?;
        out.push(TouchingState { lit, active, names });
    }
    Ok(out)
}

/// The fault of a model whose solve violated an invariant held by its own rows.
pub(super) fn fault(text: String) -> Error {
    Error::Metric(metric::Error::Fault(text))
}

/// Whether the solve's `point` sets the binary `b`.
pub(super) fn set(point: &HashMap<String, i128>, b: &str) -> bool {
    point.get(b).copied().unwrap_or(0) > 0
}

/// The `$room.*` or `$pad.*` edge variable referenced by `d`, if any.
pub(super) fn edge_var_of(d: &Wide) -> Option<&str> {
    if d.before.starts_with("$room.") || d.before.starts_with("$pad.") {
        Some(d.before.as_str())
    } else if d.after.starts_with("$room.") || d.after.starts_with("$pad.") {
        Some(d.after.as_str())
    } else {
        None
    }
}

/// The `(via, layer)` pair encoded in a `$room.<via>.<layer>.<edge>` or
/// `$pad.<via>.<layer>.<edge>` variable name.
pub(super) fn via_layer_of(ev: &str) -> Option<(String, String)> {
    let rest = ev
        .strip_prefix("$room.")
        .or_else(|| ev.strip_prefix("$pad."))?;
    let mut parts = rest.rsplitn(3, '.');
    let _edge = parts.next()?;
    let layer = parts.next()?;
    let via = parts.next()?;
    Some((via.to_string(), layer.to_string()))
}

pub(super) fn add_guarded_wide_row<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    lit: &str,
    negated: bool,
    d: &Wide,
) -> Result<(), Error> {
    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    if a == b && units <= 0 {
        return Ok(());
    }
    let mut terms: Vec<(String, i128)> = Vec::new();
    if a != b {
        if b != "$zero" {
            terms.push((b, 1));
        }
        if a != "$zero" {
            terms.push((a, -1));
        }
    }
    constraints.add_row(
        row(terms, units, None, &d.reason, &d.names, "", "")?
            .with_enforcement(lit.to_string(), negated),
    );
    Ok(())
}

/// `e`, a difference of the alternative whose binary is `g`, held where `g`
/// is 1 (`guarded_edge`), unless `D_uncond` holds it as it stands: its two
/// variables `D_uncond`'s, and its differences (`uncond`) or its frozen
/// copy (`frozen`) proving it. Where both its ends are 0 where `g` is 0,
/// its private variables (`private`) or `$zero`, as `b - a - units * g >=
/// 0`, which CP-SAT's relaxation sees, else enforced by `g`.
pub(super) fn guarded_edge<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    g: &str,
    private: &BTreeSet<String>,
    e: &Edge,
) -> Result<(), Error> {
    let known = |v: &str| v == "$zero" || uncond.variables.contains(v);
    if known(&e.before) && known(&e.after) {
        let key = (e.before.clone(), e.after.clone());
        if uncond.edges.get(&key).is_some_and(|d| *d >= e.distance) {
            return Ok(());
        }
        let (least, _) = frozen.between(&e.before, &e.after)?;
        if least.is_some_and(|l| l >= i128::from(e.distance)) {
            return Ok(());
        }
    }
    let (a, b, units) = constraints.unpinned(&e.before, &e.after, i128::from(e.distance));
    let mut terms: Vec<(String, i128)> = Vec::new();
    if a != b {
        if b != "$zero" {
            terms.push((b.clone(), 1));
        }
        if a != "$zero" {
            terms.push((a.clone(), -1));
        }
    }
    // When both endpoints vanish whenever `g == 0` (private variables or
    // `$zero`), `b - a - units * g >= 0` is 100% equivalent to
    // `g => b - a >= units` AND stays unconditional in CP-SAT's LP
    // relaxation.
    let is_zero_when_off = |v: &str| v == "$zero" || private.contains(v);
    if is_zero_when_off(&a) && is_zero_when_off(&b) {
        let mut lp_terms = terms.clone();
        if units != 0 {
            lp_terms.push((g.to_string(), -units));
        }
        match row(lp_terms, 0, None, &e.reason, &e.names, "", &e.source) {
            Ok(made) => {
                constraints.add_row(made);
                return Ok(());
            }
            Err(metric::Error::Refused(_)) => {}
            Err(err) => return Err(err.into()),
        }
    }
    constraints.add_row(
        row(terms, units, None, &e.reason, &e.names, "", &e.source)?
            .with_enforcement(g.to_string(), false),
    );
    Ok(())
}

/// The variables of each alternative's model that no other alternative's
/// and not `D_uncond`'s name (`privates`), by the alternative's place:
/// its private items', which are 0 where it isn't drawn. Shared variables
/// (such as `$centre.*` of deferred-bound or cross-orbit correspondences) are
/// never treated as private to one alternative.
pub(super) fn privates<S: Solver + Clone>(
    uncond: &Uncond,
    locals: &[Local<S>],
    shared: &std::collections::HashSet<String>,
) -> Vec<BTreeSet<String>> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for l in locals.iter().filter(|l| l.dead.is_none()) {
        for v in l.variables.difference(&uncond.variables) {
            *count.entry(v.as_str()).or_default() += 1;
        }
    }
    locals
        .iter()
        .map(|l| {
            if l.dead.is_some() {
                return BTreeSet::new();
            }
            l.variables
                .difference(&uncond.variables)
                .filter(|v| {
                    count.get(v.as_str()) == Some(&1) && *v != "$zero" && !shared.contains(*v)
                })
                .cloned()
                .collect()
        })
        .collect()
}

/// Anchor alternative-only variables shared by two or more live alternatives
/// (excluded from `privates`, such as a base via's `$room.<via>.<layer>.*`
/// created by two sites on the same layer) to 0 whenever none of those
/// alternatives are drawn, so CP-SAT never reports them `Unanchored`.
pub(super) fn anchor_shared_alt_vars<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
) -> Result<(), Error> {
    let mut shared_var_alts: Ordered<String, BTreeSet<usize>> = Ordered::new();
    for &n in ctx.live {
        for v in ctx.locals[n].variables.difference(&ctx.uncond.variables) {
            if v != "$zero"
                && !metric::binary(v)
                && !ctx.shared_centres.contains(v)
                && !state.found.constraints.pinned.contains_key(v.as_str())
            {
                shared_var_alts
                    .setdefault(v.clone(), BTreeSet::new)
                    .insert(n);
            }
        }
    }
    for (v, alts) in shared_var_alts.iter() {
        if alts.len() < 2 {
            continue;
        }
        let orbits: Vec<usize> = alts
            .iter()
            .map(|&n| ctx.locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut off_lits: Vec<String> = Vec::with_capacity(orbits.len());
        let mut always_active = false;
        for &o in &orbits {
            let off: Vec<usize> = ctx
                .live
                .iter()
                .copied()
                .filter(|&m| ctx.locals[m].orbit == o && !alts.contains(&m))
                .collect();
            if off.is_empty() {
                always_active = true;
                break;
            }
            off_lits.push(state.guards.or_alts(
                &mut state.found.constraints,
                ctx.locals,
                &off,
                "shared alternative variable off-orbit indicator",
            )?);
        }
        if always_active {
            continue;
        }
        let site_names: Vec<String> = orbits
            .iter()
            .map(|&o| {
                ctx.given.sites.graph.sites[ctx.given.sites.orbits[o].sites[0]]
                    .name
                    .clone()
            })
            .collect();
        let g_none = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &off_lits,
            "shared alternative variable inactive",
            &site_names,
        )?;
        state.found.constraints.add_row(
            row(
                vec![(v.clone(), 1)],
                0,
                Some(0),
                &format!("{v} at 0 where none of its alternatives are drawn"),
                &site_names,
                "",
                "",
            )?
            .with_enforcement(g_none, false),
        );
    }
    Ok(())
}

#[cfg(test)]
#[path = "guards_tests.rs"]
mod tests;
