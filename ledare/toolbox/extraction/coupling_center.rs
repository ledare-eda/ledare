// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Coupling capacitances on port-less multi-node resistive nets moved from
//! Magic's single arbitrary attachment node (`capsnode`) to the net's
//! electrical centre (proposals/frame_fill.md, step 21; decisions/signoff.md,
//! "Each net keeps the capacitance Magic extracts for it, ...").
//!
//! When Magic's `extresist` splits a net into a resistor network, it moves the
//! net's substrate capacitance across its subnodes, but leaves all inter-net
//! coupling and floating-fill coupling lumped on one arbitrary `capsnode`. On
//! an internal (port-less) symmetric net such as a comparator's `tail`, that
//! lumping can put tens of femtofarads on one side of the symmetry axis and
//! inject a millivolt-scale systematic offset.
//!
//! This pass runs after `small_resistors::fold` (so every remaining resistor
//! has finite positive resistance `>= 1 mΩ`) and before `floating::eliminate`
//! (so floating-fill couplings are centred too before Schur-complement
//! elimination turns them into symmetric substrate and inter-net terms).
//!
//! Only a port-less multi-node resistive component whose non-substrate
//! coupling capacitors all touch a single subnode is moved; any net whose
//! coupling is already spread across two or more subnodes, and every ported or
//! substrate net, is left untouched. Each moved component's electrical centre
//! is its 1-median minimizing `Σ_j w_j R_eff(i, j)` weighted by device
//! terminal multiplicity (falling back to pre-fill substrate capacitance, then
//! uniform node weights if a net has no device terminals), splitting equally
//! across all nodes within `REL_TOL` (0.1 %) of the minimum cost.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use magic_netlist::{Card as Parsed, Item, Spice};
use net_names::{Card, Raised};

use crate::floating;

#[cfg(test)]
#[path = "coupling_center_tests.rs"]
mod tests;

/// Relative tolerance for near-tied electrical medians: every node whose
/// weighted mean effective resistance is within 0.1 % of the minimum receives
/// an equal share of the net's relocated coupling capacitance.
const REL_TOL: f64 = 0.001;

/// Absolute guard added to the near-tie threshold so zero-cost degenerate
/// networks still tie cleanly against floating-point noise.
const ABS_TOL: f64 = 1e-12;

/// Tight relative tolerance used as a second-stage secondary tie-break when
/// the 0.1 % band on unweighted `Σ R_eff` still exceeds [`MAX_TIE_SET`] (for
/// example on a very long uniform resistive chain).
const TIGHT_TIE_TOL: f64 = 1e-9;

/// Maximum subnode count of a single port-less resistive component for dense
/// Cholesky centering. Above this cap the net is left as Magic lumped it and
/// counted in [`Centered::skipped_large`], bounding dense-matrix memory to
/// ~8 MiB.
///
/// Corpus measurement across all 59 blocks: largest port-less multi-node
/// resistive net is `ota_low_offset_sky130A`'s `x` at 375 subnodes (`fd_ota`
/// `nbias` is 112), so 1,024 leaves every current block unchanged.
pub const MAX_CENTER_NODES: usize = 1024;

/// Maximum number of near-tied 1-median subnodes receiving split coupling
/// capacitance on one net. Above this cap the primary tie set is narrowed by
/// the symmetric secondary criterion (least unweighted `Σ R_eff` over all
/// subnodes of the net); if more than `MAX_TIE_SET` subnodes still remain
/// tied, the net is left as Magic lumped it and counted in
/// [`Centered::skipped_ties`].
///
/// Corpus measurement at `REL_TOL = 0.1 %`: largest tie set across the
/// repository's 59 blocks is 2 (and 3 on `fd_ota` `sky130A`'s `cmfb`, `tail`,
/// `na`, `nb`), so keeping 16 bounds any net pair's split to at most 256 cards
/// while leaving every current block unchanged.
pub const MAX_TIE_SET: usize = 16;

/// Summary counters returned by [`center`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Centered {
    /// Guarded port-less resistive nets whose coupling was moved onto the
    /// electrical 1-median set.
    pub moved: usize,
    /// Guarded port-less resistive nets left as Magic lumped them because
    /// their subnode count exceeded [`MAX_CENTER_NODES`].
    pub skipped_large: usize,
    /// Guarded port-less resistive nets whose primary tie set exceeded
    /// [`MAX_TIE_SET`] and was narrowed by the symmetric secondary criterion.
    pub tie_broken: usize,
    /// Guarded port-less resistive nets left as Magic lumped them because
    /// even after secondary tie-breaking more than [`MAX_TIE_SET`] subnodes
    /// remained tied.
    pub skipped_ties: usize,
}

/// One resistor edge inside a resistive component, by indices into the
/// component's sorted node list.
struct Edge {
    a: usize,
    b: usize,
    ohms: f64,
}

/// Outcome of electrical 1-median selection on one guarded component.
enum MedianOutcome {
    Selected {
        medians: Vec<String>,
        tie_broken: bool,
    },
    TooManyTies,
}

/// Whether `node` is a substrate node (either listed by Magic's `.ext`
/// `substrate` records in `kept`, or SPICE's global ground `"0"`).
fn is_substrate(node: &str, kept: &HashSet<String>) -> bool {
    node == "0" || kept.contains(node)
}

/// Formats a non-negative capacitance in farads as femtofarads to nine
/// significant digits, matching `floating::written` for all capacitances at or
/// above `1e-21 F` while still preserving tiny split shares down to positive
/// finite floats so net-pair capacitance is conserved to the printed precision.
fn format_farads(farads: f64) -> String {
    if farads == 0.0 {
        return "0".to_string();
    }
    format!("{}f", python_format::format_general(farads * 1e15, 9))
}

/// Solves `L * L^T * x = rhs` in place using the lower-triangular Cholesky
/// factor `l` (`m × m`, row-major).
fn solve_cholesky(l: &[f64], m: usize, rhs: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0_f64; m];
    for i in 0..m {
        let mut sum = rhs[i];
        for k in 0..i {
            sum -= l[i * m + k] * y[k];
        }
        y[i] = sum / l[i * m + i];
    }
    let mut x = vec![0.0_f64; m];
    for i in (0..m).rev() {
        let mut sum = y[i];
        for k in (i + 1)..m {
            sum -= l[k * m + i] * x[k];
        }
        x[i] = sum / l[i * m + i];
    }
    x
}

/// Computes the electrical 1-median set of a connected resistive component
/// `nodes` (sorted lexicographically, `2 <= nodes.len() <= MAX_CENTER_NODES`)
/// with positive-ohm `edges` and non-negative normalized node weights `weights`
/// (`Σ weights = 1`).
///
/// Grounds the node of highest total incident conductance for numerical
/// conditioning, factors the reduced SPD Laplacian via in-place Cholesky
/// `L L^T`, and evaluates `cost[i] = Z[i, i] + Σ_j w_j Z[j, j] - 2 (Z w)[i]`
/// for every node `i`. Returns all nodes within `REL_TOL` of the minimum, in
/// `nodes`'s deterministic lexicographic order. When more than [`MAX_TIE_SET`]
/// subnodes tie on the primary objective, narrows the tie set by the symmetric
/// secondary objective `(1/n) Σ_k R_eff(i, k)` (re-tying within `REL_TOL`, then
/// `TIGHT_TIE_TOL` if needed), or returns [`MedianOutcome::TooManyTies`] if
/// more than [`MAX_TIE_SET`] subnodes remain indistinguishable.
fn electrical_median(nodes: &[String], edges: &[Edge], weights: &[f64]) -> Option<MedianOutcome> {
    let n = nodes.len();
    debug_assert!((2..=MAX_CENTER_NODES).contains(&n));
    debug_assert_eq!(weights.len(), n);

    // Pick the best-conditioned reference node: largest total incident
    // conductance, breaking ties by first index in sorted `nodes`.
    let mut conductance = vec![0.0_f64; n];
    for edge in edges {
        let g = 1.0 / edge.ohms;
        conductance[edge.a] += g;
        conductance[edge.b] += g;
    }
    let mut ground = 0usize;
    for (i, &g) in conductance.iter().enumerate().skip(1) {
        if g > conductance[ground] {
            ground = i;
        }
    }

    // Map node index -> reduced matrix index in 0..m, skipping `ground`.
    let m = n - 1;
    let mut to_red = vec![usize::MAX; n];
    let mut from_red = vec![0usize; m];
    let mut next = 0usize;
    for (i, slot) in to_red.iter_mut().enumerate() {
        if i == ground {
            continue;
        }
        *slot = next;
        from_red[next] = i;
        next += 1;
    }

    // Assemble the lower triangle of the reduced Laplacian into `l` (m x m).
    let mut l = vec![0.0_f64; m * m];
    for edge in edges {
        let g = 1.0 / edge.ohms;
        let ra = to_red[edge.a];
        let rb = to_red[edge.b];
        if ra != usize::MAX {
            l[ra * m + ra] += g;
        }
        if rb != usize::MAX {
            l[rb * m + rb] += g;
        }
        if ra != usize::MAX && rb != usize::MAX {
            let (row, col) = if ra > rb { (ra, rb) } else { (rb, ra) };
            l[row * m + col] -= g;
        }
    }

    // In-place Cholesky factorization: L * L^T = L_red.
    for j in 0..m {
        let mut diag = l[j * m + j];
        for k in 0..j {
            let ljk = l[j * m + k];
            diag -= ljk * ljk;
        }
        if !(diag.is_finite() && diag > 0.0) {
            return None;
        }
        let ljj = diag.sqrt();
        l[j * m + j] = ljj;
        for i in (j + 1)..m {
            let mut sum = l[i * m + j];
            for k in 0..j {
                sum -= l[i * m + k] * l[j * m + k];
            }
            l[i * m + j] = sum / ljj;
        }
    }

    // Solve L * L^T * x = w_red to obtain (Z * w)[from_red[i]] = x[i].
    let w_red: Vec<f64> = from_red.iter().map(|&idx| weights[idx]).collect();
    let x = solve_cholesky(&l, m, &w_red);

    // Compute diag(Z): Z[p, p] = || L^{-1} e_p ||_2^2 via column forward solves.
    let mut z_diag = vec![0.0_f64; n];
    let mut zw = vec![0.0_f64; n];
    let mut col = vec![0.0_f64; m];
    for p in 0..m {
        let c0 = 1.0 / l[p * m + p];
        col[p] = c0;
        let mut sq = c0 * c0;
        for i in (p + 1)..m {
            let mut sum = 0.0;
            for k in p..i {
                sum -= l[i * m + k] * col[k];
            }
            let val = sum / l[i * m + i];
            col[i] = val;
            sq += val * val;
        }
        let node_idx = from_red[p];
        z_diag[node_idx] = sq;
        zw[node_idx] = x[p];
    }

    let weighted_diag: f64 = (0..n).map(|j| weights[j] * z_diag[j]).sum();
    let costs: Vec<f64> = (0..n)
        .map(|i| (z_diag[i] + weighted_diag - 2.0 * zw[i]).max(0.0))
        .collect();
    let min_cost = costs.iter().copied().fold(f64::INFINITY, f64::min);
    if !min_cost.is_finite() {
        return None;
    }
    let threshold = min_cost * (1.0 + REL_TOL) + ABS_TOL;
    let primary: Vec<usize> = (0..n).filter(|&i| costs[i] <= threshold).collect();
    if primary.is_empty() {
        return None;
    }
    if primary.len() <= MAX_TIE_SET {
        return Some(MedianOutcome::Selected {
            medians: primary.into_iter().map(|i| nodes[i].clone()).collect(),
            tie_broken: false,
        });
    }

    // Secondary symmetric tie-breaker: least unweighted mean effective
    // resistance `(1/n) Σ_k R_eff(i, k)` over all subnodes of the component,
    // computed via one extra triangular solve against the already-factored `L`.
    let uniform = 1.0 / (n as f64);
    let u_red = vec![uniform; m];
    let xu = solve_cholesky(&l, m, &u_red);
    let mut zu = vec![0.0_f64; n];
    for (p, &node_idx) in from_red.iter().enumerate() {
        zu[node_idx] = xu[p];
    }
    let mean_diag = z_diag.iter().sum::<f64>() * uniform;
    let sec_costs: Vec<(usize, f64)> = primary
        .iter()
        .map(|&i| (i, (z_diag[i] + mean_diag - 2.0 * zu[i]).max(0.0)))
        .collect();
    let min_sec = sec_costs
        .iter()
        .map(|&(_, c)| c)
        .fold(f64::INFINITY, f64::min);
    if !min_sec.is_finite() {
        return None;
    }

    let sec_threshold = min_sec * (1.0 + REL_TOL) + ABS_TOL;
    let narrowed: Vec<usize> = sec_costs
        .iter()
        .filter(|&&(_, c)| c <= sec_threshold)
        .map(|&(i, _)| i)
        .collect();
    if !narrowed.is_empty() && narrowed.len() <= MAX_TIE_SET {
        return Some(MedianOutcome::Selected {
            medians: narrowed.into_iter().map(|i| nodes[i].clone()).collect(),
            tie_broken: true,
        });
    }

    let tight_threshold = min_sec * (1.0 + TIGHT_TIE_TOL) + ABS_TOL;
    let tight: Vec<usize> = sec_costs
        .iter()
        .filter(|&&(_, c)| c <= tight_threshold)
        .map(|&(i, _)| i)
        .collect();
    if !tight.is_empty() && tight.len() <= MAX_TIE_SET {
        return Some(MedianOutcome::Selected {
            medians: tight.into_iter().map(|i| nodes[i].clone()).collect(),
            tie_broken: true,
        });
    }

    Some(MedianOutcome::TooManyTies)
}

/// Builds normalized weights for `comp` from device-terminal multiplicity,
/// falling back to pre-fill substrate capacitance and finally uniform weights.
fn component_weights(
    comp: &[String],
    device_terminals: &BTreeMap<String, f64>,
    c_sub: &BTreeMap<String, Vec<f64>>,
) -> Vec<f64> {
    let normalize = |raw: Vec<f64>| -> Option<Vec<f64>> {
        let sum: f64 = raw.iter().sum();
        if sum > 0.0 && sum.is_finite() {
            Some(raw.into_iter().map(|v| v / sum).collect())
        } else {
            None
        }
    };
    let by_terms: Vec<f64> = comp
        .iter()
        .map(|u| device_terminals.get(u).copied().unwrap_or(0.0))
        .collect();
    if let Some(w) = normalize(by_terms) {
        return w;
    }
    let by_sub: Vec<f64> = comp
        .iter()
        .map(|u| {
            c_sub.get(u).map_or(0.0, |vals| {
                let mut sorted = vals.clone();
                sorted.sort_by(f64::total_cmp);
                sorted.into_iter().sum()
            })
        })
        .collect();
    if let Some(w) = normalize(by_sub) {
        return w;
    }
    let share = 1.0 / (comp.len() as f64);
    vec![share; comp.len()]
}

/// Moves inter-net and floating-fill coupling capacitances on port-less
/// multi-node resistive nets from Magic's single attachment subnode to each
/// net's electrical 1-median (splitting near-ties within `REL_TOL` equally),
/// subject to [`MAX_CENTER_NODES`] and [`MAX_TIE_SET`].
///
/// Leaves ported nets, substrate nets, intra-net capacitors, substrate
/// capacitors, any port-less net whose coupling already spans two or more
/// subnodes, and any net exceeding [`MAX_CENTER_NODES`] or remaining above
/// [`MAX_TIE_SET`] after secondary tie-breaking untouched.
///
/// # Errors
///
/// A resistor or capacitor card whose node count is not two or whose value is
/// not a finite number, or a resistor with non-positive resistance.
pub fn center(spice: &Spice, kept: &HashSet<String>) -> Result<(Spice, Centered), Raised> {
    let pins: HashSet<&str> = spice.pins.iter().map(String::as_str).collect();

    // First pass: collect resistor adjacency, device-terminal counts, pre-fill
    // substrate capacitance, and all existing card names.
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut raw_edges: Vec<(String, String, f64)> = Vec::new();
    let mut device_terminals: BTreeMap<String, f64> = BTreeMap::new();
    let mut c_sub: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut existing_names: HashSet<String> = HashSet::new();

    for card in spice.cards() {
        existing_names.insert(Card::name(card)?.to_string());
        match Card::kind(card)? {
            'R' => {
                let value = net_names::number(Card::value(card)?, 0)?;
                let [a, b] = net_names::two(&Card::nodes(card))?;
                if a == b {
                    continue;
                }
                if !(value.is_finite() && value > 0.0) {
                    return Err(Raised::new(
                        "ValueError",
                        format!(
                            "resistor {} has non-positive resistance {value}",
                            Card::name(card)?
                        ),
                    ));
                }
                adj.entry(a.to_string()).or_default().push(b.to_string());
                adj.entry(b.to_string()).or_default().push(a.to_string());
                raw_edges.push((a.to_string(), b.to_string(), value));
            }
            'C' => {
                let value = net_names::number(Card::value(card)?, 0)?;
                let [a, b] = net_names::two(&Card::nodes(card))?;
                if a == b {
                    continue;
                }
                let a_sub = is_substrate(a, kept);
                let b_sub = is_substrate(b, kept);
                if a_sub && !b_sub {
                    c_sub.entry(b.to_string()).or_default().push(value);
                } else if b_sub && !a_sub {
                    c_sub.entry(a.to_string()).or_default().push(value);
                }
            }
            _ => {
                for node in Card::nodes(card) {
                    *device_terminals.entry(node.to_string()).or_insert(0.0) += 1.0;
                }
            }
        }
    }

    if raw_edges.is_empty() {
        return Ok((spice.clone(), Centered::default()));
    }

    // Connected components of resistive subnodes, each sorted deterministically.
    let mut visited: HashSet<String> = HashSet::new();
    let mut components: Vec<Vec<String>> = Vec::new();
    let mut node_to_comp: HashMap<String, usize> = HashMap::new();
    for start in adj.keys() {
        if !visited.insert(start.clone()) {
            continue;
        }
        let mut comp = Vec::new();
        let mut stack = vec![start.clone()];
        while let Some(cur) = stack.pop() {
            comp.push(cur.clone());
            if let Some(neighbours) = adj.get(&cur) {
                for nb in neighbours {
                    if visited.insert(nb.clone()) {
                        stack.push(nb.clone());
                    }
                }
            }
        }
        comp.sort();
        let cid = components.len();
        for node in &comp {
            node_to_comp.insert(node.clone(), cid);
        }
        components.push(comp);
    }

    // Identify port-less, non-substrate multi-node components.
    let eligible: Vec<bool> = components
        .iter()
        .map(|comp| {
            comp.len() > 1
                && !comp
                    .iter()
                    .any(|u| pins.contains(u.as_str()) || is_substrate(u, kept))
        })
        .collect();

    if !eligible.iter().any(|&ok| ok) {
        return Ok((spice.clone(), Centered::default()));
    }

    // Guard check: collect the set of subnodes in each eligible component that
    // carry any non-substrate inter-net or floating-fill coupling capacitor.
    let mut attached: Vec<BTreeSet<String>> = vec![BTreeSet::new(); components.len()];
    for card in spice.cards() {
        if Card::kind(card)? != 'C' {
            continue;
        }
        let [a, b] = net_names::two(&Card::nodes(card))?;
        if a == b || is_substrate(a, kept) || is_substrate(b, kept) {
            continue;
        }
        let ca = node_to_comp.get(a).copied();
        let cb = node_to_comp.get(b).copied();
        if ca.is_some() && ca == cb {
            continue;
        }
        if let Some(cid) = ca
            && eligible[cid]
        {
            attached[cid].insert(a.to_string());
        }
        if let Some(cid) = cb
            && eligible[cid]
        {
            attached[cid].insert(b.to_string());
        }
    }

    // Gather edges per component only for those passing the single-attachment
    // guard and fitting within `MAX_CENTER_NODES`.
    let mut stats = Centered::default();
    let mut comp_edges: BTreeMap<usize, Vec<Edge>> = BTreeMap::new();
    let mut node_in_comp: HashMap<usize, HashMap<&str, usize>> = HashMap::new();
    for (cid, comp) in components.iter().enumerate() {
        if eligible[cid] && attached[cid].len() == 1 {
            if comp.len() > MAX_CENTER_NODES {
                stats.skipped_large += 1;
                continue;
            }
            let index: HashMap<&str, usize> = comp
                .iter()
                .enumerate()
                .map(|(i, u)| (u.as_str(), i))
                .collect();
            node_in_comp.insert(cid, index);
            comp_edges.insert(cid, Vec::new());
        }
    }
    if comp_edges.is_empty() {
        return Ok((spice.clone(), stats));
    }
    for (a, b, ohms) in &raw_edges {
        let cid = node_to_comp[a];
        if let Some(edges) = comp_edges.get_mut(&cid) {
            let idx = &node_in_comp[&cid];
            edges.push(Edge {
                a: idx[a.as_str()],
                b: idx[b.as_str()],
                ohms: *ohms,
            });
        }
    }

    // Compute electrical 1-median for each guarded component in deterministic
    // component order. Skip components whose coupling already sits on their
    // unique 1-median, or whose tie set stays above `MAX_TIE_SET`.
    let mut targets: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (&cid, edges) in &comp_edges {
        let comp = &components[cid];
        let weights = component_weights(comp, &device_terminals, &c_sub);
        let Some(outcome) = electrical_median(comp, edges, &weights) else {
            continue;
        };
        match outcome {
            MedianOutcome::TooManyTies => {
                stats.skipped_ties += 1;
            }
            MedianOutcome::Selected {
                medians,
                tie_broken,
            } => {
                if tie_broken {
                    stats.tie_broken += 1;
                }
                let single_here = medians.len() == 1 && attached[cid].contains(medians[0].as_str());
                if !single_here {
                    stats.moved += 1;
                    targets.insert(cid, medians);
                }
            }
        }
    }
    if targets.is_empty() {
        return Ok((spice.clone(), stats));
    }

    // Classify every coupling capacitor touching at least one relocated
    // component: record how many original cards contribute to each destination
    // pair so 1-to-1 single-card relocations can update in place with zero
    // rounding churn, while splits and merged pairs are emitted deterministically.
    struct RelocatedCard {
        body_index: usize,
        a_targets: Vec<String>,
        b_targets: Vec<String>,
        farads: f64,
    }

    let mut relocated_cards: Vec<RelocatedCard> = Vec::new();
    let mut pair_hits: HashMap<(String, String), usize> = HashMap::new();
    for (body_index, item) in spice.body.iter().enumerate() {
        let Item::Card(card) = item else { continue };
        if Card::kind(card)? != 'C' {
            continue;
        }
        let [a, b] = net_names::two(&Card::nodes(card))?;
        if a == b || is_substrate(a, kept) || is_substrate(b, kept) {
            continue;
        }
        let ca = node_to_comp.get(a).copied();
        let cb = node_to_comp.get(b).copied();
        if ca.is_some() && ca == cb {
            continue;
        }
        let ta = ca.and_then(|cid| targets.get(&cid));
        let tb = cb.and_then(|cid| targets.get(&cid));
        if ta.is_none() && tb.is_none() {
            continue;
        }
        let farads = net_names::number(Card::value(card)?, 0)?;
        let a_targets = ta.cloned().unwrap_or_else(|| vec![a.to_string()]);
        let b_targets = tb.cloned().unwrap_or_else(|| vec![b.to_string()]);
        for u in &a_targets {
            for v in &b_targets {
                *pair_hits.entry(floating::pair(u, v)).or_insert(0) += 1;
            }
        }
        relocated_cards.push(RelocatedCard {
            body_index,
            a_targets,
            b_targets,
            farads,
        });
    }

    // Partition relocated cards into in-place 1-to-1 moves vs split/merged
    // pairs accumulated into `emitted` (sorted per pair before summing so
    // merged cards do not depend on input card order).
    let mut inplace: HashMap<usize, (String, String)> = HashMap::new();
    let mut dropped: HashSet<usize> = HashSet::new();
    let mut emitted_terms: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    for moved in relocated_cards {
        if moved.a_targets.len() == 1 && moved.b_targets.len() == 1 {
            let u = &moved.a_targets[0];
            let v = &moved.b_targets[0];
            if pair_hits[&floating::pair(u, v)] == 1 {
                inplace.insert(moved.body_index, (u.clone(), v.clone()));
                continue;
            }
        }
        dropped.insert(moved.body_index);
        let share = moved.farads / ((moved.a_targets.len() * moved.b_targets.len()) as f64);
        for u in &moved.a_targets {
            for v in &moved.b_targets {
                emitted_terms
                    .entry(floating::pair(u, v))
                    .or_default()
                    .push(share);
            }
        }
    }
    let emitted: BTreeMap<(String, String), f64> = emitted_terms
        .into_iter()
        .map(|(pair, mut terms)| {
            terms.sort_by(f64::total_cmp);
            (pair, terms.into_iter().sum())
        })
        .collect();

    // Rebuild the subcircuit body, keeping non-relocated cards and 1-to-1 moves
    // in place and splicing split/merged cards right after the last capacitor.
    let mut body: Vec<Item> = Vec::with_capacity(spice.body.len() + emitted.len());
    let mut last_cap: Option<usize> = None;
    for (k, item) in spice.body.iter().enumerate() {
        if dropped.contains(&k) {
            continue;
        }
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        let is_cap = Card::kind(card)? == 'C';
        if let Some((u, v)) = inplace.get(&k) {
            let mut moved = card.clone();
            moved.words[1] = u.clone();
            moved.words[2] = v.clone();
            body.push(Item::Card(moved));
        } else {
            body.push(item.clone());
        }
        if is_cap {
            last_cap = Some(body.len() - 1);
        }
    }

    if !emitted.is_empty() {
        let mut new_cards: Vec<Item> = Vec::with_capacity(emitted.len());
        let mut next_id = 0usize;
        for ((a, b), farads) in emitted {
            let mut name = format!("Cc{next_id}");
            while existing_names.contains(&name) {
                next_id += 1;
                name = format!("Cc{next_id}");
            }
            existing_names.insert(name.clone());
            next_id += 1;
            new_cards.push(Item::Card(Parsed {
                words: vec![name, a, b, format_farads(farads)],
                line: 0,
                comment: String::new(),
            }));
        }
        let at = last_cap.map_or(body.len(), |k| k + 1);
        body.splice(at..at, new_cards);
    }

    Ok((
        Spice {
            body,
            ..spice.clone()
        },
        stats,
    ))
}
