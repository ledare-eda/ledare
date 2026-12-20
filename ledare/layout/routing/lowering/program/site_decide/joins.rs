// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Site-induced conductor joins, synthetic join-token toggling, cross-orbit
//! collinear straight-run detection, and post-solve straight-run
//! canonicalization.

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_footprints::Assembled;
use graph_rows::Pair;
use graph_rust_proto::ledare::routing::{Graph, Segment};
use metric::Solver;
use placing::Footprint;
use reading::Read;
use request::Request;
use results::SideDecided;
use tech::Tech;

use super::{Context, State};
use crate::site_locals::Local;
use crate::{Decided, Error};

pub(super) struct CondJoin {
    pub(super) join_alts: BTreeSet<usize>,
    pub(super) orbit_not_joined: Ordered<usize, String>,
    pub(super) g_disjoint: String,
    pub(super) site: String,
}

/// Base object pairs joined on conductor layers by live site alternatives.
pub(super) struct SiteJoins {
    pub(super) always_joined: Ordered<Pair, BTreeSet<String>>,
    pub(super) cond_joined: Ordered<(Pair, String), CondJoin>,
}

/// Synthetic join tokens temporarily injected onto `found.footprints` and
/// `found.pad_sets.end_rooms` for `cond_joined` pairs, so conditional
/// disjoint-state order and near-pair discovery can toggle them cleanly.
pub(super) struct CondJoinTokens {
    pub(super) joined_all: Ordered<Pair, BTreeSet<String>>,
    pub(super) joined_always: Ordered<Pair, BTreeSet<String>>,
    fp_tokens: Vec<(usize, String)>,
    room_tokens: Vec<(String, usize, String)>,
}

impl CondJoinTokens {
    /// Inject synthetic conductor join tokens for `always_joined` and
    /// `cond_joined` pairs into `found` so `D_uncond`'s `orders_opened` and
    /// `near_pairs` never emit unconditional separation on layers that a site
    /// alternative joins as one conductor.
    pub(super) fn inject<S: Solver + Clone>(
        read: &Read<'_>,
        found: &mut Assembled<'_, '_, S>,
        joins: &SiteJoins,
    ) -> Self {
        let mut joined_all = read.joined.clone();
        let mut joined_always = read.joined.clone();
        let mut always_join_idx = 0usize;
        for (p, layers) in joins.always_joined.iter() {
            for layer in layers {
                joined_all
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
                joined_always
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
                let tok = format!("$site_joined.always.{always_join_idx}");
                always_join_idx += 1;
                for f in &mut found.footprints {
                    if f.layer == *layer && (f.owner == p.0 || f.owner == p.1) {
                        f.joins.insert(tok.clone());
                    }
                }
                for owner in [&p.0, &p.1] {
                    if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                        for r in rooms {
                            if r.layer == *layer {
                                r.joins.insert(tok.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut fp_tokens: Vec<(usize, String)> = Vec::new();
        let mut room_tokens: Vec<(String, usize, String)> = Vec::new();
        for (cond_join_idx, ((p, layer), _)) in joins.cond_joined.iter().enumerate() {
            joined_all
                .setdefault(p.clone(), BTreeSet::new)
                .insert(layer.clone());
            let tok = format!("$site_joined.cond.{cond_join_idx}");
            for (idx, f) in found.footprints.iter_mut().enumerate() {
                if f.layer == *layer
                    && (f.owner == p.0 || f.owner == p.1)
                    && f.joins.insert(tok.clone())
                {
                    fp_tokens.push((idx, tok.clone()));
                }
            }
            for owner in [&p.0, &p.1] {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    for (r_idx, r) in rooms.iter_mut().enumerate() {
                        if r.layer == *layer && r.joins.insert(tok.clone()) {
                            room_tokens.push((owner.clone(), r_idx, tok.clone()));
                        }
                    }
                }
            }
        }
        Self {
            joined_all,
            joined_always,
            fp_tokens,
            room_tokens,
        }
    }

    pub(super) fn remove<S: Solver + Clone>(&self, found: &mut Assembled<'_, '_, S>) {
        for (idx, tok) in &self.fp_tokens {
            found.footprints[*idx].joins.remove(tok);
        }
        for (owner, r_idx, tok) in &self.room_tokens {
            if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                rooms[*r_idx].joins.remove(tok);
            }
        }
    }

    pub(super) fn restore<S: Solver + Clone>(&self, found: &mut Assembled<'_, '_, S>) {
        for (idx, tok) in &self.fp_tokens {
            found.footprints[*idx].joins.insert(tok.clone());
        }
        for (owner, r_idx, tok) in &self.room_tokens {
            if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                rooms[*r_idx].joins.insert(tok.clone());
            }
        }
    }
}

/// Cross-orbit collinear straight-run join data used by local offered orders,
/// cross-orbit separation, and local near-pair filtering.
pub(super) struct CrossRunJoins<'a> {
    always_site_segs: Vec<(usize, &'a Segment)>,
    always_site_alias: Ordered<String, String>,
    pub(super) priv_always_joined: HashMap<usize, BTreeSet<(Pair, String)>>,
    pub(super) priv_cond_joined: HashMap<(usize, Pair, String), Vec<String>>,
}

/// Aggregate base object pairs joined on a conductor layer by live site
/// alternatives into `always_joined` and `cond_joined`.
pub(super) fn collect_site_joins<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
) -> Result<SiteJoins, Error> {
    let mut always_joined: Ordered<Pair, BTreeSet<String>> = Ordered::new();
    let mut cond_joined: Ordered<(Pair, String), CondJoin> = Ordered::new();
    let mut joined_alts: Ordered<(Pair, String), BTreeSet<usize>> = Ordered::new();
    for &n in ctx.live {
        for (p, layers) in ctx.locals[n].base_joined_layers.iter() {
            for layer in layers {
                joined_alts
                    .setdefault((p.clone(), layer.clone()), BTreeSet::new)
                    .insert(n);
            }
        }
    }
    for ((p, layer), join_alts) in joined_alts.iter() {
        let join_orbits: Vec<usize> = join_alts
            .iter()
            .map(|&n| ctx.locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut orbit_not_joined: Ordered<usize, String> = Ordered::new();
        let mut is_always = false;
        for &o in &join_orbits {
            let non_joiners: Vec<usize> = ctx
                .live
                .iter()
                .copied()
                .filter(|&m| ctx.locals[m].orbit == o && !join_alts.contains(&m))
                .collect();
            if non_joiners.is_empty() {
                is_always = true;
                break;
            }
            let lit = state.guards.or_alts(
                &mut state.found.constraints,
                ctx.locals,
                &non_joiners,
                "base pair disjoint-orbit indicator",
            )?;
            orbit_not_joined.insert(o, lit);
        }
        if is_always {
            always_joined
                .setdefault(p.clone(), BTreeSet::new)
                .insert(layer.clone());
        } else {
            let lits: Vec<String> = orbit_not_joined.iter().map(|(_, l)| l.clone()).collect();
            let first_alt = *join_alts.iter().next().expect("a joining alternative");
            let site = ctx.locals[first_alt].choice[0].0.clone();
            let g_disjoint = state.guards.and_lits(
                &mut state.found.constraints,
                &mut state.ordering.boths,
                &lits,
                "base pair site-disjoint state",
                std::slice::from_ref(&site),
            )?;
            cond_joined.insert(
                (p.clone(), layer.clone()),
                CondJoin {
                    join_alts: join_alts.clone(),
                    orbit_not_joined,
                    g_disjoint,
                    site,
                },
            );
        }
    }
    Ok(SiteJoins {
        always_joined,
        cond_joined,
    })
}

fn straight_run_pairs(runs: &[Vec<Segment>]) -> BTreeSet<(Pair, String)> {
    let mut out: BTreeSet<(Pair, String)> = BTreeSet::new();
    for run in runs {
        if run.len() < 2 {
            continue;
        }
        let layer = &run[0].layer;
        let mut members: BTreeSet<&str> = BTreeSet::new();
        for s in run {
            members.insert(s.name.as_str());
            members.insert(s.start.as_str());
            members.insert(s.end.as_str());
        }
        let list: Vec<&str> = members.into_iter().collect();
        for (i, &a) in list.iter().enumerate() {
            for &b in &list[i + 1..] {
                out.insert((graph_rows::pair(a, b), layer.clone()));
            }
        }
    }
    out
}

/// Detect cross-orbit collinear straight runs (e.g. orbit 0's `v0->v1` m4
/// segment continuing into orbit 1's `v1->v2` m4 segment) so a local model's
/// `offered` or `near` never forces a private segment apart from a base via
/// that another orbit merges into the same straight run.
pub(super) fn detect_cross_orbit_runs<'a, S: Solver + Clone>(
    ctx: &'a Context<'a, S>,
    state: &mut State<'_, '_, S>,
) -> Result<CrossRunJoins<'a>, Error> {
    let (read, locals, live) = (ctx.read, ctx.locals, ctx.live);
    let mut orbit_live_count: HashMap<usize, usize> = HashMap::new();
    for &n in live {
        *orbit_live_count.entry(locals[n].orbit).or_insert(0) += 1;
    }
    let mut always_site_segs: Vec<(usize, &'a Segment)> = Vec::new();
    let mut always_site_alias = read.alias.clone();
    for &n in live {
        if orbit_live_count[&locals[n].orbit] == 1 {
            for s in &locals[n].own_segments {
                always_site_segs.push((locals[n].orbit, s));
            }
            for (k, v) in locals[n].own_alias.iter() {
                always_site_alias.insert(k.clone(), v.clone());
            }
        }
    }
    let mut priv_always_joined: HashMap<usize, BTreeSet<(Pair, String)>> = HashMap::new();
    let mut priv_cond_joined: HashMap<(usize, Pair, String), Vec<String>> = HashMap::new();
    for &n in live {
        let l = &locals[n];
        if l.own_segments.is_empty() {
            continue;
        }
        let seg_layers: HashSet<&str> = l.own_segments.iter().map(|s| s.layer.as_str()).collect();
        let mut base_plus_always: Vec<_> = read
            .graph
            .segments
            .iter()
            .filter(|s| seg_layers.contains(s.layer.as_str()))
            .cloned()
            .collect();
        for &(o, s) in &always_site_segs {
            if o != l.orbit && seg_layers.contains(s.layer.as_str()) {
                base_plus_always.push(s.clone());
            }
        }
        base_plus_always.extend(l.own_segments.iter().cloned());
        let mut alias_n = always_site_alias.clone();
        for (k, v) in l.own_alias.iter() {
            alias_n.insert(k.clone(), v.clone());
        }
        let always_pairs = graph_rows::straight_runs(&base_plus_always, &alias_n)
            .map(|runs| straight_run_pairs(&runs))
            .unwrap_or_default();
        if !always_pairs.is_empty() {
            priv_always_joined.insert(n, always_pairs.clone());
        }
        let mut cond_alts: Ordered<(Pair, String), BTreeSet<usize>> = Ordered::new();
        for &m in live {
            if locals[m].orbit == l.orbit
                || orbit_live_count[&locals[m].orbit] <= 1
                || locals[m].own_segments.is_empty()
                || !locals[m]
                    .own_segments
                    .iter()
                    .any(|s| seg_layers.contains(s.layer.as_str()))
            {
                continue;
            }
            let mut segs_nm = base_plus_always.clone();
            for s in &locals[m].own_segments {
                if seg_layers.contains(s.layer.as_str()) {
                    segs_nm.push(s.clone());
                }
            }
            let mut alias_nm = alias_n.clone();
            for (k, v) in locals[m].own_alias.iter() {
                alias_nm.insert(k.clone(), v.clone());
            }
            if let Ok(runs) = graph_rows::straight_runs(&segs_nm, &alias_nm) {
                for key in straight_run_pairs(&runs) {
                    if !always_pairs.contains(&key) {
                        cond_alts.setdefault(key, BTreeSet::new).insert(m);
                    }
                }
            }
        }
        for ((p, layer), join_alts) in cond_alts.iter() {
            let join_orbits: Vec<usize> = join_alts
                .iter()
                .map(|&m| locals[m].orbit)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut not_joined_lits = Vec::new();
            let mut is_always = false;
            for &o in &join_orbits {
                let non_joiners: Vec<usize> = live
                    .iter()
                    .copied()
                    .filter(|&m| locals[m].orbit == o && !join_alts.contains(&m))
                    .collect();
                if non_joiners.is_empty() {
                    is_always = true;
                    break;
                }
                not_joined_lits.push(state.guards.or_alts(
                    &mut state.found.constraints,
                    locals,
                    &non_joiners,
                    "merged-run disjoint-orbit indicator",
                )?);
            }
            if is_always {
                priv_always_joined
                    .entry(n)
                    .or_default()
                    .insert((p.clone(), layer.clone()));
            } else {
                priv_cond_joined.insert((n, p.clone(), layer.clone()), not_joined_lits);
            }
        }
    }
    Ok(CrossRunJoins {
        always_site_segs,
        always_site_alias,
        priv_always_joined,
        priv_cond_joined,
    })
}

/// Inject pairwise conductor and merged straight-run join tokens into the
/// cloned footprint lists of two distinct-orbit alternatives before calling
/// `cross_held`.
pub(super) fn inject_cross_pair_joins<S: Solver + Clone>(
    read: &Read<'_>,
    always_joined: &Ordered<Pair, BTreeSet<String>>,
    cross_runs: &CrossRunJoins<'_>,
    ln: &Local<S>,
    lm: &Local<S>,
    mut lists: [&mut Vec<(Footprint, bool)>; 4],
) {
    let mut tok_idx = 0usize;
    for map in [
        always_joined,
        &ln.base_joined_layers,
        &lm.base_joined_layers,
    ] {
        for (p, layers) in map.iter() {
            for layer in layers {
                let tok = format!("$cross_joined.{tok_idx}");
                tok_idx += 1;
                for list in &mut lists {
                    for (f, _) in list.iter_mut() {
                        if f.layer == *layer && (f.owner == p.0 || f.owner == p.1) {
                            f.joins.insert(tok.clone());
                        }
                    }
                }
            }
        }
    }
    if ln.own_segments.is_empty() || lm.own_segments.is_empty() {
        return;
    }
    let seg_layers: HashSet<&str> = ln
        .own_segments
        .iter()
        .chain(lm.own_segments.iter())
        .map(|s| s.layer.as_str())
        .collect();
    let mut pair_segs: Vec<_> = read
        .graph
        .segments
        .iter()
        .filter(|s| seg_layers.contains(s.layer.as_str()))
        .cloned()
        .collect();
    for &(o, s) in &cross_runs.always_site_segs {
        if o != ln.orbit && o != lm.orbit && seg_layers.contains(s.layer.as_str()) {
            pair_segs.push(s.clone());
        }
    }
    pair_segs.extend(ln.own_segments.iter().cloned());
    pair_segs.extend(lm.own_segments.iter().cloned());
    let mut pair_alias = cross_runs.always_site_alias.clone();
    for (k, v) in ln.own_alias.iter().chain(lm.own_alias.iter()) {
        pair_alias.insert(k.clone(), v.clone());
    }
    if let Ok(merged_runs) = graph_rows::straight_runs(&pair_segs, &pair_alias) {
        for run in merged_runs {
            if run.len() < 2 {
                continue;
            }
            let layer = &run[0].layer;
            let mut members: HashSet<&str> = HashSet::new();
            for s in &run {
                members.insert(s.name.as_str());
                members.insert(s.start.as_str());
                members.insert(s.end.as_str());
            }
            let tok = format!("$cross_run.{tok_idx}");
            tok_idx += 1;
            for list in &mut lists {
                for (f, _) in list.iter_mut() {
                    if f.layer == *layer && members.contains(f.owner.as_str()) {
                        f.joins.insert(tok.clone());
                    }
                }
            }
        }
    }
}

/// Rewrite segment names in `decided.sides` and `decided.crossings` to their
/// canonical straight-run head segment in the complete materialized graph
/// (`canonicalize_merged_runs`).
pub fn canonicalize_merged_runs(
    plain: &Request,
    plain_graph: &Graph,
    tech: &Tech,
    decided: &mut Decided,
) {
    let Ok(plain_read) = reading::read(
        plain,
        plain_graph,
        &plain.pins,
        plain.objects.as_ref(),
        tech,
    ) else {
        return;
    };
    let mut run_head: HashMap<&str, &str> = HashMap::new();
    for run in &plain_read.runs {
        if let Some(first) = run.first() {
            for seg in run {
                run_head.insert(seg.name.as_str(), first.name.as_str());
            }
        }
    }
    let mut dedup_sides: Vec<SideDecided> = Vec::with_capacity(decided.sides.len());
    for mut s in std::mem::take(&mut decided.sides) {
        if let Some(&head) = run_head.get(s.side.other.as_str()) {
            s.side.other = head.to_string();
        }
        if !dedup_sides.iter().any(|e| {
            e.side.via == s.side.via
                && e.side.layer == s.side.layer
                && e.side.other == s.side.other
                && e.side.shape == s.side.shape
                && e.side.relation == s.side.relation
        }) {
            dedup_sides.push(s);
        }
    }
    decided.sides = dedup_sides;
    decided.crossings = std::mem::take(&mut decided.crossings)
        .into_iter()
        .map(|mut c| {
            if let Some(&head) = run_head.get(c.owner.as_str()) {
                c.owner = head.to_string();
            }
            c
        })
        .collect();
}

#[cfg(test)]
#[path = "joins_tests.rs"]
mod tests;
