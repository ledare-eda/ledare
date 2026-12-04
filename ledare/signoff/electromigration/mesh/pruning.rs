// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Conservative post-cut final-electrical-graph KCL diagonal pruning using
//! sign-symmetric exact `±∂_G(R)` coboundary certificates over emitted
//! `Span::Axis` witness families under orientation- and reflection-invariant
//! cardinality and incidence caps, completely isolated from `DiagonalBudget`.

use std::collections::{HashMap, HashSet, VecDeque};

use super::Mesh;
use super::ortho::{AxisWitnessFamily, RootGraph};
use crate::exact::next_up_pos;

/// Piece-level diagonal-count gate for witness retention and pruning.
pub(crate) const MAX_PRUNED_DIAGONALS: usize = 4_096;

/// Symmetric face-count cap on each diagonal variant and each witness family.
pub(crate) const MAX_PRUNE_FACES: usize = 256;

/// Piece-level cap on total stored witness face entries across eligible axis
/// witness families.
pub(crate) const MAX_PRUNE_INDEX_FACES: usize = 1 << 18;

/// Maximum source-free roots in a single pruning ball `B(D)` or certificate `R`.
pub(crate) const MAX_PRUNE_ROOTS: usize = 64;

/// Maximum summed incident root degrees `∑_{u ∈ B(D)} deg_G(u)` or
/// `∑_{u ∈ R} deg_G(u)`.
pub(crate) const MAX_PRUNE_BALL_EDGES: usize = 512;

/// Maximum hop depth for expanding the source-free root ball `B(D)`.
pub(crate) const MAX_PRUNE_HOPS: usize = 8;

/// Maximum total adjacency-list entries scanned before declining pruning.
pub(crate) const MAX_PRUNE_SCAN: usize = 256;

/// Maximum eligible fitting witness families tested exhaustively for a
/// diagonal variant.
pub(crate) const MAX_PRUNE_WITNESSES: usize = 16;

/// Maximum number of axis witnesses combined in a single certificate.
pub(crate) const MAX_PRUNE_K: usize = 2;

/// Conservative upper-bound test guaranteeing `factor * w_sum <= diag_len`
/// with upward IEEE-754 rounding so pruning never drops a narrower diagonal.
pub(crate) fn cutset_fits_f64(w_sum: f64, factor: f64, diag_len: f64) -> bool {
    if !w_sum.is_finite()
        || w_sum < 0.0
        || !factor.is_finite()
        || factor < 1.0
        || !diag_len.is_finite()
        || diag_len <= 0.0
    {
        return false;
    }
    if w_sum == 0.0 {
        return true;
    }
    let scaled = if factor == 1.0 {
        w_sum
    } else {
        next_up_pos(w_sum * factor)
    };
    scaled <= diag_len
}

/// Piece-level witness index mapping each local root `u` and each mesh face `f`
/// to eligible `Span::Axis` witness families (`max(|C_L|, |C_H|) <= MAX_PRUNE_FACES`).
pub(crate) struct WitnessIndex<'a> {
    witnesses: &'a [AxisWitnessFamily],
    adj_sec: Vec<Vec<usize>>,
    edge_sec: HashMap<usize, Vec<usize>>,
}

impl<'a> WitnessIndex<'a> {
    /// Builds the witness index when piece-level pre-checks pass; returns
    /// `None` (uniformly skipping pruning across all diagonals on the piece)
    /// when `piece_diagonals == 0`, `piece_diagonals > MAX_PRUNED_DIAGONALS`,
    /// or `witness_overflow` is set.
    pub(crate) fn build(
        witnesses: &'a [AxisWitnessFamily],
        witness_overflow: bool,
        piece_diagonals: usize,
        graph: &RootGraph,
        mesh: &Mesh,
    ) -> Option<Self> {
        if piece_diagonals == 0
            || piece_diagonals > MAX_PRUNED_DIAGONALS
            || witness_overflow
            || witnesses.is_empty()
        {
            return None;
        }
        let mut adj_sec: Vec<Vec<usize>> = vec![Vec::new(); graph.num_roots];
        let mut edge_sec: HashMap<usize, Vec<usize>> = HashMap::new();
        for (wi, fam) in witnesses.iter().enumerate() {
            for variant in &fam.variants {
                for &(f, _) in variant {
                    let ra = graph.cell_root[mesh.a[f]];
                    let rb = graph.cell_root[mesh.b[f]];
                    if adj_sec[ra].last().copied() != Some(wi) {
                        adj_sec[ra].push(wi);
                    }
                    if adj_sec[rb].last().copied() != Some(wi) {
                        adj_sec[rb].push(wi);
                    }
                    let list = edge_sec.entry(f).or_default();
                    if list.last().copied() != Some(wi) {
                        list.push(wi);
                    }
                }
            }
        }
        for list in &mut adj_sec {
            list.sort_unstable();
            list.dedup();
        }
        for list in edge_sec.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        Some(Self {
            witnesses,
            adj_sec,
            edge_sec,
        })
    }

    /// Collects eligible fitting witness families across the largest complete
    /// source-free BFS hop ball `B_h = L_0 ∪ ... ∪ L_h` (`0 <= h <= MAX_PRUNE_HOPS`)
    /// fitting all monotone orientation- and reflection-invariant cardinality
    /// and incidence caps.
    fn collect_layer_witnesses(
        &self,
        faces_d: &[(usize, i8)],
        diag_len: f64,
        multi_factor: f64,
        graph: &RootGraph,
        mesh: &Mesh,
    ) -> Option<Vec<usize>> {
        let mut scan_len = 0usize;
        for &(f, _) in faces_d {
            if let Some(list) = self.edge_sec.get(&f) {
                scan_len = scan_len.saturating_add(list.len());
            }
        }
        if scan_len > MAX_PRUNE_SCAN {
            return None;
        }
        let mut seen_w: HashSet<usize> = HashSet::new();
        let mut candidates: Vec<usize> = Vec::new();
        for &(f, _) in faces_d {
            if let Some(list) = self.edge_sec.get(&f) {
                for &wi in list {
                    if !seen_w.contains(&wi)
                        && cutset_fits_f64(self.witnesses[wi].length, multi_factor, diag_len)
                    {
                        seen_w.insert(wi);
                        candidates.push(wi);
                    }
                }
            }
        }
        if candidates.len() > MAX_PRUNE_WITNESSES {
            return None;
        }

        let mut visited: HashSet<usize> = HashSet::new();
        let mut frontier: Vec<usize> = Vec::new();
        for &(f, _) in faces_d {
            for u in [graph.cell_root[mesh.a[f]], graph.cell_root[mesh.b[f]]] {
                if !graph.sourced[u] && visited.insert(u) {
                    if visited.len() > MAX_PRUNE_ROOTS {
                        return None;
                    }
                    frontier.push(u);
                }
            }
        }

        let mut ball_edges = 0usize;
        for hop in 0..=MAX_PRUNE_HOPS {
            let mut layer_edges = 0usize;
            let mut layer_scan = 0usize;
            for &u in &frontier {
                layer_edges = layer_edges.saturating_add(graph.root_degree(u));
                layer_scan = layer_scan.saturating_add(self.adj_sec[u].len());
            }
            if ball_edges.saturating_add(layer_edges) > MAX_PRUNE_BALL_EDGES
                || scan_len.saturating_add(layer_scan) > MAX_PRUNE_SCAN
            {
                return (hop > 0).then_some(candidates);
            }
            let mut layer_new: Vec<usize> = Vec::new();
            let mut layer_seen: HashSet<usize> = HashSet::new();
            for &u in &frontier {
                for &wi in &self.adj_sec[u] {
                    if !seen_w.contains(&wi)
                        && !layer_seen.contains(&wi)
                        && cutset_fits_f64(self.witnesses[wi].length, multi_factor, diag_len)
                    {
                        layer_seen.insert(wi);
                        layer_new.push(wi);
                    }
                }
            }
            if candidates.len().saturating_add(layer_new.len()) > MAX_PRUNE_WITNESSES {
                return (hop > 0).then_some(candidates);
            }
            ball_edges += layer_edges;
            scan_len += layer_scan;
            for &wi in &layer_new {
                seen_w.insert(wi);
                candidates.push(wi);
            }
            if hop == MAX_PRUNE_HOPS || frontier.is_empty() {
                break;
            }
            let mut next_frontier: Vec<usize> = Vec::new();
            let mut overflow_next = false;
            for &u in &frontier {
                for &(_, nb, _) in graph.root_edges(u) {
                    if !graph.sourced[nb] && visited.insert(nb) {
                        if visited.len() > MAX_PRUNE_ROOTS {
                            overflow_next = true;
                            break;
                        }
                        next_frontier.push(nb);
                    }
                }
                if overflow_next {
                    break;
                }
            }
            if overflow_next {
                break;
            }
            frontier = next_frontier;
        }
        Some(candidates)
    }

    /// Returns `true` iff `faces_d` admits a valid sign-symmetric `±∂_G(R)` KCL
    /// pruning certificate over `1 <= k <= MAX_PRUNE_K` eligible axis witnesses
    /// within all orientation- and reflection-invariant cardinality caps.
    pub(crate) fn certifies_diagonal(
        &self,
        faces_d: &[(usize, i8)],
        diag_len: f64,
        multi_factor: f64,
        graph: &RootGraph,
        mesh: &Mesh,
    ) -> bool {
        if faces_d.is_empty() || faces_d.len() > MAX_PRUNE_FACES {
            return false;
        }
        let Some(mut candidates) =
            self.collect_layer_witnesses(faces_d, diag_len, multi_factor, graph, mesh)
        else {
            return false;
        };
        if candidates.is_empty() {
            return false;
        }
        candidates.sort_unstable();

        // Exhaustively test every k = 1 witness family.
        for &wi in &candidates {
            for f1 in &self.witnesses[wi].variants {
                for s1 in [1i8, -1] {
                    if test_target_combination(faces_d, &[(f1.as_slice(), s1)], graph, mesh) {
                        return true;
                    }
                }
            }
        }

        // Exhaustively test every k = 2 unordered pair whose combined length fits.
        if MAX_PRUNE_K >= 2 {
            for i in 0..candidates.len() {
                let wi = candidates[i];
                for &wj in &candidates[i + 1..] {
                    let combined_w =
                        next_up_pos(self.witnesses[wi].length + self.witnesses[wj].length);
                    if !cutset_fits_f64(combined_w, multi_factor, diag_len) {
                        continue;
                    }
                    for f1 in &self.witnesses[wi].variants {
                        for f2 in &self.witnesses[wj].variants {
                            for (s1, s2) in [(1i8, 1i8), (1, -1), (-1, 1), (-1, -1)] {
                                if test_target_combination(
                                    faces_d,
                                    &[(f1.as_slice(), s1), (f2.as_slice(), s2)],
                                    graph,
                                    mesh,
                                ) {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }
        false
    }
}

fn test_target_combination(
    faces_d: &[(usize, i8)],
    witness_terms: &[(&[(usize, i8)], i8)],
    graph: &RootGraph,
    mesh: &Mesh,
) -> bool {
    let mut cap = faces_d.len();
    for &(wf, _) in witness_terms {
        cap += wf.len();
    }
    let mut target: HashMap<usize, i16> = HashMap::with_capacity(cap);
    for &(f, s) in faces_d {
        *target.entry(f).or_insert(0) += i16::from(s);
    }
    for &(wf, sign) in witness_terms {
        let s_mul = i16::from(sign);
        for &(f, fs) in wf {
            *target.entry(f).or_insert(0) -= s_mul * i16::from(fs);
        }
    }
    target.retain(|_, v| *v != 0);
    if target.is_empty() {
        return true;
    }
    let mut signed_target: HashMap<usize, i8> = HashMap::with_capacity(target.len());
    for (f, v) in target {
        if v != 1 && v != -1 {
            return false;
        }
        signed_target.insert(f, v as i8);
    }
    certifies_signed_coboundary(&signed_target, 1, graph, mesh)
        || certifies_signed_coboundary(&signed_target, -1, graph, mesh)
}

/// Checks in `O(|E_target| + ∑_{u ∈ R} deg_G(u))` whether `target == s_r * ∂_G(R)`
/// for a unique finite source-free subset `R` of `G` with `|R| <= MAX_PRUNE_ROOTS`
/// and `∑_{u ∈ R} deg_G(u) <= MAX_PRUNE_BALL_EDGES`, with zero residual edges.
fn certifies_signed_coboundary(
    target: &HashMap<usize, i8>,
    s_r: i8,
    graph: &RootGraph,
    mesh: &Mesh,
) -> bool {
    let mut r_set: HashSet<usize> = HashSet::new();
    let mut forbidden: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = VecDeque::new();

    for (&f, &coeff) in target {
        let ra = graph.cell_root[mesh.a[f]];
        let rb = graph.cell_root[mesh.b[f]];
        if ra == rb {
            return false;
        }
        let want_sign = coeff * s_r;
        let (forced_in, forced_out) = if want_sign > 0 { (ra, rb) } else { (rb, ra) };
        if graph.sourced[forced_in] {
            return false;
        }
        forbidden.insert(forced_out);
        if r_set.insert(forced_in) {
            if r_set.len() > MAX_PRUNE_ROOTS {
                return false;
            }
            queue.push_back(forced_in);
        }
    }
    if r_set.iter().any(|u| forbidden.contains(u)) {
        return false;
    }

    let mut ball_edges = 0usize;
    while let Some(u) = queue.pop_front() {
        ball_edges = ball_edges.saturating_add(graph.root_degree(u));
        if ball_edges > MAX_PRUNE_BALL_EDGES {
            return false;
        }
        for &(f, nb, edge_sign) in graph.root_edges(u) {
            if let Some(&want_coeff) = target.get(&f) {
                if r_set.contains(&nb) || s_r * edge_sign != want_coeff {
                    return false;
                }
            } else {
                if forbidden.contains(&nb) || graph.sourced[nb] {
                    return false;
                }
                if r_set.insert(nb) {
                    if r_set.len() > MAX_PRUNE_ROOTS {
                        return false;
                    }
                    queue.push_back(nb);
                }
            }
        }
    }
    true
}

#[cfg(test)]
#[path = "pruning_tests.rs"]
mod tests;
