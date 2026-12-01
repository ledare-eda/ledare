// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The networks, their resistances and their potentials held to what
//! mirror.py's `_networks`, `_resistances` and `_potentials` give of the
//! same inputs: the figures within 1e-12 of the largest, as the Cholesky
//! factor sums in its own order; each error by its class and its words.
//! And the resistances as mirror_test.py held `_resistances`, which no
//! production code calls: random networks' against the pseudo-inverse of
//! their Laplacian, and a ladder of 20,000 rungs' against its closed form;
//! and the potentials as it held `_potentials`: random networks' against a
//! dense solve of their grounded Laplacian.

use std::collections::HashSet;

use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use super::*;
use crate::cards;

fn resistor(a: &str, b: &str, ohms: f64) -> Resistor {
    Resistor {
        a: a.to_string(),
        b: b.to_string(),
        ohms,
    }
}

/// Resistors of `ohms` from `n0` on, one after another.
fn chain(ohms: &[f64]) -> Vec<Resistor> {
    ohms.iter()
        .enumerate()
        .map(|(k, &ohms)| resistor(&format!("n{k}"), &format!("n{}", k + 1), ohms))
        .collect()
}

/// Whether `found` is `expected`, each figure within 1e-12 of the largest,
/// a NaN where it has one.
fn close(found: &[f64], expected: &[f64]) -> bool {
    let largest = expected
        .iter()
        .filter(|x| x.is_finite())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    found.len() == expected.len()
        && found.iter().zip(expected).all(|(f, e)| {
            (f.is_nan() && e.is_nan())
                || f == e
                || (f.is_finite() && (f - e).abs() <= 1e-12 * largest)
        })
}

fn flat(rows: Vec<Vec<f64>>) -> Vec<f64> {
    rows.into_iter().flatten().collect()
}

fn mirror_error(words: &str) -> Raised {
    Raised::new(MIRROR_ERROR, words)
}

#[test]
fn the_networks_are_the_r_cards_by_their_first_node_s_net() {
    let read = Netlist {
        body: [
            "R1 a.n1 a.n2 5",
            "C1 a b 1f",
            "R2 b a.n1 1.5e+3",
            "XM1 a g b vss nfet",
            "R3 a.n2 a 2u",
        ]
        .iter()
        .map(|line| Item {
            item: Some(item::Item::Card(Box::new(Message {
                words: line.split(' ').map(String::from).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    };
    let nets: HashSet<String> = ["a", "b"].iter().map(|n| n.to_string()).collect();
    let found = networks(&cards::cards(&read), &nets).unwrap();
    assert_eq!(
        found["a"],
        [
            resistor("a.n1", "a.n2", 5.0),
            resistor("a.n2", "a", 2.0 * 1e-6)
        ]
    );
    assert_eq!(found["b"], [resistor("b", "a.n1", 1500.0)]);
    assert_eq!(found.len(), 2);
    // A card of one node, and a value that isn't a number, refused as
    // Python refused them, the first first.
    let mut bad = read.clone();
    if let Some(item::Item::Card(card)) = &mut bad.body[2].item {
        card.words = vec!["R2".into(), "b".into(), "1".into()];
    }
    if let Some(item::Item::Card(card)) = &mut bad.body[4].item {
        card.words[3] = "x".into();
    }
    assert_eq!(
        networks(&cards::cards(&bad), &nets).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
    bad.body.remove(2);
    assert_eq!(
        networks(&cards::cards(&bad), &nets).unwrap_err(),
        Raised::new(
            "ledare.circuit.external_spice.SpiceError",
            "'x' isn't a number"
        )
    );
}

#[test]
fn the_resistances_are_the_network_s_effective_resistances() {
    // A chain's are its sums.
    let found = resistances("net", &chain(&[1.0, 2.0]), &["n0", "n1", "n2"]).unwrap();
    assert!(close(
        &flat(found),
        &[0.0, 1.0, 3.0, 1.0, 0.0, 2.0, 3.0, 2.0, 0.0]
    ));
    // In parallel, a self-loop, which carries nothing, a repeated node, and
    // the ground's own row.
    let mut parallel = chain(&[1.0, 2.0]);
    parallel.push(resistor("n2", "n1", 2.0));
    parallel.push(resistor("n1", "n1", 3.0));
    let found = resistances("net", &parallel, &["n1", "n0", "n2", "n2"]).unwrap();
    assert!(close(
        &flat(found),
        &[
            0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 2.0, 2.0, 1.0, 2.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0
        ]
    ));
    // A balanced bridge, its middle resistor carrying nothing.
    let bridge = [
        resistor("t", "l", 1.0),
        resistor("t", "r", 2.0),
        resistor("l", "b", 1.0),
        resistor("r", "b", 2.0),
        resistor("l", "r", 7.0),
    ];
    let found = resistances("net", &bridge, &["t", "b"]).unwrap();
    assert!(close(&flat(found), &[0.0, 4.0 / 3.0, 4.0 / 3.0, 0.0]));
    // The ground the network's only node, or no resistor's.
    assert_eq!(
        resistances("net", &[], &["a", "a"]).unwrap(),
        [[0.0, 0.0], [0.0, 0.0]]
    );
    assert_eq!(
        resistances("net", &[resistor("g", "g", 0.0)], &["g", "g"]).unwrap(),
        [[0.0, 0.0], [0.0, 0.0]]
    );
}

/// A small generator of the tests' random networks, so that they need no
/// crate: sparse's tests' (signoff/sparse/tests.rs).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    /// A whole number from `low` to `high`, `high` not among them.
    fn below(&mut self, low: usize, high: usize) -> usize {
        low + (self.next() as usize) % (high - low)
    }

    /// A figure from `low` to `high`, `high` not among them.
    fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.next() as f64 / (1u64 << 31) as f64)
    }
}

/// The pseudo-inverse of the Laplacian of a connected network of `count`
/// nodes, its resistors `(a, b, ohms)` by the nodes' numbers, dense:
/// (L + J / n)^-1 - J / n, J the matrix of ones, as L + J / n has L's
/// eigenvectors and eigenvalues but the constants', 0, made 1; inverted by
/// Gauss-Jordan elimination with partial pivoting.
fn pseudo_inverse(count: usize, resistors: &[(usize, usize, f64)]) -> Vec<Vec<f64>> {
    let shift = 1.0 / count as f64;
    let mut a = vec![vec![shift; count]; count];
    for &(i, j, ohms) in resistors {
        a[i][i] += 1.0 / ohms;
        a[j][j] += 1.0 / ohms;
        a[i][j] -= 1.0 / ohms;
        a[j][i] -= 1.0 / ohms;
    }
    let mut inverse: Vec<Vec<f64>> = (0..count)
        .map(|i| (0..count).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect();
    for c in 0..count {
        let pivot = (c..count)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .expect("a row from c on");
        a.swap(c, pivot);
        inverse.swap(c, pivot);
        let scale = a[c][c];
        for k in 0..count {
            a[c][k] /= scale;
            inverse[c][k] /= scale;
        }
        let (row, inverse_row) = (a[c].clone(), inverse[c].clone());
        for r in (0..count).filter(|&r| r != c) {
            let factor = a[r][c];
            for k in 0..count {
                a[r][k] -= factor * row[k];
                inverse[r][k] -= factor * inverse_row[k];
            }
        }
    }
    inverse
        .into_iter()
        .map(|row| row.into_iter().map(|x| x - shift).collect())
        .collect()
}

/// Twenty random networks, seeded, of 2 to 39 nodes: a random tree of
/// resistors of 0.1 to 100 ohms that joins them, up to as many again
/// between two of them that make loops, some beside another (asserted),
/// and a piece of 5 ohms that no node asked about is in; the resistances
/// between three nodes drawn at random, a node possibly twice, are those
/// of the pseudo-inverse of the Laplacian of the network but that piece,
/// each within 1e-9 + 1e-7 of its own size, as mirror_test.py held
/// mirror.py's `_resistances` by NumPy's `assert_allclose`.
#[test]
fn the_resistances_are_the_pseudo_inverse_s_on_random_networks() {
    let mut random = Lcg(1);
    let mut beside = 0;
    for case in 0..20 {
        let count = random.below(2, 40);
        // A random tree joins every node, and more resistors make loops.
        let mut joined: Vec<(usize, usize, f64)> = (1..count)
            .map(|i| (i, random.below(0, i), random.uniform(0.1, 100.0)))
            .collect();
        for _ in 0..random.below(0, count) {
            let a = random.below(0, count);
            let b = (a + random.below(1, count)) % count;
            joined.push((a, b, random.uniform(0.1, 100.0)));
        }
        let mut pairs = HashSet::new();
        if !joined
            .iter()
            .all(|&(a, b, _)| pairs.insert((a.min(b), a.max(b))))
        {
            beside += 1;
        }
        let name = |i: usize| format!("n.t{i}");
        let mut network: Vec<Resistor> = joined
            .iter()
            .map(|&(a, b, ohms)| resistor(&name(a), &name(b), ohms))
            .collect();
        network.push(resistor("n.x0", "n.x1", 5.0));
        let at: Vec<usize> = (0..3).map(|_| random.below(0, count)).collect();
        let names: Vec<String> = at.iter().map(|&i| name(i)).collect();
        let nodes: Vec<&str> = names.iter().map(String::as_str).collect();
        let found = resistances("n", &network, &nodes).unwrap();
        let inverse = pseudo_inverse(count, &joined);
        assert_eq!(found.len(), at.len());
        for (p, &a) in at.iter().enumerate() {
            assert_eq!(found[p].len(), at.len());
            for (q, &b) in at.iter().enumerate() {
                let expected = inverse[a][a] + inverse[b][b] - 2.0 * inverse[a][b];
                let figure = found[p][q];
                assert!(
                    (figure - expected).abs() <= 1e-9 + 1e-7 * expected.abs(),
                    "case {case}, {p} and {q}: {figure} against {expected}"
                );
            }
        }
    }
    assert!(beside > 0);
}

/// A ladder of 20,000 rungs, as large as the network of an extracted net
/// with a resistor per contact: each of its two rails 1 ohm a step, and
/// its rungs between them 2 ohms. Between the first rung's ends, that rung
/// beside the rest of the ladder through two rails' steps,
/// `r = 2 || (1 + r + 1)`, whose root is sqrt(5) - 1, the far end too far
/// to matter: within 5e-10, as mirror_test.py held mirror.py's
/// `_resistances` to nine places by `assertAlmostEqual`. Between the ends
/// of one rail, half the current along each rail, N / 2 ohms, and the
/// other half's difference between the rails, which enters and leaves at
/// the ladder's ends, r / 2 at each: within 1e-9 of it, relatively, as
/// mirror_test.py held it, since the grounded Laplacian's condition grows
/// with the square of the ladder's length.
#[test]
fn a_ladder_of_20_000_rungs_is_its_closed_form() {
    let steps = 20_000;
    let rail = |side: &str, i: usize| format!("n.{side}{i}");
    let mut ladder: Vec<Resistor> = Vec::new();
    for side in ["a", "b"] {
        ladder.extend((0..steps).map(|i| resistor(&rail(side, i), &rail(side, i + 1), 1.0)));
    }
    ladder.extend((0..=steps).map(|i| resistor(&rail("a", i), &rail("b", i), 2.0)));
    let far = rail("a", steps);
    let found = resistances("n", &ladder, &["n.a0", &far, "n.b0"]).unwrap();
    let r = 5f64.sqrt() - 1.0;
    assert!(
        (found[0][2] - r).abs() < 5e-10,
        "{} against {r}",
        found[0][2]
    );
    let ends = steps as f64 / 2.0 + r / 2.0;
    assert!(
        (found[0][1] - ends).abs() <= 1e-9 * ends,
        "{} against {ends}",
        found[0][1]
    );
}

#[test]
fn nodes_apart_are_refused_as_mirror_py_refused_them() {
    let mut apart = chain(&[1.0, 2.0]);
    apart.push(resistor("x", "y", 3.0));
    assert_eq!(
        resistances("case", &apart, &["n0", "y", "x", "n2", "y"]).unwrap_err(),
        mirror_error("x, y and n0 aren't connected in the network of case")
    );
    assert_eq!(
        resistances("case", &[], &["a", "b"]).unwrap_err(),
        mirror_error("b and a aren't connected in the network of case")
    );
    assert_eq!(
        potentials("case", &[], "a", &[("b", 1.0)]).unwrap_err(),
        mirror_error("b and a aren't connected in the network of case")
    );
}

#[test]
fn a_resistor_of_no_ohms_is_refused_where_it_is_divided() {
    let refused = Raised::new("ZeroDivisionError", "float division by zero");
    assert_eq!(
        resistances("net", &chain(&[1.0, 0.0, 2.0]), &["n0", "n3"]).unwrap_err(),
        refused
    );
    assert_eq!(
        potentials("net", &chain(&[0.0]), "n0", &[("n1", 1.0)]).unwrap_err(),
        refused
    );
    // Not apart from the nodes, before or after them.
    let mut apart = chain(&[1.0]);
    apart.push(resistor("x", "y", 0.0));
    apart.insert(0, resistor("x", "z", 0.0));
    let found = resistances("net", &apart, &["n0", "n1"]).unwrap();
    assert!(close(&flat(found), &[0.0, 1.0, 1.0, 0.0]));
    // Nodes apart are refused first.
    apart.push(resistor("n1", "n2", 0.0));
    assert_eq!(
        resistances("net", &apart, &["n0", "n2", "z"]).unwrap_err(),
        mirror_error("z and n0 aren't connected in the network of net")
    );
}

#[test]
fn a_singular_network_is_refused_as_splu_refused_it() {
    let singular = Raised::new("RuntimeError", "Factor is exactly singular");
    // A conductance of 0, alone; in parallel, carried by the other.
    assert_eq!(
        resistances("net", &chain(&[1.0, f64::INFINITY]), &["n0", "n2"]).unwrap_err(),
        singular
    );
    let mut parallel = chain(&[1.0, f64::INFINITY]);
    parallel.push(resistor("n1", "n2", 4.0));
    let found = resistances("net", &parallel, &["n0", "n2"]).unwrap();
    assert!(close(&flat(found), &[0.0, 5.0, 5.0, 0.0]));
    // A conductance of NaN, or past a double, of ohms too few.
    for ohms in [f64::NAN, 5e-324] {
        assert_eq!(
            resistances("net", &chain(&[1.0, ohms]), &["n0", "n2"]).unwrap_err(),
            singular
        );
    }
    // 1e12 ohms to the ground beside 1e-12 on: the sum rounds the ground's
    // conductance away.
    assert_eq!(
        resistances("net", &chain(&[1e12, 1e-12]), &["n0", "n1", "n2"]).unwrap_err(),
        singular
    );
    // The other way round, solved.
    let found = resistances("net", &chain(&[1e-12, 1e12]), &["n0", "n2"]).unwrap();
    assert!(close(&flat(found), &[0.0, 1e12, 1e12, 0.0]));
}

#[test]
fn the_potentials_are_the_injected_currents_drops() {
    // 1 A into n3, out at n0: through 1, 2 and 3 ohms.
    let found = potentials(
        "net",
        &chain(&[1.0, 2.0, 3.0]),
        "n0",
        &[("n3", 1.0), ("n1", 0.0)],
    )
    .unwrap();
    assert!(close(&found, &[6.0, 1.0]));
    // Into n1 and out at n3, n2 between them, n0 beyond n1; the reference
    // among the currents, at 0 V.
    let found = potentials(
        "net",
        &chain(&[1.0, 2.0, 3.0]),
        "n3",
        &[("n1", 2.0), ("n0", 0.0), ("n3", 5.0), ("n2", 0.0)],
    )
    .unwrap();
    assert!(close(&found, &[10.0, 10.0, 0.0, 6.0]));
    // The reference the network's only node.
    assert_eq!(
        potentials("net", &chain(&[1.0]), "n0", &[("n0", 1.0)]).unwrap(),
        [0.0]
    );
    assert_eq!(potentials("net", &[], "a", &[("a", 1.0)]).unwrap(), [0.0]);
}

/// `x` of `a x = b`, `a` a dense square matrix that isn't singular, by
/// Gaussian elimination with partial pivoting.
fn dense_solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for c in 0..n {
        let pivot = (c..n)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .expect("a row from c on");
        a.swap(c, pivot);
        b.swap(c, pivot);
        let row = a[c][c..].to_vec();
        for r in c + 1..n {
            let factor = a[r][c] / row[0];
            for (value, pivot) in a[r][c..].iter_mut().zip(&row) {
                *value -= factor * pivot;
            }
            b[r] -= factor * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let known: f64 = (r + 1..n).map(|k| a[r][k] * x[k]).sum();
        x[r] = (b[r] - known) / a[r][r];
    }
    x
}

/// Twenty random networks, seeded, of 3 to 29 nodes, as mirror_test.py's
/// `PotentialsTest` drew them before mirror.py's `_potentials` went
/// (commit aadc0bc0f): a random tree of resistors of 0.1 to 100 ohms that
/// joins them, up to as many again between two of them, some beside
/// another (asserted), and currents of -1 to 1 A into three nodes drawn
/// apart. Each node's potential is that of the network's Laplacian,
/// grounded at its first node, solved densely: within 5e-10, as
/// `assertAlmostEqual`'s nine places held `_potentials`, the reference's 0
/// V where it is drawn among the three (asserted).
#[test]
fn the_potentials_are_a_dense_solve_s_on_random_networks() {
    let mut random = Lcg(2);
    let (mut beside, mut grounded) = (0, 0);
    for case in 0..20 {
        let count = random.below(3, 30);
        let mut joined: Vec<(usize, usize, f64)> = (1..count)
            .map(|i| (i, random.below(0, i), random.uniform(0.1, 100.0)))
            .collect();
        for _ in 0..random.below(0, count) {
            let a = random.below(0, count);
            let b = (a + random.below(1, count)) % count;
            joined.push((a, b, random.uniform(0.1, 100.0)));
        }
        let mut pairs = HashSet::new();
        if !joined
            .iter()
            .all(|&(a, b, _)| pairs.insert((a.min(b), a.max(b))))
        {
            beside += 1;
        }
        let mut at: Vec<usize> = Vec::new();
        while at.len() < 3 {
            let node = random.below(0, count);
            if !at.contains(&node) {
                at.push(node);
            }
        }
        let amperes: Vec<f64> = at.iter().map(|_| random.uniform(-1.0, 1.0)).collect();
        let mut laplacian = vec![vec![0.0; count]; count];
        for &(i, j, ohms) in &joined {
            laplacian[i][i] += 1.0 / ohms;
            laplacian[j][j] += 1.0 / ohms;
            laplacian[i][j] -= 1.0 / ohms;
            laplacian[j][i] -= 1.0 / ohms;
        }
        let mut injected = vec![0.0; count];
        for (&node, &current) in at.iter().zip(&amperes) {
            injected[node] += current;
        }
        let solved = dense_solve(
            laplacian[1..].iter().map(|row| row[1..].to_vec()).collect(),
            injected[1..].to_vec(),
        );
        let name = |i: usize| format!("n.t{i}");
        let network: Vec<Resistor> = joined
            .iter()
            .map(|&(a, b, ohms)| resistor(&name(a), &name(b), ohms))
            .collect();
        let names: Vec<String> = at.iter().map(|&i| name(i)).collect();
        let currents: Vec<(&str, f64)> = names
            .iter()
            .map(String::as_str)
            .zip(amperes.iter().copied())
            .collect();
        let found = potentials("n", &network, &name(0), &currents).unwrap();
        assert_eq!(found.len(), at.len());
        for (p, &node) in at.iter().enumerate() {
            let expected = if node == 0 { 0.0 } else { solved[node - 1] };
            grounded += usize::from(node == 0);
            assert!(
                (found[p] - expected).abs() <= 5e-10,
                "case {case}, node {node}: {} against {expected}",
                found[p]
            );
        }
    }
    assert!(
        beside > 0 && grounded > 0,
        "{beside} beside, {grounded} grounded"
    );
}

#[test]
fn a_current_that_isn_t_finite_leaves_nan_in_its_piece() {
    let network = chain(&[1.0, 2.0, 3.0]);
    for current in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let found = potentials("net", &network, "n0", &[("n1", current), ("n3", 1.0)]).unwrap();
        assert!(found.iter().all(|v| v.is_nan()), "{current}");
    }
    // The reference parts n0 and n1 from n3: n3's is its own.
    let found = potentials(
        "net",
        &network,
        "n2",
        &[("n0", f64::INFINITY), ("n2", f64::NAN), ("n3", 1.0)],
    )
    .unwrap();
    assert!(found[0].is_nan());
    assert_eq!(found[1], 0.0);
    assert!(close(&found[2..], &[3.0]));
}

#[test]
fn a_solution_past_a_double_is_infinite_where_it_is() {
    // 1e300 A through 2e120 ohms: 2e420 V.
    let found = potentials(
        "net",
        &chain(&[1e120, 1e120]),
        "n0",
        &[("n2", 1e300), ("n1", 0.0)],
    )
    .unwrap();
    assert_eq!(found, [f64::INFINITY, f64::INFINITY]);
    // The reference parts n0 and n1 from n3: n3's figure, within a double,
    // is its own bits, though n0's overflows.
    let network = chain(&[1e120, 1.0, 3.0]);
    let found = potentials("net", &network, "n2", &[("n0", 1e300), ("n3", 1.0 / 3.0)]).unwrap();
    let alone = potentials("net", &network, "n2", &[("n3", 1.0 / 3.0)]).unwrap();
    assert_eq!(found[0], f64::INFINITY);
    assert_eq!(found[1].to_bits(), alone[0].to_bits());
}

/// Whether each of `found`'s figures is within 1e-7 of the largest of the
/// exact ones, or no farther from its exact figure than mirror.py's, the
/// MR's tolerance (proposals/done/layout_in_rust.md, 16h-2).
fn within(found: &[f64], base: &[f64], exact: &[f64]) -> bool {
    let largest = exact.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    found.len() == exact.len()
        && found.iter().zip(base).zip(exact).all(|((f, b), e)| {
            f.is_finite() && ((f - e).abs() <= 1e-7 * largest || (f - e).abs() <= (b - e).abs())
        })
}

#[test]
fn ill_conditioned_networks_are_within_the_tolerance_of_the_exact_figures() {
    // 1e6 ohms to the ground and 0.001001 on: mirror.py's figures 1.5e-9 of
    // the largest from the exact ones; a Cholesky factor's were 2.3e-7.
    let decade = flat(resistances("net", &chain(&[1e6, 0.001001]), &["n0", "n1", "n2"]).unwrap());
    assert!(within(
        &decade,
        &[
            0.0,
            1000000.0015237574,
            1000000.0025247573,
            1000000.0015237574,
            0.0,
            0.0010009999386966228,
            1000000.0025247573,
            0.0010009999386966228,
            0.0
        ],
        &[
            0.0,
            1e6,
            1000000.001001,
            1e6,
            0.0,
            0.001001,
            1000000.001001,
            0.001001,
            0.0
        ],
    ));
    // 3.56671e12 ohms and 0.00146892, 15.4 decades, which rounding left a
    // Cholesky factor no pivot of: mirror.py's figures, 23 % from the exact.
    let breakdown = flat(
        resistances(
            "net",
            &chain(&[3.56671e12, 0.00146892]),
            &["n0", "n1", "n2"],
        )
        .unwrap(),
    );
    assert!(within(
        &breakdown,
        &[
            0.0,
            4398046511103.9985,
            4398046511104.0,
            4398046511103.9985,
            0.0,
            0.0009765625,
            4398046511104.0,
            0.0009765625,
            0.0
        ],
        &[
            0.0,
            3566710000000.0,
            3566710000000.0015,
            3566710000000.0,
            0.0,
            0.00146892,
            3566710000000.0015,
            0.00146892,
            0.0
        ],
    ));
    // Negative ohms, which the grammar never writes: indefinite, solved as
    // SciPy solved it.
    let indefinite = flat(resistances("net", &chain(&[1.0, -1.0, 1.0]), &["n0", "n3"]).unwrap());
    assert!(close(&indefinite, &[0.0, 1.0, 1.0, 0.0]));
}

#[test]
fn a_real_network_s_figures_are_mirror_py_s() {
    // sky130A miller_ota's vss, its condition about 7.88e7, against SciPy's
    // figures, within 1e-7 of their largest.
    let network: Vec<Resistor> = super::fixture::RESISTORS
        .iter()
        .map(|&(a, b, ohms)| resistor(a, b, f64::from_bits(ohms)))
        .collect();
    let found = flat(resistances("vss", &network, super::fixture::NODES).unwrap());
    let base: Vec<f64> = super::fixture::SCIPY
        .iter()
        .map(|&b| f64::from_bits(b))
        .collect();
    let largest = base.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    assert_eq!(found.len(), base.len());
    for (f, b) in found.iter().zip(&base) {
        assert!((f - b).abs() <= 1e-7 * largest, "{f} against {b}");
    }
}

#[test]
fn nodes_apart_are_refused_before_the_result_takes_room() {
    // 50,000 copies of a node, and one apart: mirror.py's MirrorError, before
    // a result of 2.5e9 figures is made.
    let mut nodes = vec!["n0"];
    nodes.extend(std::iter::repeat_n("n1", 50_000));
    nodes.push("x");
    assert_eq!(
        resistances("net", &chain(&[1.0]), &nodes).unwrap_err(),
        mirror_error("x and n0 aren't connected in the network of net")
    );
}

#[test]
fn the_departures_where_a_conductance_isn_t_finite() {
    // A lone resistor of 5e-324 ohms, whose conductance overflows, which the
    // grammar's values never give: refused as singular, where SciPy gave
    // figures of 0.
    assert_eq!(
        resistances("net", &chain(&[5e-324]), &["n0", "n1"]).unwrap_err(),
        Raised::new("RuntimeError", "Factor is exactly singular")
    );
}

#[test]
fn pieces_that_overflow_do_so_apart() {
    // Two branches of 1e120 ohms from the reference, 1e300 A into one and
    // 1e-200 into the other: the first past a double, the second its own.
    let network = [resistor("n0", "a", 1e120), resistor("n0", "b", 1e120)];
    let found = potentials("net", &network, "n0", &[("a", 1e300), ("b", 1e-200)]).unwrap();
    assert_eq!(found[0], f64::INFINITY);
    let alone = potentials("net", &network, "n0", &[("b", 1e-200)]).unwrap();
    assert_eq!(found[1].to_bits(), alone[0].to_bits());
    assert!((found[1] - 1e-80).abs() <= 1e-92);
}

#[test]
fn a_star_s_branches_overflow_apart_each_on_its_own() {
    // 2,000 branches of 1e120 and 2e120 ohms from the reference, every
    // other one fed 1e300 A, past a double, the rest 1e-200 A: each branch
    // a piece, factored and solved alone, on its own unknowns, the work the
    // network's once.
    let branches = 2000;
    let names: Vec<String> = (0..branches).map(|k| format!("b{k}")).collect();
    let network: Vec<Resistor> = names
        .iter()
        .enumerate()
        .map(|(k, name)| resistor("n0", name, if k % 3 == 0 { 2e120 } else { 1e120 }))
        .collect();
    let currents: Vec<(&str, f64)> = names
        .iter()
        .enumerate()
        .map(|(k, name)| (name.as_str(), if k % 2 == 0 { 1e300 } else { 1e-200 }))
        .collect();
    let found = potentials("net", &network, "n0", &currents).unwrap();
    for (k, volts) in found.iter().enumerate() {
        if k % 2 == 0 {
            assert_eq!(*volts, f64::INFINITY, "branch {k}");
        } else {
            let ohms = if k % 3 == 0 { 2e120 } else { 1e120 };
            assert!(
                (volts / (1e-200 * ohms) - 1.0).abs() < 1e-12,
                "branch {k}: {volts}"
            );
        }
    }
}
