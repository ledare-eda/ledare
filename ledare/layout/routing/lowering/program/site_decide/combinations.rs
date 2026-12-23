// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Multi-orbit interaction discovery (Tarjan 2-edge-connected components on
//! `G_comb` + per-choice orbit sets), co-active combination target checking,
//! base/private cut-choice keep guards, and on-demand combined option-row
//! assembly (`ComboCache`).

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::row;
use exact::Ordered;
use graph_footprints::{Pads, assembled};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use metric::Solver;
use request::Request;
use via_rows::OptionRows;

use super::guards::cartesian_product;
use super::{Context, State};
use crate::Error;
use crate::site_locals::{
    BaseOrder, ComboTargets, Given, Local, base_orders, base_stated, combo_targets_check,
    narrowed_base_choices,
};

pub(super) type CutDrops = Ordered<String, BTreeSet<String>>;

/// Output of multi-orbit cut-choice combination checks and single-orbit
/// complete-drop reconciliation.
pub(super) struct ComboOutcome {
    pub(super) always_dropped_choices: BTreeSet<String>,
    pub(super) base_keep_guard: Ordered<String, String>,
    pub(super) always_dropped_priv_choices: BTreeSet<String>,
    pub(super) priv_keep_guard: Ordered<String, String>,
    pub(super) priv_drop_combo_lits: Ordered<String, Vec<String>>,
    pub(super) joint_dropped_choices: Vec<(Vec<usize>, BTreeSet<String>)>,
    pub(super) joint_dropped_cuts: Vec<(Vec<usize>, CutDrops)>,
}

/// The model of several orbits' alternatives taken together
/// (`combo_base_option_rows`): its option rows, its pads, and the layout's
/// orders of base items as its shapes stand them.
pub(super) struct Combination {
    pub(super) option_rows: OptionRows,
    pub(super) pads: Pads,
    pub(super) base_orders: Vec<BaseOrder>,
}

/// Memoized cache of co-active multi-orbit partial assemblies.
#[derive(Default)]
pub(super) struct ComboCache {
    entries: HashMap<Vec<usize>, Option<Combination>>,
}

impl ComboCache {
    pub(super) fn get(&self, active: &[usize]) -> Option<&Option<Combination>> {
        self.entries.get(active)
    }

    pub(super) fn get_or_build<S: Solver + Clone>(
        &mut self,
        ctx: &Context<'_, S>,
        active: &[usize],
    ) -> Result<Option<&Combination>, Error> {
        if !self.entries.contains_key(active) {
            let built = combo_base_option_rows(ctx.given, ctx.locals, active, ctx.solver.clone())?;
            self.entries.insert(active.to_vec(), built);
        }
        Ok(self.entries.get(active).expect("cached combo").as_ref())
    }
}

/// Super-graph `G_all` combining base connectivity and every live alternative's
/// private edges, used to isolate small interacting orbit sets.
struct SuperGraph<'a> {
    base_standing: HashMap<&'a str, &'a str>,
    parent: HashMap<(String, String), (String, String)>,
    layer_edges: HashMap<String, Vec<(String, String, Option<usize>)>>,
    standing_touching_orbits: HashMap<&'a str, BTreeSet<usize>>,
}

impl<'a> SuperGraph<'a> {
    fn standing_base(&self, name: &str) -> String {
        self.base_standing
            .get(name)
            .copied()
            .unwrap_or(name)
            .to_string()
    }

    fn uf_find(&mut self, mut key: (String, String)) -> (String, String) {
        loop {
            let up = self
                .parent
                .entry(key.clone())
                .or_insert_with(|| key.clone())
                .clone();
            if up == key {
                return key;
            }
            key = up;
        }
    }

    fn add_edge(&mut self, layer: String, a: String, b: String, orbit: Option<usize>) {
        if a == b {
            return;
        }
        let ra = self.uf_find((a.clone(), layer.clone()));
        let rb = self.uf_find((b.clone(), layer.clone()));
        self.parent.insert(ra, rb);
        self.layer_edges
            .entry(layer)
            .or_default()
            .push((a, b, orbit));
    }

    fn build<S: Solver + Clone>(ctx: &'a Context<'a, S>) -> Self {
        let read = ctx.read;
        let mut base_standing: HashMap<&'a str, &'a str> = HashMap::new();
        for n in &read.graph.nodes {
            let name = proofs::name(n);
            let at = match &n.kind {
                Some(Kind::Via(v)) => match &v.at {
                    Some(at) if !at.is_empty() => at.as_str(),
                    _ => name,
                },
                _ => name,
            };
            base_standing.insert(name, at);
        }
        let mut g = Self {
            base_standing,
            parent: HashMap::new(),
            layer_edges: HashMap::new(),
            standing_touching_orbits: HashMap::new(),
        };
        for s in &read.graph.segments {
            let (a, b) = (g.standing_base(&s.start), g.standing_base(&s.end));
            g.add_edge(s.layer.clone(), a, b, None);
        }
        for n in &read.graph.nodes {
            if let Some(Kind::Via(v)) = &n.kind
                && let Some(on) = v.on.as_option()
                && let Some(layer) = read
                    .tracks
                    .get(v.name.as_str())
                    .and_then(|t| {
                        t.run
                            .as_ref()
                            .and_then(|r| r.first())
                            .map(|s| s.layer.as_str())
                    })
                    .or_else(|| (!on.layer.is_empty()).then_some(on.layer.as_str()))
            {
                let (a, b) = (g.standing_base(&v.name), g.standing_base(&on.first));
                g.add_edge(layer.to_string(), a, b, None);
            }
        }
        for cg in &read.graph.copper_groups {
            let points: Vec<String> = cg
                .members
                .iter()
                .map(
                    |m| match read.graph.segments.iter().find(|s| s.name == *m) {
                        Some(s) => g.standing_base(&s.start),
                        None => g.standing_base(m),
                    },
                )
                .collect();
            if let Some((first, rest)) = points.split_first() {
                for p in rest {
                    g.add_edge(cg.layer.clone(), first.clone(), p.clone(), None);
                }
            }
        }
        for a in &read.graph.accesses {
            if let Some(n) = read
                .graph
                .nodes
                .iter()
                .find(|n| proofs::name(n) == a.pin.as_str())
                && let Some(Kind::Pin(pin)) = &n.kind
                && let Some(window) = ctx.given.pins.get(pin.source.as_str())
            {
                let (p, l) = (g.standing_base(&a.pin), g.standing_base(&a.landing));
                g.add_edge(window.layer.clone(), p, l, None);
            }
        }
        let pin_pieces = proofs::pin_pieces_with_regions(
            &read.terminals,
            Some(&read.checked_pins),
            &read.base_shapes,
            &[],
        )
        .0;
        let mut piece_first: HashMap<(String, usize), String> = HashMap::new();
        for n in &read.graph.nodes {
            if let Some(Kind::Pin(pin)) = &n.kind
                && let Some(window) = ctx.given.pins.get(pin.source.as_str())
                && let Some(&piece) = pin_pieces.get(pin.name.as_str())
            {
                let key = (window.layer.clone(), piece);
                if let Some(first) = piece_first.get(&key) {
                    g.add_edge(window.layer.clone(), first.clone(), pin.name.clone(), None);
                } else {
                    piece_first.insert(key, pin.name.clone());
                }
            }
        }
        for &n in ctx.live {
            let o = ctx.locals[n].orbit;
            for (layer, a, b) in &ctx.locals[n].priv_edges {
                g.add_edge(layer.clone(), a.clone(), b.clone(), Some(o));
                g.standing_touching_orbits
                    .entry(a.as_str())
                    .or_default()
                    .insert(o);
                g.standing_touching_orbits
                    .entry(b.as_str())
                    .or_default()
                    .insert(o);
            }
        }
        g
    }
}

/// Iterative Tarjan bridge-finding and 2-edge-connected components on an
/// undirected multigraph of `n_verts` vertices and `edges` `(u, w)`.
fn two_edge_components(n_verts: usize, edges: &[(usize, usize)]) -> (Vec<usize>, usize, Vec<bool>) {
    let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_verts];
    for (eid, &(u, w)) in edges.iter().enumerate() {
        adj[u].push((w, eid));
        adj[w].push((u, eid));
    }
    let mut disc: Vec<usize> = vec![usize::MAX; n_verts];
    let mut low: Vec<usize> = vec![0; n_verts];
    let mut is_bridge: Vec<bool> = vec![false; edges.len()];
    let mut timer = 0usize;
    for start in 0..n_verts {
        if disc[start] != usize::MAX {
            continue;
        }
        disc[start] = timer;
        low[start] = timer;
        timer += 1;
        let mut stack: Vec<(usize, usize, usize)> = vec![(start, usize::MAX, 0)];
        while let Some((u, peid, idx)) = stack.last_mut() {
            let (u, peid) = (*u, *peid);
            if *idx < adj[u].len() {
                let (w, eid) = adj[u][*idx];
                *idx += 1;
                if eid == peid {
                    continue;
                }
                if disc[w] == usize::MAX {
                    disc[w] = timer;
                    low[w] = timer;
                    timer += 1;
                    stack.push((w, eid, 0));
                } else {
                    low[u] = low[u].min(disc[w]);
                }
            } else {
                stack.pop();
                if let Some(&(p, _, _)) = stack.last() {
                    low[p] = low[p].min(low[u]);
                    if low[u] > disc[p] {
                        is_bridge[peid] = true;
                    }
                }
            }
        }
    }
    let mut comp_of: Vec<usize> = vec![usize::MAX; n_verts];
    let mut num_comps = 0usize;
    for start in 0..n_verts {
        if comp_of[start] != usize::MAX {
            continue;
        }
        let cid = num_comps;
        num_comps += 1;
        comp_of[start] = cid;
        let mut q = vec![start];
        while let Some(u) = q.pop() {
            for &(w, eid) in &adj[u] {
                if !is_bridge[eid] && comp_of[w] == usize::MAX {
                    comp_of[w] = cid;
                    q.push(w);
                }
            }
        }
    }
    (comp_of, num_comps, is_bridge)
}

struct GVia {
    name: String,
    standing: String,
    orbit: Option<usize>,
}

type UfNode = (String, String);
type ParKey = (String, String, String, UfNode, UfNode);

struct ViaStack<'a> {
    name: &'a str,
    standing: &'a str,
    bottom: &'a str,
    top: &'a str,
    orbit: Option<usize>,
}

fn push_via_stack(
    tech: &tech::Tech,
    graph: &mut SuperGraph<'_>,
    par_buckets: &mut Ordered<ParKey, Vec<GVia>>,
    via: ViaStack<'_>,
) -> Result<(), Error> {
    let cuts_spec = &tech.pdk().layout.cuts;
    let mut bottom = via.bottom.to_string();
    for idx in tech.stack(via.bottom, via.top)? {
        let cut = &cuts_spec[idx];
        let low = std::mem::replace(&mut bottom, cut.above.clone());
        let r_low = graph.uf_find((via.standing.to_string(), low.clone()));
        let r_high = graph.uf_find((via.standing.to_string(), bottom.clone()));
        par_buckets
            .setdefault(
                (cut.name.clone(), low, bottom.clone(), r_low, r_high),
                Vec::new,
            )
            .push(GVia {
                name: via.name.to_string(),
                standing: via.standing.to_string(),
                orbit: via.orbit,
            });
    }
    Ok(())
}

fn build_parallel_buckets<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    graph: &mut SuperGraph<'_>,
) -> Result<Ordered<ParKey, Vec<GVia>>, Error> {
    let mut par_buckets: Ordered<ParKey, Vec<GVia>> = Ordered::new();
    let single_nets = statements::single_nets(&ctx.given.request.stated);
    for n in &ctx.read.graph.nodes {
        if let Some(Kind::Via(v)) = &n.kind {
            if ctx
                .read
                .nets
                .get(v.name.as_str())
                .is_some_and(|net| single_nets.contains(net))
            {
                continue;
            }
            let st = graph.standing_base(&v.name);
            push_via_stack(
                ctx.given.tech,
                graph,
                &mut par_buckets,
                ViaStack {
                    name: &v.name,
                    standing: &st,
                    bottom: &v.bottom,
                    top: &v.top,
                    orbit: None,
                },
            )?;
        }
    }
    for &n in ctx.live {
        let o = ctx.locals[n].orbit;
        for (v_name, st, v_bot, v_top) in &ctx.locals[n].priv_vias {
            push_via_stack(
                ctx.given.tech,
                graph,
                &mut par_buckets,
                ViaStack {
                    name: v_name,
                    standing: st,
                    bottom: v_bot,
                    top: v_top,
                    orbit: Some(o),
                },
            )?;
        }
    }
    Ok(par_buckets)
}

/// Filter one parallel-via bucket by Tarjan 2-edge-connected components on
/// `G_comb` so chains of single-layer-per-alt sites are bridges.
#[allow(clippy::too_many_arguments)]
fn filter_parallel_bucket<'a, S: Solver + Clone>(
    ctx: &Context<'_, S>,
    graph: &mut SuperGraph<'_>,
    alt_layers: &HashMap<usize, HashSet<&str>>,
    key: &ParKey,
    vias: &[GVia],
    active_choice_cuts: &HashSet<(String, String)>,
    base_choice_by_cut: &HashMap<(String, String), &'a str>,
    by_base_choice: &mut Ordered<&'a str, BTreeSet<usize>>,
    rule_a_sets: &mut Vec<BTreeSet<usize>>,
) {
    let (cut, low, high, r_low, r_high) = key;
    if vias.len() < 2
        || !vias
            .iter()
            .any(|v| active_choice_cuts.contains(&(v.name.clone(), cut.clone())))
    {
        return;
    }
    let both_in_one: HashSet<usize> = ctx
        .live
        .iter()
        .filter(|&&n| {
            alt_layers
                .get(&n)
                .is_some_and(|ls| ls.contains(low.as_str()) && ls.contains(high.as_str()))
        })
        .map(|&n| ctx.locals[n].orbit)
        .collect();
    let mut node_ids: HashMap<String, usize> = HashMap::new();
    let mut intern = |s: &str| -> usize {
        if let Some(&id) = node_ids.get(s) {
            return id;
        }
        let next = node_ids.len();
        node_ids.insert(s.to_string(), next);
        next
    };
    for v in vias {
        intern(v.standing.as_str());
    }
    let mut base_low: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut base_high: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut orb_both_low: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
    let mut orb_both_high: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
    let mut orb_single: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
    for (is_high, layer, root) in [(false, low, r_low), (true, high, r_high)] {
        let Some(edges_l) = graph.layer_edges.get(layer.as_str()).cloned() else {
            continue;
        };
        for (a, b, o) in &edges_l {
            if graph.uf_find((a.clone(), layer.clone())) != *root {
                continue;
            }
            let (u, w) = (intern(a.as_str()), intern(b.as_str()));
            if u == w {
                continue;
            }
            let (lo, hi) = if u < w { (u, w) } else { (w, u) };
            match o {
                None if is_high => {
                    base_high.insert((lo, hi));
                }
                None => {
                    base_low.insert((lo, hi));
                }
                Some(orb) if both_in_one.contains(orb) && is_high => {
                    orb_both_high.insert((*orb, lo, hi));
                }
                Some(orb) if both_in_one.contains(orb) => {
                    orb_both_low.insert((*orb, lo, hi));
                }
                Some(orb) => {
                    orb_single.insert((*orb, lo, hi));
                }
            }
        }
    }
    let mut comb_edges: Vec<(usize, usize)> = Vec::new();
    let mut comb_orbits: Vec<Option<usize>> = Vec::new();
    for (u, w) in base_low.into_iter().chain(base_high) {
        comb_edges.push((u, w));
        comb_orbits.push(None);
    }
    for (orb, u, w) in orb_both_low
        .into_iter()
        .chain(orb_both_high)
        .chain(orb_single)
    {
        comb_edges.push((u, w));
        comb_orbits.push(Some(orb));
    }
    let (comp_of, num_comps, is_bridge) = two_edge_components(node_ids.len(), &comb_edges);
    let mut vias_by_comp: Vec<Vec<&GVia>> = vec![Vec::new(); num_comps];
    for v in vias {
        vias_by_comp[comp_of[node_ids[v.standing.as_str()]]].push(v);
    }
    let mut orbits_by_comp: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); num_comps];
    for (eid, (&(u, w), &orb)) in comb_edges.iter().zip(&comb_orbits).enumerate() {
        if !is_bridge[eid]
            && let Some(o) = orb
            && comp_of[u] == comp_of[w]
        {
            orbits_by_comp[comp_of[u]].insert(o);
        }
    }
    for cid in 0..num_comps {
        let cv = &vias_by_comp[cid];
        if cv.len() < 2
            || !cv
                .iter()
                .any(|v| active_choice_cuts.contains(&(v.name.clone(), cut.clone())))
        {
            continue;
        }
        let mut orbits = std::mem::take(&mut orbits_by_comp[cid]);
        for v in cv {
            if let Some(o) = v.orbit {
                orbits.insert(o);
            }
        }
        if orbits.len() < 2 {
            continue;
        }
        let mut attached_base = false;
        for v in cv {
            if let Some(&bc_name) = base_choice_by_cut.get(&(v.name.clone(), cut.clone())) {
                by_base_choice
                    .setdefault(bc_name, BTreeSet::new)
                    .extend(orbits.iter().copied());
                attached_base = true;
            }
        }
        if !attached_base {
            rule_a_sets.push(orbits);
        }
    }
}

/// Rules B, C, and D: group multi-orbit direct interactions per base choice.
fn collect_rules_bcd<'a, S: Solver + Clone>(
    ctx: &'a Context<'a, S>,
    graph: &SuperGraph<'_>,
    by_base_choice: &mut Ordered<&'a str, BTreeSet<usize>>,
) {
    if !ctx.given.request.graph.widths.is_empty() {
        let width_nets: HashSet<&str> = ctx
            .given
            .request
            .graph
            .widths
            .iter()
            .flat_map(|w| w.nets.iter().map(String::as_str))
            .collect();
        for bc in ctx.given.every {
            let mut orbits = BTreeSet::new();
            for (v, _) in &bc.members {
                if !ctx
                    .read
                    .nets
                    .get(v.as_str())
                    .is_some_and(|net| width_nets.contains(net.as_str()))
                {
                    continue;
                }
                let st = graph.standing_base(v);
                if let Some(os) = graph.standing_touching_orbits.get(st.as_str()) {
                    orbits.extend(os.iter().copied());
                }
            }
            if orbits.len() >= 2 {
                by_base_choice
                    .setdefault(bc.name.as_str(), BTreeSet::new)
                    .extend(orbits);
            }
        }
    }
    for bc in ctx.given.every {
        let mut orbits = BTreeSet::new();
        for &n in ctx.live {
            if bc
                .members
                .iter()
                .any(|(v, _)| ctx.locals[n].dropped_base_cuts.contains_key(v.as_str()))
            {
                orbits.insert(ctx.locals[n].orbit);
            }
        }
        if orbits.len() >= 2 {
            by_base_choice
                .setdefault(bc.name.as_str(), BTreeSet::new)
                .extend(orbits);
        }
    }
    let two_cut_vias: HashSet<String> = statements::stated_two_cut_vias(&ctx.given.request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    if !two_cut_vias.is_empty() {
        for bc in ctx.given.every {
            if !bc.members.iter().any(|(v, _)| two_cut_vias.contains(v)) {
                continue;
            }
            let mut orbits = BTreeSet::new();
            for (v, _) in &bc.members {
                let st = graph.standing_base(v);
                if let Some(os) = graph.standing_touching_orbits.get(st.as_str()) {
                    orbits.extend(os.iter().copied());
                }
            }
            if orbits.len() >= 2 {
                by_base_choice
                    .setdefault(bc.name.as_str(), BTreeSet::new)
                    .extend(orbits);
            }
        }
    }
}

fn maximal_orbit_sets(sets: impl IntoIterator<Item = BTreeSet<usize>>) -> Vec<BTreeSet<usize>> {
    let mut maximal_sets: Vec<BTreeSet<usize>> = Vec::new();
    for set in sets {
        if set.len() < 2 || maximal_sets.iter().any(|other| set.is_subset(other)) {
            continue;
        }
        maximal_sets.retain(|other| !other.is_subset(&set));
        maximal_sets.push(set);
    }
    maximal_sets
}

fn find_interacting_orbit_sets<S: Solver + Clone>(
    ctx: &Context<'_, S>,
) -> Result<Vec<BTreeSet<usize>>, Error> {
    let mut graph = SuperGraph::build(ctx);
    let mut active_choice_cuts: HashSet<(String, String)> = HashSet::new();
    let mut base_choice_by_cut: HashMap<(String, String), &str> = HashMap::new();
    for bc in ctx.given.every {
        for (v, cuts) in &bc.members {
            for cut in cuts {
                active_choice_cuts.insert((v.clone(), cut.clone()));
                base_choice_by_cut.insert((v.clone(), cut.clone()), bc.name.as_str());
            }
        }
    }
    for &n in ctx.live {
        for pc in &ctx.locals[n].choices {
            for (v, cuts) in &pc.members {
                for cut in cuts {
                    active_choice_cuts.insert((v.clone(), cut.clone()));
                }
            }
        }
    }
    let mut alt_layers: HashMap<usize, HashSet<&str>> = HashMap::new();
    for &n in ctx.live {
        let entry = alt_layers.entry(n).or_default();
        for (layer, _, _) in &ctx.locals[n].priv_edges {
            entry.insert(layer.as_str());
        }
    }
    let par_buckets = build_parallel_buckets(ctx, &mut graph)?;
    let mut by_base_choice: Ordered<&str, BTreeSet<usize>> = Ordered::new();
    let mut rule_a_sets: Vec<BTreeSet<usize>> = Vec::new();
    for (key, vias) in par_buckets.iter() {
        filter_parallel_bucket(
            ctx,
            &mut graph,
            &alt_layers,
            key,
            vias,
            &active_choice_cuts,
            &base_choice_by_cut,
            &mut by_base_choice,
            &mut rule_a_sets,
        );
    }
    collect_rules_bcd(ctx, &graph, &mut by_base_choice);

    Ok(maximal_orbit_sets(
        rule_a_sets
            .into_iter()
            .chain(by_base_choice.iter().map(|(_, s)| s.clone())),
    ))
}

struct ComboOk {
    combo: Vec<usize>,
    dropped_base_choices: BTreeSet<String>,
    dropped_priv_choices: BTreeSet<String>,
}

fn or_combo_guards<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combos: &[&ComboOk],
    and_reason: &str,
    or_reason: &str,
    names: &[String],
) -> Result<String, Error> {
    let mut lits = Vec::with_capacity(combos.len());
    for c in combos {
        let alts: Vec<String> = c
            .combo
            .iter()
            .map(|&n| ctx.locals[n].guard.clone())
            .collect();
        lits.push(state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &alts,
            and_reason,
            names,
        )?);
    }
    state
        .guards
        .or_disjoint(&mut state.found.constraints, &lits, or_reason, names)
}

struct ComboAccum {
    always_dropped_choices: BTreeSet<String>,
    combo_base_keep_guards: Ordered<String, Vec<String>>,
    always_dropped_priv_choices: BTreeSet<String>,
    priv_keep_guards: Ordered<String, Vec<String>>,
    priv_drop_combo_lits: Ordered<String, Vec<String>>,
    joint_dropped_choices: Vec<(Vec<usize>, BTreeSet<String>)>,
    joint_dropped_cuts: Vec<(Vec<usize>, CutDrops)>,
}

fn evaluate_orbit_combo_set<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    comp: BTreeSet<usize>,
    acc: &mut ComboAccum,
) -> Result<(), Error> {
    let comp_orbits: Vec<usize> = comp.into_iter().collect();
    let orbit_live_alts: Vec<Vec<usize>> = comp_orbits
        .iter()
        .map(|&o| {
            ctx.live
                .iter()
                .copied()
                .filter(|&n| ctx.locals[n].orbit == o)
                .collect()
        })
        .collect();
    let combos = cartesian_product(&orbit_live_alts, 256).map_err(|state_count| {
        Error::Layout(format!(
            "too many co-active site combinations ({state_count}) sharing cut-choice nets"
        ))
    })?;
    let mut refused: Vec<(Vec<usize>, String)> = Vec::new();
    let mut ok: Vec<ComboOk> = Vec::new();
    for combo in combos {
        match combo_targets_check(ctx.given, ctx.locals, &combo)? {
            ComboTargets::Refused(why) => refused.push((combo, why)),
            ComboTargets::Ok {
                dropped_base_choices,
                dropped_base_cuts,
                dropped_priv_choices,
                dropped_priv_cuts,
            } => {
                let mut all_choices = dropped_base_choices.clone();
                all_choices.extend(dropped_priv_choices.iter().cloned());
                if !all_choices.is_empty() {
                    acc.joint_dropped_choices.push((combo.clone(), all_choices));
                }
                let mut all_cuts = dropped_base_cuts;
                for (v, cuts) in dropped_priv_cuts.iter() {
                    all_cuts
                        .setdefault(v.clone(), BTreeSet::new)
                        .extend(cuts.iter().cloned());
                }
                if !all_cuts.is_empty() {
                    acc.joint_dropped_cuts.push((combo.clone(), all_cuts));
                }
                ok.push(ComboOk {
                    combo,
                    dropped_base_choices,
                    dropped_priv_choices,
                });
            }
        }
    }
    if ok.is_empty() {
        let site_names: Vec<String> = comp_orbits
            .iter()
            .map(|&o| {
                ctx.given.sites.graph.sites[ctx.given.sites.orbits[o].sites[0]]
                    .name
                    .clone()
            })
            .collect();
        let why: Vec<String> = refused
            .iter()
            .map(|(combo, reason)| {
                let names: Vec<&str> = combo
                    .iter()
                    .map(|&n| ctx.locals[n].choice[0].1.as_str())
                    .collect();
                format!("{}: {reason}", names.join("+"))
            })
            .collect();
        return Err(Error::Layout(format!(
            "sites {}: none of their combinations can be drawn: {}",
            site_names.join(", "),
            why.join("; ")
        )));
    }
    for (combo, why) in &refused {
        let names: Vec<String> = combo
            .iter()
            .map(|&n| ctx.locals[n].choice[0].0.clone())
            .collect();
        let terms: Vec<(String, i128)> = combo
            .iter()
            .map(|&n| (ctx.locals[n].guard.clone(), -1))
            .collect();
        let cnt = i128::try_from(combo.len()).expect("a count");
        state.found.constraints.add_row(row(
            terms,
            1 - cnt,
            None,
            &format!("co-active site alternatives refused: {why}"),
            &names,
            "",
            "",
        )?);
    }
    record_combo_keep_guards(ctx, state, &orbit_live_alts, &ok, acc)
}

fn record_combo_keep_guards<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    orbit_live_alts: &[Vec<usize>],
    ok: &[ComboOk],
    acc: &mut ComboAccum,
) -> Result<(), Error> {
    for bc in ctx.given.every {
        if !ok.iter().any(|c| c.dropped_base_choices.contains(&bc.name)) {
            continue;
        }
        let keeping: Vec<&ComboOk> = ok
            .iter()
            .filter(|c| !c.dropped_base_choices.contains(&bc.name))
            .collect();
        if keeping.is_empty() {
            acc.always_dropped_choices.insert(bc.name.clone());
            continue;
        }
        let state_names: Vec<String> = bc.members.iter().map(|(v, _)| v.clone()).collect();
        let g = or_combo_guards(
            ctx,
            state,
            &keeping,
            "base choice multi-orbit keeping state",
            "base choice multi-orbit active indicator",
            &state_names,
        )?;
        acc.combo_base_keep_guards
            .setdefault(bc.name.clone(), Vec::new)
            .push(g);
    }
    for alts in orbit_live_alts {
        for &n in alts {
            for pc in &ctx.locals[n].choices {
                let with_n: Vec<&ComboOk> = ok.iter().filter(|c| c.combo.contains(&n)).collect();
                let dropping: Vec<&ComboOk> = with_n
                    .iter()
                    .copied()
                    .filter(|c| c.dropped_priv_choices.contains(&pc.name))
                    .collect();
                if dropping.is_empty() {
                    continue;
                }
                let keeping: Vec<&ComboOk> = with_n
                    .iter()
                    .copied()
                    .filter(|c| !c.dropped_priv_choices.contains(&pc.name))
                    .collect();
                if keeping.is_empty() {
                    acc.always_dropped_priv_choices.insert(pc.name.clone());
                    continue;
                }
                let state_names: Vec<String> = pc.members.iter().map(|(v, _)| v.clone()).collect();
                let g_priv_keep = or_combo_guards(
                    ctx,
                    state,
                    &keeping,
                    "private choice multi-orbit keeping state",
                    "private choice multi-orbit active indicator",
                    &state_names,
                )?;
                acc.priv_keep_guards
                    .setdefault(pc.name.clone(), Vec::new)
                    .push(g_priv_keep);
                let dst = acc
                    .priv_drop_combo_lits
                    .setdefault(pc.name.clone(), Vec::new);
                for c in dropping {
                    let lits: Vec<String> = c
                        .combo
                        .iter()
                        .map(|&m| ctx.locals[m].guard.clone())
                        .collect();
                    let lit = state.guards.and_lits(
                        &mut state.found.constraints,
                        &mut state.ordering.boths,
                        &lits,
                        "private choice multi-orbit dropping state",
                        &state_names,
                    )?;
                    if !dst.contains(&lit) {
                        dst.push(lit);
                    }
                }
            }
        }
    }
    Ok(())
}

fn resolve_base_keep_guards<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
    combo_base_keep_guards: &Ordered<String, Vec<String>>,
    always_dropped_choices: &mut BTreeSet<String>,
) -> Result<Ordered<String, String>, Error> {
    let mut base_keep_guard: Ordered<String, String> = Ordered::new();
    for bc in ctx.given.every {
        if always_dropped_choices.contains(&bc.name) {
            continue;
        }
        let drop_alts: BTreeSet<usize> = ctx
            .live
            .iter()
            .copied()
            .filter(|&n| ctx.locals[n].dropped_base_choices.contains(&bc.name))
            .collect();
        let mut keep_factors: Vec<String> = Vec::new();
        let mut impossible = false;
        if !drop_alts.is_empty() {
            let drop_orbits: Vec<usize> = drop_alts
                .iter()
                .map(|&n| ctx.locals[n].orbit)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for &o in &drop_orbits {
                let keepers: Vec<usize> = ctx
                    .live
                    .iter()
                    .copied()
                    .filter(|&m| ctx.locals[m].orbit == o && !drop_alts.contains(&m))
                    .collect();
                if keepers.is_empty() {
                    impossible = true;
                    break;
                }
                keep_factors.push(state.guards.or_alts(
                    &mut state.found.constraints,
                    ctx.locals,
                    &keepers,
                    "base choice active-orbit indicator",
                )?);
            }
        }
        if impossible {
            always_dropped_choices.insert(bc.name.clone());
            continue;
        }
        if let Some(comp_guards) = combo_base_keep_guards.get(bc.name.as_str()) {
            keep_factors.extend(comp_guards.iter().cloned());
        }
        if keep_factors.is_empty() {
            continue;
        }
        let state_names: Vec<String> = bc.members.iter().map(|(v, _)| v.clone()).collect();
        let g_keep = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            &keep_factors,
            "base choice active-state",
            &state_names,
        )?;
        base_keep_guard.insert(bc.name.clone(), g_keep);
    }
    Ok(base_keep_guard)
}

/// Evaluate every interacting multi-orbit combination set for target losses
/// and `two_cuts` refusals, bar refused combinations, and resolve base and
/// private cut-choice keep guards.
pub(super) fn check_multi_orbit_combinations<S: Solver + Clone>(
    ctx: &Context<'_, S>,
    state: &mut State<'_, '_, S>,
) -> Result<ComboOutcome, Error> {
    let mut acc = ComboAccum {
        always_dropped_choices: BTreeSet::new(),
        combo_base_keep_guards: Ordered::new(),
        always_dropped_priv_choices: BTreeSet::new(),
        priv_keep_guards: Ordered::new(),
        priv_drop_combo_lits: Ordered::new(),
        joint_dropped_choices: Vec::new(),
        joint_dropped_cuts: Vec::new(),
    };
    for comp in find_interacting_orbit_sets(ctx)? {
        evaluate_orbit_combo_set(ctx, state, comp, &mut acc)?;
    }

    let mut priv_keep_guard: Ordered<String, String> = Ordered::new();
    for (pc_name, factors) in acc.priv_keep_guards.iter() {
        if acc.always_dropped_priv_choices.contains(pc_name) {
            continue;
        }
        let g_keep = state.guards.and_lits(
            &mut state.found.constraints,
            &mut state.ordering.boths,
            factors,
            "private choice active-state",
            std::slice::from_ref(pc_name),
        )?;
        priv_keep_guard.insert(pc_name.clone(), g_keep);
    }
    let base_keep_guard = resolve_base_keep_guards(
        ctx,
        state,
        &acc.combo_base_keep_guards,
        &mut acc.always_dropped_choices,
    )?;

    Ok(ComboOutcome {
        always_dropped_choices: acc.always_dropped_choices,
        base_keep_guard,
        always_dropped_priv_choices: acc.always_dropped_priv_choices,
        priv_keep_guard,
        priv_drop_combo_lits: acc.priv_drop_combo_lits,
        joint_dropped_choices: acc.joint_dropped_choices,
        joint_dropped_cuts: acc.joint_dropped_cuts,
    })
}

fn combo_base_option_rows<S: Solver + Clone>(
    given: &Given<'_>,
    locals: &[Local<S>],
    active_touching: &[usize],
    solver: S,
) -> Result<Option<Combination>, Error> {
    let sites = given.sites;
    let choice: Vec<(String, String)> = active_touching
        .iter()
        .flat_map(|&n| locals[n].choice.iter().cloned())
        .collect();
    let release = crate::release_context(given.tech, given.pins);
    let (mut graph, stated) =
        match sites::materialized(sites, &given.request.stated, &choice, false, Some(&release)) {
            Ok(found) => found,
            Err(_) => return Ok(None),
        };
    if !graph.sites.is_empty() {
        let pending: HashSet<&str> = graph
            .sites
            .iter()
            .flat_map(|s| s.images.iter().map(|i| i.correspondence.as_str()))
            .chain(
                sites
                    .graph
                    .correspondences
                    .iter()
                    .filter(|c| {
                        c.pairs.iter().any(|p| {
                            sites.slot_site(&p.first).is_some()
                                || sites.slot_site(&p.second).is_some()
                        })
                    })
                    .map(|c| c.name.as_str()),
            )
            .collect();
        graph
            .correspondences
            .retain(|c| !c.pairs.is_empty() || !pending.contains(c.name.as_str()));
    }
    let private = crate::site_locals::private_items(sites, &choice);
    let objects = given.base.objects.clone().unwrap_or_default();
    let (local_stated, of_base) = base_stated(stated, &private, &graph, &objects);
    let request = Request {
        graph,
        stated: local_stated,
        ..given.base.clone()
    };
    let (graph, _) = open_orders::stated_orders(&request, &request.graph, &objects);
    let non_fatal = |e: Error| -> Result<Option<Combination>, Error> {
        match e {
            Error::Layout(_)
            | Error::Geometry(_)
            | Error::Cell(_)
            | Error::Constraint {
                error: metric::Error::Constraint { .. },
                ..
            }
            | Error::Metric(metric::Error::Constraint { .. } | metric::Error::Refused(_)) => {
                Ok(None)
            }
            other => Err(other),
        }
    };
    let mut read = match reading::read(&request, &graph, given.pins, given.objects, given.tech) {
        Ok(r) => r,
        Err(e) => return non_fatal(Error::from(e)),
    };
    let mut held_rows =
        match reading::rows_held(&request, &read.graph, given.pins, &read.objects, true) {
            Ok(h) => h,
            Err(e) => return non_fatal(Error::from(e)),
        };
    crate::site_locals::room_freed(&mut held_rows, given.room);
    let every = match narrowed_base_choices(given, &request, &read.graph, &read) {
        Ok(every) => every,
        Err(e) => return non_fatal(e),
    };
    let asm = match assembled(
        &mut read, &held_rows, given.pins, &every, None, false, false, true, None, solver,
    ) {
        Ok(a) => a,
        Err(e) => return non_fatal(Error::from(e)),
    };
    let held = match base_orders(&asm.constraints, &asm.order_spaces, &of_base) {
        Ok(found) => found,
        Err(e) => return non_fatal(e),
    };
    Ok(Some(Combination {
        option_rows: asm.option_rows,
        pads: asm.pad_sets,
        base_orders: held,
    }))
}

#[cfg(test)]
#[path = "combinations_tests.rs"]
mod tests;
