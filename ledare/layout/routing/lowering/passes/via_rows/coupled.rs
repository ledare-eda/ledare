// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The choices of vias' cuts that a site's alternative couples where it is
//! taken (`CoupledGroup`), as rows of the solve (`coupled_rows`): their cuts
//! run one way there, and the objective counts what the choice that they
//! make together counts, in place of the base choices' own. The projection
//! merges the groups taken into that choice the same way
//! (`merge_coupled_component`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use results::{CutChoice, Way, way};

use crate::{
    Choosing, Error, Guards, add_term, along, free_key, guarded, is_single_exempt, option_levels,
    product, row,
};

/// Conditional coupling between a site alternative (`guard`) and one or more
/// unconditional base cut choices (`base_choices`) that `coupled_groups` or
/// `mirror_groups` merged when that alternative is materialized (`CoupledGroup`).
/// Keeps base choices unconditional while enforcing matching cut ways when
/// `guard == 1` and charging the exact objective delta of `combined` over
/// `base_choices`.
#[derive(Clone, Debug)]
pub struct CoupledGroup {
    pub orbit: usize,
    pub guard: String,
    pub priv_choice: Option<String>,
    pub base_choices: Vec<String>,
    pub combined: CutChoice,
}

/// Merge a non-empty connected set of co-active `CoupledGroup`s into a single
/// `CutChoice` (`merge_coupled_component`), shared between `coupled_rows`
/// objective accounting and `site_decide::merge_coupled_choices` projection.
/// `via_order` maps via names to their graph order so `name`, `members`, and
/// `line` match plain `via_choices::choices_of_cuts` / `line_axis` (which reads
/// the group's earliest via in graph order).
pub fn merge_coupled_component(
    groups: &[&CoupledGroup],
    via_order: &HashMap<&str, usize>,
) -> CutChoice {
    let order_of = |v: &str| via_order.get(v).copied().unwrap_or(usize::MAX);
    let earliest = groups
        .iter()
        .min_by_key(|cg| {
            cg.combined
                .members
                .iter()
                .map(|(v, _)| order_of(v))
                .min()
                .unwrap_or(usize::MAX)
        })
        .expect("a non-empty coupled component");
    let first = &earliest.combined;
    let mut members: Vec<(String, BTreeSet<String>)> = Vec::new();
    for cg in groups {
        for (v, cuts) in &cg.combined.members {
            if let Some((_, existing)) = members.iter_mut().find(|(mv, _)| mv == v) {
                existing.retain(|c| cuts.contains(c));
            } else {
                members.push((v.clone(), cuts.clone()));
            }
        }
    }
    members.retain(|(_, cuts)| !cuts.is_empty());
    members.sort_by_key(|(v, _)| order_of(v));
    let all_cuts: BTreeSet<String> = members
        .iter()
        .flat_map(|(_, cuts)| cuts.iter().cloned())
        .collect();
    let mut allowed: Vec<Way> = first.options.iter().map(|o| way(o)).collect();
    for cg in groups {
        let here: BTreeSet<Way> = cg.combined.options.iter().map(|o| way(o)).collect();
        allowed.retain(|w| here.contains(w));
    }
    let options: Vec<Vec<(String, Way)>> = allowed
        .into_iter()
        .map(|w| all_cuts.iter().map(|cut| (cut.clone(), w)).collect())
        .collect();
    let mut axis = first.axis.clone();
    for cg in groups {
        if axis != cg.combined.axis {
            axis = None;
        }
    }
    // Plain `via_choices::line_axis` derives the group's line axis solely from
    // its first via in graph order, so keep `earliest`'s `line` intact rather
    // than clearing it when later members disagree.
    let line = first.line.clone();
    let name = members
        .first()
        .map(|(v, _)| v.clone())
        .unwrap_or_else(|| first.name.clone());
    let free = name.clone();
    CutChoice {
        name,
        members,
        options,
        axis,
        line,
        left_out: BTreeSet::new(),
        free,
    }
}

/// Conditional cut-way coupling and exact objective deltas for mixed
/// base/private and base-merge cut groups (`coupled_rows`).
pub(super) fn coupled_rows(
    choices: &[CutChoice],
    guards: &Guards<'_>,
    st: &mut Choosing,
) -> Result<(), Error> {
    #[derive(Clone)]
    enum WaySlot {
        Var(String),
        Always,
        Guard(String),
    }
    let by_name: HashMap<&str, &CutChoice> = choices.iter().map(|c| (c.name.as_str(), c)).collect();
    let way_slot = |st: &Choosing, choice_name: &str, w: Way| -> Option<WaySlot> {
        let c = by_name.get(choice_name)?;
        let options = st.out.get(choice_name)?;
        let (_, (bin, _)) = options.iter().find(|(k, _)| way(&c.options[**k]) == w)?;
        if options.len() == 1 {
            match guards.choice(choice_name) {
                None => Some(WaySlot::Always),
                Some(g) => Some(WaySlot::Guard(g.to_string())),
            }
        } else {
            Some(WaySlot::Var(bin.clone()))
        }
    };
    let enforce_le = |a: Option<WaySlot>,
                      b: Option<WaySlot>,
                      guard: Option<&str>,
                      why: &str,
                      names: &[String],
                      st: &mut Choosing|
     -> Result<(), Error> {
        match (a, b) {
            (None, _) | (_, Some(WaySlot::Always)) => Ok(()),
            (Some(WaySlot::Var(va) | WaySlot::Guard(va)), None) => {
                st.rows
                    .push(guarded(row(vec![(va, 1)], 0, Some(0), why, names)?, guard));
                Ok(())
            }
            (
                Some(WaySlot::Var(va) | WaySlot::Guard(va)),
                Some(WaySlot::Var(vb) | WaySlot::Guard(vb)),
            ) => {
                if va != vb {
                    st.rows.push(guarded(
                        row(vec![(vb, 1), (va, -1)], 0, None, why, names)?,
                        guard,
                    ));
                }
                Ok(())
            }
            (Some(WaySlot::Always), _) => Ok(()),
        }
    };
    let mut aux_id = 0usize;
    let and_two = |st: &mut Choosing,
                   aux_id: &mut usize,
                   a: &str,
                   b: &str,
                   why: &str,
                   names: &[String]|
     -> Result<String, Error> {
        if a == b {
            return Ok(a.to_string());
        }
        let z = format!("$binary.coupled.{}", *aux_id);
        *aux_id += 1;
        st.binaries.push(z.clone());
        st.rows.push(row(
            vec![(a.to_string(), 1), (z.clone(), -1)],
            0,
            None,
            why,
            names,
        )?);
        st.rows.push(row(
            vec![(b.to_string(), 1), (z.clone(), -1)],
            0,
            None,
            why,
            names,
        )?);
        st.rows.push(row(
            vec![(z.clone(), 1), (a.to_string(), -1), (b.to_string(), -1)],
            -1,
            None,
            why,
            names,
        )?);
        st.determined
            .push((vec![a.to_string(), b.to_string()], vec![z.clone()]));
        Ok(z)
    };
    let and_many = |st: &mut Choosing,
                    aux_id: &mut usize,
                    lits: &[String],
                    why: &str,
                    names: &[String]|
     -> Result<String, Error> {
        if lits.len() == 1 {
            return Ok(lits[0].clone());
        }
        let z = format!("$binary.coupled.{}", *aux_id);
        *aux_id += 1;
        st.binaries.push(z.clone());
        for lit in lits {
            st.rows.push(row(
                vec![(lit.clone(), 1), (z.clone(), -1)],
                0,
                None,
                why,
                names,
            )?);
        }
        let mut lower_terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
        lower_terms.push((z.clone(), 1));
        for lit in lits {
            lower_terms.push((lit.clone(), -1));
        }
        let k = i128::try_from(lits.len()).expect("a count");
        st.rows.push(row(lower_terms, 1 - k, None, why, names)?);
        st.determined.push((lits.to_vec(), vec![z.clone()]));
        Ok(z)
    };
    // 1. Cut-way equality constraints per `CoupledGroup` (transitive across
    //    overlapping groups).
    for cg in guards.coupled {
        let g = cg.guard.as_str();
        let names: Vec<String> = cg.combined.members.iter().map(|(v, _)| v.clone()).collect();
        let why = format!("{}: coupled cuts of site alternative", cg.combined.name);
        let allowed: BTreeSet<Way> = cg.combined.options.iter().map(|o| way(o)).collect();
        if let Some(priv_name) = &cg.priv_choice {
            for base_name in &cg.base_choices {
                let base_guard = guards.choice(base_name);
                for w in Way::ALL {
                    let p = way_slot(st, priv_name, w);
                    let b = way_slot(st, base_name, w);
                    enforce_le(p, b, base_guard, &why, &names, st)?;
                }
            }
        } else if let Some(base0) = cg.base_choices.first() {
            for w in Way::ALL {
                let s0 = way_slot(st, base0, w);
                if !allowed.contains(&w) {
                    match &s0 {
                        None => {}
                        Some(WaySlot::Always) => {
                            st.rows
                                .push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &names)?);
                        }
                        Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => {
                            st.rows.push(guarded(
                                row(vec![(b0.clone(), 1)], 0, Some(0), &why, &names)?,
                                Some(g),
                            ));
                        }
                    }
                    continue;
                }
                for base_j in &cg.base_choices[1..] {
                    let sj = way_slot(st, base_j, w);
                    match (&s0, &sj) {
                        (None, None) | (Some(WaySlot::Always), Some(WaySlot::Always)) => {}
                        (Some(WaySlot::Always), None) | (None, Some(WaySlot::Always)) => {
                            st.rows
                                .push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &names)?);
                        }
                        (Some(WaySlot::Var(b) | WaySlot::Guard(b)), None)
                        | (None, Some(WaySlot::Var(b) | WaySlot::Guard(b))) => {
                            st.rows.push(guarded(
                                row(vec![(b.clone(), 1)], 0, Some(0), &why, &names)?,
                                Some(g),
                            ));
                        }
                        (Some(WaySlot::Var(b) | WaySlot::Guard(b)), Some(WaySlot::Always))
                        | (Some(WaySlot::Always), Some(WaySlot::Var(b) | WaySlot::Guard(b))) => {
                            st.rows.push(guarded(
                                row(vec![(b.clone(), 1)], 1, Some(1), &why, &names)?,
                                Some(g),
                            ));
                        }
                        (
                            Some(WaySlot::Var(b0) | WaySlot::Guard(b0)),
                            Some(WaySlot::Var(bj) | WaySlot::Guard(bj)),
                        ) => {
                            if b0 != bj {
                                st.rows.push(guarded(
                                    row(
                                        vec![(b0.clone(), 1), (bj.clone(), -1)],
                                        0,
                                        Some(0),
                                        &why,
                                        &names,
                                    )?,
                                    Some(g),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    // 2. Objective deltas partitioned into connected components by shared
    //    `base_choices`: single-orbit components are mutually exclusive, while
    //    multi-orbit components use exact active-state indicators so shared
    //    base choices are never subtracted twice.
    let components_of = |items: &[&CoupledGroup]| -> Vec<Vec<usize>> {
        let mut seen = vec![false; items.len()];
        let mut comps = Vec::new();
        for start in 0..items.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut members = Vec::new();
            while let Some(u) = stack.pop() {
                members.push(u);
                for v in 0..items.len() {
                    if seen[v] {
                        continue;
                    }
                    if items[u]
                        .base_choices
                        .iter()
                        .any(|b| items[v].base_choices.contains(b))
                    {
                        seen[v] = true;
                        stack.push(v);
                    }
                }
            }
            members.sort_unstable();
            comps.push(members);
        }
        comps
    };
    let delta_of = |merged: &CutChoice, base_names: &[&str], w: Way| -> Option<(i64, i64, i64)> {
        let k_c = merged.options.iter().position(|o| way(o) == w)?;
        let comb_lvl = option_levels(merged, k_c);
        let comb_singles = if is_single_exempt(merged, guards.single) {
            0
        } else {
            comb_lvl.singles
        };
        let comb_lines = comb_lvl.line_ends.unwrap_or(0);
        let comb_pref = i64::from(comb_lvl.not_preferred);
        let mut base_singles = 0i64;
        let mut base_lines = 0i64;
        let mut base_pref_keys: BTreeSet<&str> = BTreeSet::new();
        for &base_name in base_names {
            let Some(bc) = by_name.get(base_name) else {
                continue;
            };
            let Some(k_b) = bc.options.iter().position(|o| way(o) == w) else {
                continue;
            };
            let bl = option_levels(bc, k_b);
            if !is_single_exempt(bc, guards.single) {
                base_singles += bl.singles;
            }
            base_lines += bl.line_ends.unwrap_or(0);
            if bl.not_preferred {
                base_pref_keys.insert(free_key(bc));
            }
        }
        let d_singles = comb_singles - base_singles;
        let d_lines = comb_lines - base_lines;
        let d_pref = comb_pref - i64::try_from(base_pref_keys.len()).expect("a count");
        if d_singles == 0 && d_lines == 0 && d_pref == 0 {
            None
        } else {
            Some((d_singles, d_lines, d_pref))
        }
    };
    let all_refs: Vec<&CoupledGroup> = guards.coupled.iter().collect();
    let mut via_order: HashMap<&str, usize> = HashMap::new();
    for c in choices {
        for (v, _) in &c.members {
            let next = via_order.len();
            via_order.entry(v.as_str()).or_insert(next);
        }
    }
    let or_many = |st: &mut Choosing,
                   aux_id: &mut usize,
                   lits: &[String],
                   why: &str,
                   names: &[String]|
     -> Result<Option<String>, Error> {
        match lits {
            [] => Ok(None),
            [one] => Ok(Some(one.clone())),
            _ => {
                let z = format!("$binary.coupled.{}", *aux_id);
                *aux_id += 1;
                st.binaries.push(z.clone());
                for lit in lits {
                    st.rows.push(row(
                        vec![(z.clone(), 1), (lit.clone(), -1)],
                        0,
                        None,
                        why,
                        names,
                    )?);
                }
                let mut sum_terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
                for lit in lits {
                    sum_terms.push((lit.clone(), 1));
                }
                sum_terms.push((z.clone(), -1));
                st.rows.push(row(sum_terms, 0, None, why, names)?);
                st.determined.push((lits.to_vec(), vec![z.clone()]));
                Ok(Some(z))
            }
        }
    };
    let mut and_cache: HashMap<(String, String), String> = HashMap::new();
    let mut and_two_cached = |st: &mut Choosing,
                              aux_id: &mut usize,
                              a: &str,
                              b: &str,
                              why: &str,
                              names: &[String]|
     -> Result<String, Error> {
        if a == b {
            return Ok(a.to_string());
        }
        let key = if a <= b {
            (a.to_string(), b.to_string())
        } else {
            (b.to_string(), a.to_string())
        };
        if let Some(existing) = and_cache.get(&key) {
            return Ok(existing.clone());
        }
        let z = and_two(st, aux_id, a, b, why, names)?;
        and_cache.insert(key, z.clone());
        Ok(z)
    };
    for comp in components_of(&all_refs) {
        let orbits: Vec<usize> = comp
            .iter()
            .map(|&i| all_refs[i].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if orbits.len() <= 1 {
            for i in comp {
                let cg = all_refs[i];
                let g = cg.guard.as_str();
                let names: Vec<String> =
                    cg.combined.members.iter().map(|(v, _)| v.clone()).collect();
                let why = format!("{}: coupled cuts of site alternative", cg.combined.name);
                let base_names: Vec<&str> = cg.base_choices.iter().map(String::as_str).collect();
                for opt_c in &cg.combined.options {
                    let w = way(opt_c);
                    let Some((d_singles, d_lines, d_pref)) = delta_of(&cg.combined, &base_names, w)
                    else {
                        continue;
                    };
                    let target_bin = if let Some(priv_name) = &cg.priv_choice {
                        match way_slot(st, priv_name, w) {
                            Some(WaySlot::Var(b) | WaySlot::Guard(b)) => Some(b),
                            _ => None,
                        }
                    } else if let Some(base0) = cg.base_choices.first() {
                        match way_slot(st, base0, w) {
                            Some(WaySlot::Always) => Some(g.to_string()),
                            Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => {
                                Some(and_two_cached(st, &mut aux_id, g, &b0, &why, &names)?)
                            }
                            None => None,
                        }
                    } else {
                        None
                    };
                    if let Some(bin) = target_bin {
                        add_term(&mut st.singles, &bin, d_singles);
                        add_term(&mut st.lines, &bin, d_lines);
                        add_term(&mut st.preference, &bin, d_pref);
                    }
                }
            }
            continue;
        }
        let comp_names: Vec<String> = comp
            .iter()
            .flat_map(|&i| all_refs[i].combined.members.iter().map(|(v, _)| v.clone()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let comp_why = format!(
            "{}: coupled cuts across orbits",
            all_refs[comp[0]].combined.name
        );
        // Linear O(|comp|) encoding when every `CoupledGroup` in `comp` couples
        // the exact same set of base choices, agrees on `combined.line`, has
        // distinct guards, clean private cut counts, and uniform single-cut
        // exemption (covers all single-base-choice groups and all collector-
        // track `access.envelope` groups with arbitrarily many orbits, avoiding
        // any exponential Cartesian product).
        fn canonical_bases<'a>(
            cg: &'a CoupledGroup,
            via_order: &HashMap<&str, usize>,
        ) -> Vec<&'a str> {
            let mut bs: Vec<&'a str> = cg
                .base_choices
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            bs.sort_by_key(|b| via_order.get(*b).copied().unwrap_or(usize::MAX));
            bs
        }
        let first_bases = canonical_bases(all_refs[comp[0]], &via_order);
        let first_line = &all_refs[comp[0]].combined.line;
        let same_bases = !first_bases.is_empty()
            && comp
                .iter()
                .all(|&i| canonical_bases(all_refs[i], &via_order) == first_bases);
        let all_same_line = comp
            .iter()
            .all(|&i| &all_refs[i].combined.line == first_line);
        let distinct_guards = comp
            .iter()
            .map(|&i| all_refs[i].guard.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            == comp.len();
        let mut base_via_cuts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for &b in &first_bases {
            if let Some(bc) = by_name.get(b) {
                for (v, cuts) in &bc.members {
                    base_via_cuts
                        .entry(v.as_str())
                        .or_default()
                        .extend(cuts.iter().map(String::as_str));
                }
            }
        }
        let base_cuts: i64 = base_via_cuts
            .values()
            .map(|cs| i64::try_from(cs.len()).expect("a count"))
            .sum();
        let priv_cuts_of = |cg: &CoupledGroup| -> i64 {
            cg.priv_choice
                .as_deref()
                .and_then(|p| by_name.get(p))
                .map(|pc| {
                    pc.members
                        .iter()
                        .map(|(_, cs)| i64::try_from(cs.len()).expect("a count"))
                        .sum()
                })
                .unwrap_or(0)
        };
        let clean_priv_counts = comp.iter().all(|&i| {
            let cg = all_refs[i];
            let total: i64 = cg
                .combined
                .members
                .iter()
                .map(|(_, cs)| i64::try_from(cs.len()).expect("a count"))
                .sum();
            total == base_cuts + priv_cuts_of(cg)
        });
        let any_base_exempt = first_bases.iter().any(|&b| {
            by_name
                .get(b)
                .is_some_and(|bc| is_single_exempt(bc, guards.single))
        });
        let exempt_count = comp
            .iter()
            .filter(|&&i| is_single_exempt(&all_refs[i].combined, guards.single))
            .count();
        let uniform_exempt = any_base_exempt || exempt_count == 0 || exempt_count == comp.len();
        if same_bases && all_same_line && distinct_guards && clean_priv_counts && uniform_exempt {
            let always_exempt = any_base_exempt || exempt_count == comp.len();
            let rep_base = first_bases[0];
            let all_guards: Vec<String> = comp.iter().map(|&i| all_refs[i].guard.clone()).collect();
            let Some(b_any) = or_many(st, &mut aux_id, &all_guards, &comp_why, &comp_names)? else {
                continue;
            };
            let has_x = comp
                .iter()
                .any(|&i| all_refs[i].combined.axis.as_deref() == Some("x"));
            let has_y = comp
                .iter()
                .any(|&i| all_refs[i].combined.axis.as_deref() == Some("y"));
            let not_x_guards: Vec<String> = comp
                .iter()
                .filter(|&&i| all_refs[i].combined.axis.as_deref() != Some("x"))
                .map(|&i| all_refs[i].guard.clone())
                .collect();
            let not_y_guards: Vec<String> = comp
                .iter()
                .filter(|&&i| all_refs[i].combined.axis.as_deref() != Some("y"))
                .map(|&i| all_refs[i].guard.clone())
                .collect();
            let any_not_x = if has_x {
                or_many(st, &mut aux_id, &not_x_guards, &comp_why, &comp_names)?
            } else {
                None
            };
            let any_not_y = if has_y {
                or_many(st, &mut aux_id, &not_y_guards, &comp_why, &comp_names)?
            } else {
                None
            };
            for w in [Way::X, Way::Y, Way::One] {
                if !comp
                    .iter()
                    .any(|&i| all_refs[i].combined.options.iter().any(|o| way(o) == w))
                {
                    continue;
                }
                let Some(w_slot) = way_slot(st, rep_base, w) else {
                    continue;
                };
                let mut base_singles = 0i64;
                let mut base_lines = 0i64;
                let mut base_pref_keys: BTreeSet<&str> = BTreeSet::new();
                for &base_name in &first_bases {
                    let Some(bc) = by_name.get(base_name) else {
                        continue;
                    };
                    let Some(k_b) = bc.options.iter().position(|o| way(o) == w) else {
                        continue;
                    };
                    let bl = option_levels(bc, k_b);
                    if !is_single_exempt(bc, guards.single) {
                        base_singles += bl.singles;
                    }
                    base_lines += bl.line_ends.unwrap_or(0);
                    if bl.not_preferred {
                        base_pref_keys.insert(free_key(bc));
                    }
                }
                let base_pref = i64::try_from(base_pref_keys.len()).expect("a count");
                let comb_line_hit =
                    along(first_line).is_some_and(|line| w != Way::One && w != line);
                let base_delta_singles = if w == Way::One {
                    if always_exempt {
                        -base_singles
                    } else {
                        base_cuts - base_singles
                    }
                } else {
                    0
                };
                let base_delta_lines = if comb_line_hit {
                    base_cuts - base_lines
                } else {
                    -base_lines
                };
                let mut base_delta_pref = -base_pref;
                let mut subtract_lits: Vec<&str> = Vec::new();
                if has_x && w != Way::X {
                    base_delta_pref += 1;
                    if let Some(ref b_nx) = any_not_x {
                        subtract_lits.push(b_nx.as_str());
                    }
                }
                if has_y && w != Way::Y {
                    base_delta_pref += 1;
                    if let Some(ref b_ny) = any_not_y {
                        subtract_lits.push(b_ny.as_str());
                    }
                }
                let mut and_way = |st: &mut Choosing, lit: &str| -> Result<String, Error> {
                    match &w_slot {
                        WaySlot::Always => Ok(lit.to_string()),
                        WaySlot::Var(b0) | WaySlot::Guard(b0) => {
                            and_two_cached(st, &mut aux_id, lit, b0, &comp_why, &comp_names)
                        }
                    }
                };
                if base_delta_singles != 0 || base_delta_lines != 0 || base_delta_pref != 0 {
                    let b_any_w = and_way(st, &b_any)?;
                    add_term(&mut st.singles, &b_any_w, base_delta_singles);
                    add_term(&mut st.lines, &b_any_w, base_delta_lines);
                    add_term(&mut st.preference, &b_any_w, base_delta_pref);
                }
                for b_sub in subtract_lits {
                    let b_sub_w = and_way(st, b_sub)?;
                    add_term(&mut st.preference, &b_sub_w, -1);
                }
                let add_priv_singles = w == Way::One && !always_exempt;
                let add_priv_lines = comb_line_hit;
                if add_priv_singles || add_priv_lines {
                    for &i in &comp {
                        let cg = all_refs[i];
                        let pc = priv_cuts_of(cg);
                        if pc == 0 {
                            continue;
                        }
                        let cg_bin = if let Some(priv_name) = &cg.priv_choice {
                            match way_slot(st, priv_name, w) {
                                Some(WaySlot::Var(b) | WaySlot::Guard(b)) => Some(b),
                                _ => None,
                            }
                        } else {
                            Some(and_way(st, &cg.guard)?)
                        };
                        if let Some(bin) = cg_bin {
                            if add_priv_singles {
                                add_term(&mut st.singles, &bin, pc);
                            }
                            if add_priv_lines {
                                add_term(&mut st.lines, &bin, pc);
                            }
                        }
                    }
                }
            }
            continue;
        }
        // General heterogeneous multi-orbit fallback: build per-orbit guard
        // options (omitting `none` whenever every live alternative of an orbit
        // touches the component) and bound the product size before allocation.
        const MAX_COUPLED_STATES: usize = 256;
        let mut orbit_opts: Vec<Vec<(Option<String>, String)>> = Vec::with_capacity(orbits.len());
        for &orb in &orbits {
            let mut orb_guards: Vec<String> = Vec::new();
            for &i in &comp {
                if all_refs[i].orbit == orb && !orb_guards.contains(&all_refs[i].guard) {
                    orb_guards.push(all_refs[i].guard.clone());
                }
            }
            let all_live_touch = guards
                .orbit_live
                .and_then(|m| m.get(&orb))
                .is_some_and(|&live_n| orb_guards.len() >= live_n);
            let mut opts: Vec<(Option<String>, String)> = Vec::new();
            if !all_live_touch {
                let u = format!("$binary.coupled.{aux_id}");
                aux_id += 1;
                st.binaries.push(u.clone());
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(orb_guards.len() + 1);
                terms.push((u.clone(), 1));
                for g in &orb_guards {
                    terms.push((g.clone(), 1));
                }
                st.rows
                    .push(row(terms, 1, Some(1), &comp_why, &comp_names)?);
                st.determined.push((orb_guards.clone(), vec![u.clone()]));
                opts.push((None, u));
            }
            for g in orb_guards {
                opts.push((Some(g.clone()), g));
            }
            orbit_opts.push(opts);
        }
        let state_count: usize = orbit_opts
            .iter()
            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
            .unwrap_or(usize::MAX);
        if state_count > MAX_COUPLED_STATES {
            return Err(Error::Layout(format!(
                "{comp_why}: too many heterogeneous coupled orbit states ({state_count}) \
                 across {} orbits",
                orbits.len()
            )));
        }
        for state in product(&orbit_opts) {
            let active_guards: BTreeSet<&str> =
                state.iter().filter_map(|(og, _)| og.as_deref()).collect();
            if active_guards.is_empty() {
                continue;
            }
            let state_lits: Vec<String> = state.iter().map(|(_, lit)| lit.clone()).collect();
            let b_state = and_many(st, &mut aux_id, &state_lits, &comp_why, &comp_names)?;
            let active_cgs: Vec<&CoupledGroup> = comp
                .iter()
                .map(|&i| all_refs[i])
                .filter(|cg| active_guards.contains(cg.guard.as_str()))
                .collect();
            for ac_idx in components_of(&active_cgs) {
                let ac: Vec<&CoupledGroup> = ac_idx.iter().map(|&j| active_cgs[j]).collect();
                let merged = merge_coupled_component(&ac, &via_order);
                let mut ac_bases: Vec<&str> = Vec::new();
                for cg in &ac {
                    for b in &cg.base_choices {
                        if !ac_bases.contains(&b.as_str()) {
                            ac_bases.push(b.as_str());
                        }
                    }
                }
                let Some(&rep_base) = ac_bases.first() else {
                    continue;
                };
                let names: Vec<String> = merged.members.iter().map(|(v, _)| v.clone()).collect();
                let why = format!("{}: coupled cuts across orbits", merged.name);
                for opt_c in &merged.options {
                    let w = way(opt_c);
                    let Some((d_singles, d_lines, d_pref)) = delta_of(&merged, &ac_bases, w) else {
                        continue;
                    };
                    let target_bin = match way_slot(st, rep_base, w) {
                        Some(WaySlot::Always) => Some(b_state.clone()),
                        Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => Some(and_two_cached(
                            st,
                            &mut aux_id,
                            &b_state,
                            &b0,
                            &why,
                            &names,
                        )?),
                        None => None,
                    };
                    if let Some(bin) = target_bin {
                        add_term(&mut st.singles, &bin, d_singles);
                        add_term(&mut st.lines, &bin, d_lines);
                        add_term(&mut st.preference, &bin, d_pref);
                    }
                }
            }
        }
    }
    Ok(())
}
