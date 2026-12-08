// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each net's resistor network in the extracted netlist, solved on
//! sign-off's sparse factorization (`sparse`), as mirror.py's `_networks`,
//! `_resistances`, `_grounded` and `_potentials` give it: the resistance
//! between each two of some nodes, and the potentials that currents
//! injected at nodes leave.
//!
//! The crate factors as SciPy's SuperLU does, an LU with COLAMD and partial
//! pivoting, but simplicial where SuperLU's is supernodal, so that a figure
//! may differ from mirror.py's in its last bits: within 1e-7 of the largest
//! figure of its kind in its call, or no farther from the exact figure than
//! mirror.py's, as Decided 8 of proposals/done/layout_in_rust.md allows and the
//! MR's tolerance states (decisions/signoff.md). An error is
//! mirror.py's, by its class, its words and its order, but where a
//! conductance isn't finite, which the grammar's values never give: a lone
//! resistor of 5e-324 ohms, whose conductance overflows, is refused as
//! singular, where SciPy gave figures of 0.

use std::collections::{HashMap, HashSet};

use sparse::{Error, Factored};

use crate::Raised;
use crate::cards::Card;
use net_names as names;
use net_names::Card as _;

#[cfg(test)]
#[path = "networks_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "networks_fixture.rs"]
mod fixture;

/// mirror.py's `MirrorError`.
pub const MIRROR_ERROR: &str = "ledare.signoff.symmetry.mirror.MirrorError";

/// A resistor of a network: its ends' nodes and its ohms.
#[derive(Clone, Debug, PartialEq)]
pub struct Resistor {
    pub a: String,
    pub b: String,
    pub ohms: f64,
}

/// The resistors of each net's network in the extracted netlist's `cards`,
/// whose nets are `nets`, each in the cards' order: an R card's two nodes,
/// its first node's net its network's, and its value's ohms (`_networks`).
pub fn networks(
    cards: &[Card<'_>],
    nets: &HashSet<String>,
) -> Result<HashMap<String, Vec<Resistor>>, Raised> {
    let mut found: HashMap<String, Vec<Resistor>> = HashMap::new();
    for card in cards {
        if card.kind()? != 'R' {
            continue;
        }
        let [a, b] = names::two(&card.nodes())?;
        let net = names::net(a, nets);
        let ohms = names::number(card.value()?, 0)?;
        found.entry(net).or_default().push(Resistor {
            a: a.to_string(),
            b: b.to_string(),
            ohms,
        });
    }
    Ok(found)
}

/// The part of a network that some nodes are in, the first of them
/// grounded: its other nodes' index, by their names, and its Laplacian over
/// them, factored (`_grounded`).
struct Grounded<'a> {
    index: HashMap<&'a str, usize>,
    factored: Factored,
    laplacian: Laplacian,
}

/// A grounded Laplacian as assembled: its lower triangle's compressed
/// sparse columns, and the unknowns that a conductance joins to the ground,
/// from which a piece of it is factored alone where a solution overflows.
struct Laplacian {
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    to_ground: Vec<usize>,
}

/// SciPy's refusal of a singular matrix, as `splu` raises it.
fn singular() -> Raised {
    Raised::new("RuntimeError", "Factor is exactly singular")
}

/// A sparse factorization's or solve's error as SciPy's of the same matrix
/// raised it: a piece of the network that reaches no ground, a pivot of
/// exactly zero, and a conductance that isn't finite, of a resistor of NaN
/// ohms or of ohms so few that their inverse overflows, which `splu`
/// refused alike, as singular. Resistances past a double's range, which no
/// network of the grammar's values gives, are a ValueError where SciPy gave
/// infinities.
fn raised(error: Error) -> Raised {
    match error {
        Error::Ungrounded(_) | Error::Singular | Error::Shape(_) => singular(),
        Error::OutOfMemory => Raised::new("MemoryError", ""),
        Error::NotFinite(why) => Raised::new("ValueError", why),
    }
}

/// The part of the network of `net`, `resistors`, that `nodes` are in,
/// with nodes[0] grounded: an index of its other nodes, in the order that
/// the resistors first name them, and its Laplacian over them, factored;
/// None where nodes[0] is its only node. Raises MirrorError where `nodes`
/// aren't all connected by it, naming those apart in sorted order, and
/// ZeroDivisionError for a resistor of 0 ohms of it, the first, as
/// `_grounded` does.
fn grounded<'a>(
    net: &str,
    resistors: &'a [Resistor],
    nodes: &[&'a str],
) -> Result<Option<Grounded<'a>>, Raised> {
    let Some(&ground) = nodes.first() else {
        return Err(Raised::new("IndexError", "list index out of range"));
    };
    // Each node by a number, and its neighbours by theirs.
    let mut numbered: HashMap<&str, usize> = HashMap::new();
    let mut neighbours: Vec<Vec<usize>> = Vec::new();
    let mut number = |node: &'a str, neighbours: &mut Vec<Vec<usize>>| -> usize {
        *numbered.entry(node).or_insert_with(|| {
            neighbours.push(Vec::new());
            neighbours.len() - 1
        })
    };
    let ends: Vec<(usize, usize)> = resistors
        .iter()
        .map(|r| {
            let (a, b) = (number(&r.a, &mut neighbours), number(&r.b, &mut neighbours));
            neighbours[a].push(b);
            neighbours[b].push(a);
            (a, b)
        })
        .collect();
    let start = number(ground, &mut neighbours);
    let mut reached = vec![false; neighbours.len()];
    reached[start] = true;
    let mut todo = vec![start];
    while let Some(node) = todo.pop() {
        for &other in &neighbours[node] {
            if !reached[other] {
                reached[other] = true;
                todo.push(other);
            }
        }
    }
    let mut apart: Vec<&str> = nodes
        .iter()
        .copied()
        .filter(|node| !numbered.get(node).is_some_and(|&n| reached[n]))
        .collect::<HashSet<&str>>()
        .into_iter()
        .collect();
    if !apart.is_empty() {
        apart.sort_unstable();
        return Err(Raised::new(
            MIRROR_ERROR,
            format!(
                "{} and {ground} aren't connected in the network of {net}",
                apart.join(", ")
            ),
        ));
    }
    // The unknowns: the reached nodes but the ground, as the resistors
    // first name them.
    let mut at: Vec<Option<usize>> = vec![None; neighbours.len()];
    let mut index: HashMap<&'a str, usize> = HashMap::new();
    for (r, &(a, b)) in resistors.iter().zip(&ends) {
        for (node, name) in [(a, r.a.as_str()), (b, r.b.as_str())] {
            if reached[node] && node != start && at[node].is_none() {
                at[node] = Some(index.len());
                index.insert(name, index.len());
            }
        }
    }
    if index.is_empty() {
        return Ok(None);
    }
    // The Laplacian's lower triangle, each entry as (column, row, value) in
    // the resistors' order, summed where it repeats; and the unknowns that
    // a conductance joins to the ground.
    let mut entries: Vec<(usize, usize, f64)> = Vec::new();
    let mut to_ground: Vec<usize> = Vec::new();
    for (r, &(a, b)) in resistors.iter().zip(&ends) {
        if !reached[a] {
            continue;
        }
        let (i, j) = (at[a], at[b]);
        let conductance = || {
            if r.ohms == 0.0 {
                Err(Raised::new("ZeroDivisionError", "float division by zero"))
            } else {
                Ok(1.0 / r.ohms)
            }
        };
        for k in [i, j].into_iter().flatten() {
            entries.push((k, k, conductance()?));
        }
        match (i, j) {
            (Some(i), Some(j)) => {
                let g = conductance()?;
                if i == j {
                    // Both of Python's mirrored entries on the diagonal.
                    entries.push((i, i, -g));
                    entries.push((i, i, -g));
                } else {
                    entries.push((i.min(j), i.max(j), -g));
                }
            }
            (Some(k), None) | (None, Some(k)) => {
                if conductance()? != 0.0 {
                    to_ground.push(k);
                }
            }
            (None, None) => {}
        }
    }
    entries.sort_by_key(|&(column, row, _)| (column, row));
    to_ground.sort_unstable();
    to_ground.dedup();
    let size = index.len();
    let mut col_ptr = vec![0; size + 1];
    let mut row_idx: Vec<usize> = Vec::new();
    let mut values: Vec<f64> = Vec::new();
    for (k, &(column, row, value)) in entries.iter().enumerate() {
        if k > 0 && entries[k - 1].0 == column && entries[k - 1].1 == row {
            *values.last_mut().expect("an entry before") += value;
            continue;
        }
        row_idx.push(row);
        values.push(0.0 + value);
        col_ptr[column + 1] = row_idx.len();
    }
    for column in 0..size {
        col_ptr[column + 1] = col_ptr[column + 1].max(col_ptr[column]);
    }
    let factored = Factored::new(size, &col_ptr, &row_idx, &values, &to_ground).map_err(raised)?;
    Ok(Some(Grounded {
        index,
        factored,
        laplacian: Laplacian {
            col_ptr,
            row_idx,
            values,
            to_ground,
        },
    }))
}

/// The resistance between each two of `nodes` in the resistor network of
/// `net`, `resistors`, in ohms, row after row: the effective resistance,
/// G[a, a] + G[b, b] - 2 G[a, b], of G the inverse of the network's
/// Laplacian with nodes[0] grounded, its row and column zero; each of G's
/// columns that `nodes` want solved for once, `BATCH` at a time
/// (`_resistances`). Raises as `grounded` does, before the result takes any
/// room.
pub fn resistances(
    net: &str,
    resistors: &[Resistor],
    nodes: &[&str],
) -> Result<Vec<Vec<f64>>, Raised> {
    let grounded = grounded(net, resistors, nodes)?;
    let count = nodes.len();
    let mut inverse = vec![vec![0.0; count]; count];
    if let Some(Grounded {
        index, factored, ..
    }) = grounded
    {
        let at: Vec<Option<usize>> = nodes.iter().map(|node| index.get(node).copied()).collect();
        let mut wanted: Vec<usize> = at.iter().flatten().copied().collect();
        wanted.sort_unstable();
        wanted.dedup();
        let size = index.len();
        // The nodes, by their unknowns, that want each column.
        let mut wanting: HashMap<usize, Vec<usize>> = HashMap::new();
        for (q, m) in at.iter().enumerate() {
            if let Some(m) = m {
                wanting.entry(*m).or_default().push(q);
            }
        }
        // Each column solves alone, whatever the others beside it, so the
        // batches change no bit.
        for batch in wanted.chunks(BATCH) {
            let mut solved = vec![0.0; size * batch.len()];
            for (c, &k) in batch.iter().enumerate() {
                solved[c * size + k] = 1.0;
            }
            factored.solve(&mut solved, batch.len()).map_err(raised)?;
            for (c, m) in batch.iter().enumerate() {
                for &q in &wanting[m] {
                    for (p, k) in at.iter().enumerate() {
                        if let Some(k) = k {
                            inverse[p][q] = solved[c * size + k];
                        }
                    }
                }
            }
        }
    }
    Ok((0..count)
        .map(|p| {
            (0..count)
                .map(|q| (inverse[p][p] + inverse[q][q]) - 2.0 * inverse[p][q])
                .collect()
        })
        .collect())
}

/// Resistance-weighted effective resistance `Σ_a w_a · R_eff(a, t)` for each
/// coupling distribution `w` in `distributions` and each terminal subnode `t`
/// in `terminals` on `net`'s resistor network, in ohms.
///
/// Grounds `terminals[0]` via [`grounded`]. Each distribution gives raw
/// non-negative weights `(subnode, weight)`; only subnodes belonging to the
/// grounded component contribute, normalized to sum to 1. Returns `None` for a
/// distribution whose total weight on the grounded component is not positive.
pub fn weighted_resistances(
    net: &str,
    resistors: &[Resistor],
    terminals: &[&str],
    distributions: &[Vec<(&str, f64)>],
) -> Result<Vec<Option<Vec<f64>>>, Raised> {
    if terminals.is_empty() || distributions.is_empty() {
        return Ok(vec![Some(vec![0.0; terminals.len()]); distributions.len()]);
    }
    let ground = terminals[0];
    let Some(Grounded {
        index, factored, ..
    }) = grounded(net, resistors, terminals)?
    else {
        return Ok(distributions
            .iter()
            .map(|dist| {
                let total: f64 = dist
                    .iter()
                    .filter(|&&(node, w)| node == ground && w > 0.0)
                    .map(|&(_, w)| w)
                    .sum();
                (total > 0.0).then(|| vec![0.0; terminals.len()])
            })
            .collect());
    };
    let size = index.len();
    let term_at: Vec<Option<usize>> = terminals
        .iter()
        .map(|node| index.get(node).copied())
        .collect();
    let mut term_unknowns: Vec<usize> = term_at.iter().flatten().copied().collect();
    term_unknowns.sort_unstable();
    term_unknowns.dedup();

    // Solve G * e_k for each unique terminal unknown k so we have both G[k, k]
    // and G[k, a] for every node a in the network.
    let mut term_cols: HashMap<usize, Vec<f64>> = HashMap::with_capacity(term_unknowns.len());
    let mut diag: HashMap<usize, f64> = HashMap::with_capacity(term_unknowns.len());
    for batch in term_unknowns.chunks(BATCH) {
        let mut solved = vec![0.0; size * batch.len()];
        for (c, &k) in batch.iter().enumerate() {
            solved[c * size + k] = 1.0;
        }
        factored.solve(&mut solved, batch.len()).map_err(raised)?;
        for (c, &k) in batch.iter().enumerate() {
            let col = solved[c * size..(c + 1) * size].to_vec();
            diag.insert(k, col[k]);
            term_cols.insert(k, col);
        }
    }

    // Collect every unique non-terminal attachment unknown whose diagonal G[a, a]
    // is needed, and solve in batches.
    let mut att_unknowns: Vec<usize> = Vec::new();
    for dist in distributions {
        for &(node, w) in dist {
            if w > 0.0
                && let Some(&k) = index.get(node)
                && !diag.contains_key(&k)
            {
                att_unknowns.push(k);
            }
        }
    }
    att_unknowns.sort_unstable();
    att_unknowns.dedup();
    for batch in att_unknowns.chunks(BATCH) {
        let mut solved = vec![0.0; size * batch.len()];
        for (c, &k) in batch.iter().enumerate() {
            solved[c * size + k] = 1.0;
        }
        factored.solve(&mut solved, batch.len()).map_err(raised)?;
        for (c, &k) in batch.iter().enumerate() {
            diag.insert(k, solved[c * size + k]);
        }
    }

    let mut out = Vec::with_capacity(distributions.len());
    for dist in distributions {
        let mut kept: Vec<(Option<usize>, f64)> = Vec::new();
        for &(node, w) in dist {
            if !(w > 0.0 && w.is_finite()) {
                continue;
            }
            if node == ground {
                kept.push((None, w));
            } else if let Some(&k) = index.get(node) {
                kept.push((Some(k), w));
            }
        }
        kept.sort_by(|&(ka, wa), &(kb, wb)| ka.cmp(&kb).then_with(|| wa.total_cmp(&wb)));
        let total: f64 = kept.iter().map(|&(_, w)| w).sum();
        if total <= 0.0 || !total.is_finite() {
            out.push(None);
            continue;
        }
        let mut weighted_g_aa = 0.0;
        for &(k, w) in &kept {
            if let Some(a) = k {
                weighted_g_aa += (w / total) * diag[&a];
            }
        }
        let mut values = Vec::with_capacity(terminals.len());
        for &t in &term_at {
            let (g_tt, gw_t) = match t {
                None => (0.0, 0.0),
                Some(tk) => {
                    let col = &term_cols[&tk];
                    let dot: f64 = kept
                        .iter()
                        .filter_map(|&(a, w)| a.map(|ak| (w / total) * col[ak]))
                        .sum();
                    (diag[&tk], dot)
                }
            };
            values.push((weighted_g_aa + g_tt - 2.0 * gw_t).max(0.0));
        }
        out.push(Some(values));
    }
    Ok(out)
}

/// How many of G's columns `resistances` solves at a time, so that its
/// workspace is the network's unknowns times this, not times its nodes.
const BATCH: usize = 64;

/// The power of two by which a right-hand side is scaled down where its
/// solution overflows, and its solution up: so that the solution's figures
/// are its own, bit for bit, where they fit a double, and infinite where
/// they don't, as SciPy's substitution gave them. Currents of up to a
/// double's largest, times resistances of up to 1e124 ohms, the grammar's
/// largest value 1e21 times, fit scaled; a current below 2^-422 A, about
/// 1e-127, would lose bits.
const SCALE: i32 = 600;

/// The potential of each node of `currents` in the resistor network of
/// `net`, `resistors`, in volts, in `currents`' order, with each one's
/// amperes flowing into the net at its node and out of it at `reference`,
/// which is at 0 V; 0 V at a node that is the reference or no resistor's
/// (`_potentials`). `currents` names each node once. Raises as `grounded`
/// does.
///
/// A current that isn't finite leaves NaN at every node of its piece of the
/// network, those that the ground doesn't part it from, where SciPy's
/// substitution left NaN or an infinity by the shape of its factor. Where
/// the solution overflows, each piece is solved alone, and scaled where it
/// overflows, so that a piece's figures are infinite where they are past a
/// double and their own bits where they aren't, as SciPy's substitution
/// gave them, the pieces apart.
pub fn potentials(
    net: &str,
    resistors: &[Resistor],
    reference: &str,
    currents: &[(&str, f64)],
) -> Result<Vec<f64>, Raised> {
    let nodes: Vec<&str> = std::iter::once(reference)
        .chain(currents.iter().map(|&(node, _)| node))
        .collect();
    let Some(Grounded {
        index,
        factored,
        laplacian,
    }) = grounded(net, resistors, &nodes)?
    else {
        return Ok(vec![0.0; currents.len()]);
    };
    let mut injected = vec![0.0; index.len()];
    for &(node, amperes) in currents {
        if let Some(&k) = index.get(node) {
            injected[k] += amperes;
        }
    }
    // The pieces of a current that isn't finite solved for none, then NaN.
    let piece = pieces(&index, resistors);
    let mut unknown = vec![false; injected.len()];
    for (k, amperes) in injected.iter().enumerate() {
        if !amperes.is_finite() {
            unknown[piece[k]] = true;
        }
    }
    for (k, amperes) in injected.iter_mut().enumerate() {
        if unknown[piece[k]] {
            *amperes = 0.0;
        }
    }
    let mut solved = injected.clone();
    match factored.solve_one(&mut solved) {
        Ok(()) => {}
        Err(Error::NotFinite(_)) => solved = apart(&laplacian, &injected, &piece)?,
        Err(error) => return Err(raised(error)),
    }
    for (k, volts) in solved.iter_mut().enumerate() {
        if unknown[piece[k]] {
            *volts = f64::NAN;
        }
    }
    Ok(currents
        .iter()
        .map(|&(node, _)| index.get(node).map_or(0.0, |&k| solved[k]))
        .collect())
}

/// Each unknown's piece of the network, by `index`, the pieces that the
/// ground parts: its least unknown of those that resistors of finite ohms
/// join to it.
fn pieces(index: &HashMap<&str, usize>, resistors: &[Resistor]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..index.len()).collect();
    fn root(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    for r in resistors.iter().filter(|r| r.ohms.is_finite()) {
        if let (Some(&i), Some(&j)) = (index.get(r.a.as_str()), index.get(r.b.as_str())) {
            let (a, b) = (root(&mut parent, i), root(&mut parent, j));
            parent[a.max(b)] = a.min(b);
        }
    }
    (0..index.len()).map(|k| root(&mut parent, k)).collect()
}

/// The potentials of `injected`, whose solution overflowed: each piece of
/// `piece` with a current factored and solved alone, on its own unknowns,
/// so that the work is the network's once, and scaled down by 2^SCALE, then
/// up, in two steps, as a double holds no power of two that large, where
/// its own solution overflows.
fn apart(laplacian: &Laplacian, injected: &[f64], piece: &[usize]) -> Result<Vec<f64>, Raised> {
    let size = injected.len();
    let mut solved = vec![0.0; size];
    // Each piece's unknowns, rising, as a counting sort by their roots.
    let mut starts = vec![0usize; size + 1];
    for &root in piece {
        starts[root + 1] += 1;
    }
    for k in 0..size {
        starts[k + 1] += starts[k];
    }
    let mut members = vec![0usize; size];
    let mut next = starts.clone();
    for (k, &root) in piece.iter().enumerate() {
        members[next[root]] = k;
        next[root] += 1;
    }
    let mut local = vec![0usize; size];
    for root in 0..size {
        let unknowns = &members[starts[root]..starts[root + 1]];
        if unknowns.iter().all(|&k| injected[k] == 0.0) {
            continue;
        }
        for (at, &k) in unknowns.iter().enumerate() {
            local[k] = at;
        }
        // The piece's lower triangle, its rows rising as the members do.
        let mut col_ptr = vec![0usize];
        let (mut row_idx, mut values) = (Vec::new(), Vec::new());
        for &k in unknowns {
            for p in laplacian.col_ptr[k]..laplacian.col_ptr[k + 1] {
                let row = laplacian.row_idx[p];
                if piece[row] == root {
                    row_idx.push(local[row]);
                    values.push(laplacian.values[p]);
                }
            }
            col_ptr.push(row_idx.len());
        }
        let to_ground: Vec<usize> = laplacian
            .to_ground
            .iter()
            .filter(|&&k| piece[k] == root)
            .map(|&k| local[k])
            .collect();
        let factored = Factored::new(unknowns.len(), &col_ptr, &row_idx, &values, &to_ground)
            .map_err(raised)?;
        let alone: Vec<f64> = unknowns.iter().map(|&k| injected[k]).collect();
        let mut found = alone.clone();
        if let Err(error) = factored.solve_one(&mut found) {
            let Error::NotFinite(_) = error else {
                return Err(raised(error));
            };
            let (down, half) = (2f64.powi(-SCALE), 2f64.powi(SCALE / 2));
            found = alone.iter().map(|amperes| amperes * down).collect();
            factored.solve_one(&mut found).map_err(raised)?;
            for volts in &mut found {
                *volts = *volts * half * half;
            }
        }
        for (&k, volts) in unknowns.iter().zip(found) {
            solved[k] = volts;
        }
    }
    Ok(solved)
}
