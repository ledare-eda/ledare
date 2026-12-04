// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The factorization's figures against known resistances and a dense
//! solve, its bits pinned, and what it refuses.

use super::*;
use faer::Mat;
use faer::prelude::Solve;

/// A network's grounded Laplacian in compressed sparse columns, its node 0
/// held at 0 V and left out, each resistor `(a, b, ohms)`; the entries of
/// each column summed in the order of `resistors`; and the unknowns joined
/// to node 0, as the network gives them, once each.
fn grounded(
    nodes: usize,
    resistors: &[(usize, usize, f64)],
) -> (usize, Vec<usize>, Vec<usize>, Vec<f64>, Vec<usize>) {
    let n = nodes - 1;
    let mut columns: Vec<std::collections::BTreeMap<usize, f64>> = vec![Default::default(); n];
    let mut add = |i: usize, j: usize, value: f64| {
        if i > 0 && j > 0 {
            *columns[j - 1].entry(i - 1).or_insert(0.0) += value;
        }
    };
    let mut ground = std::collections::BTreeSet::new();
    for &(a, b, ohms) in resistors {
        if a == 0 && b > 0 {
            ground.insert(b - 1);
        }
        if b == 0 && a > 0 {
            ground.insert(a - 1);
        }
        let g = 1.0 / ohms;
        add(a, a, g);
        add(b, b, g);
        add(a, b, -g);
        add(b, a, -g);
    }
    let mut col_ptr = vec![0];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for column in columns {
        for (row, value) in column {
            row_idx.push(row);
            values.push(value);
        }
        col_ptr.push(row_idx.len());
    }
    (n, col_ptr, row_idx, values, ground.into_iter().collect())
}

fn factored(nodes: usize, resistors: &[(usize, usize, f64)]) -> Factored {
    let (n, col_ptr, row_idx, values, ground) = grounded(nodes, resistors);
    Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap()
}

/// The effective resistance between node `a` and node 0, the potential at
/// `a` for an ampere injected there.
fn to_ground(f: &Factored, a: usize) -> f64 {
    let mut rhs = vec![0.0; f.n()];
    rhs[a - 1] = 1.0;
    f.solve_one(&mut rhs).unwrap();
    rhs[a - 1]
}

/// A small generator of the tests' networks, so that they need no crate.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn unit(&mut self) -> f64 {
        self.next() as f64 / (1u64 << 31) as f64
    }
}

#[test]
fn a_chain_and_a_ladders_resistances_are_known() {
    // A chain of 20,000 unit resistors from ground: k ohms at node k.
    let rungs = 20_000;
    let chain: Vec<(usize, usize, f64)> = (0..rungs).map(|k| (k, k + 1, 1.0)).collect();
    let f = factored(rungs + 1, &chain);
    for k in [1, 2, 1_000, 19_999, 20_000] {
        let found = to_ground(&f, k);
        assert!((found - k as f64).abs() <= 1e-9 * k as f64, "{k}: {found}");
    }
    // A ladder of 20,000 rungs of 1 ohm between two rails of 1 ohm
    // segments, its first rung's bottom end the ground: rung k joins top
    // node 2k + 1 and bottom node 2k (node 0 the ground). Seen at rung k's
    // ends, the ladder from k on is that rung beside the two rails'
    // segments in series with the ladder from k + 1 on, R_k = 1 || (2 +
    // R_(k+1)), the last rung alone 1 ohm; the resistance from the first
    // rung's top to ground is R_0, near the infinite ladder's sqrt(3) - 1.
    let top = |k: usize| 2 * k + 1;
    let bottom = |k: usize| 2 * k;
    let mut ladder = Vec::new();
    for k in 0..rungs {
        ladder.push((top(k), bottom(k), 1.0));
        if k + 1 < rungs {
            ladder.push((top(k), top(k + 1), 1.0));
            ladder.push((bottom(k), bottom(k + 1), 1.0));
        }
    }
    let mut known = 1.0f64;
    for _ in 1..rungs {
        let rest = 2.0 + known;
        known = rest / (1.0 + rest);
    }
    let f = factored(2 * rungs, &ladder);
    let found = to_ground(&f, top(0));
    assert!((found - known).abs() <= 1e-12, "{found} against {known}");
    assert!((known - (3f64.sqrt() - 1.0)).abs() <= 1e-12);
}

#[test]
fn random_networks_as_a_dense_solve_gives_them() {
    let mut random = Lcg(7);
    for case in 0..50 {
        let nodes = 2 + (random.next() % 60) as usize;
        // A spanning chain keeps every node connected to ground, and a
        // third as many again of random resistors close loops.
        let mut resistors: Vec<(usize, usize, f64)> = (1..nodes)
            .map(|k| ((random.next() as usize) % k, k, 0.1 + 100.0 * random.unit()))
            .collect();
        for _ in 0..nodes / 3 {
            let a = (random.next() as usize) % nodes;
            let b = (random.next() as usize) % nodes;
            if a != b {
                resistors.push((a, b, 0.1 + 100.0 * random.unit()));
            }
        }
        let (n, col_ptr, row_idx, values, ground) = grounded(nodes, &resistors);
        let f = Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap();
        let dense = Mat::from_fn(n, n, |i, j| {
            (col_ptr[j]..col_ptr[j + 1])
                .find(|&p| row_idx[p] == i)
                .map(|p| values[p])
                .unwrap_or(0.0)
        });
        let columns = 3;
        let rhs = Mat::from_fn(n, columns, |_, _| random.unit() - 0.5);
        let expected = dense.partial_piv_lu().solve(&rhs);
        let mut found: Vec<f64> = (0..columns)
            .flat_map(|k| (0..n).map(move |i| (i, k)))
            .map(|(i, k)| rhs[(i, k)])
            .collect();
        f.solve(&mut found, columns).unwrap();
        let scale = expected.norm_max();
        for k in 0..columns {
            for i in 0..n {
                let difference = (found[k * n + i] - expected[(i, k)]).abs();
                assert!(difference <= 1e-10 * scale, "case {case}");
            }
        }
    }
}

/// A mesh of `side` by `side` nodes of random resistors, grounded at a
/// corner, the node left out.
fn mesh(side: usize, seed: u64) -> Vec<(usize, usize, f64)> {
    let mut random = Lcg(seed);
    let mut resistors = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let k = y * side + x;
            if x + 1 < side {
                resistors.push((k, k + 1, 0.05 + random.unit()));
            }
            if y + 1 < side {
                resistors.push((k, k + side, 0.05 + random.unit()));
            }
        }
    }
    resistors
}

/// The bits of the solution of `n` unknowns for a current out of the last
/// node and twice that into the middle one.
fn solution(f: &Factored) -> Vec<u64> {
    let mut rhs = vec![0.0; f.n()];
    rhs[f.n() - 1] = 1e-3;
    rhs[f.n() / 2] = -2e-3;
    f.solve_one(&mut rhs).unwrap();
    rhs.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn the_bits_are_pinned() {
    // A mesh of 30 by 30 nodes: its solution's bits are the same in every
    // run and on every machine, as the factorization is faer's simplicial
    // LU on one thread, its arithmetic scalar, the same in the fast build
    // and the optimized one, so a change to the crate or to how it is
    // called that moves a last bit fails here, before any report.
    let side = 30;
    let bits = solution(&factored(side * side, &mesh(side, 11)));
    assert_eq!(bits, solution(&factored(side * side, &mesh(side, 11))));
    let mut hash: u64 = 0xcbf29ce484222325;
    for value in &bits {
        for byte in value.to_le_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(format!("{hash:016x}"), "39fd72d7a4313791");
}

/// `col_ptr`, `row_idx` and `values` with the entries that `keep` keeps
/// of each `(row, column)`, and `extra` stored zeros added, each column's
/// rows sorted.
fn reformed(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    keep: impl Fn(usize, usize) -> bool,
    extra: &[(usize, usize)],
) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    let mut columns: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for j in 0..n {
        for p in col_ptr[j]..col_ptr[j + 1] {
            if keep(row_idx[p], j) {
                columns[j].push((row_idx[p], values[p]));
            }
        }
    }
    for &(i, j) in extra {
        if !columns[j].iter().any(|&(row, _)| row == i) {
            columns[j].push((i, 0.0));
        }
    }
    let mut out = (vec![0], Vec::new(), Vec::new());
    for mut column in columns {
        column.sort_by_key(|&(row, _)| row);
        for (row, value) in column {
            out.1.push(row);
            out.2.push(value);
        }
        out.0.push(out.1.len());
    }
    out
}

#[test]
fn the_form_moves_no_bit() {
    // The same matrix whole, as its lower triangle, as its upper one, and
    // with stored zeros above the diagonal, below it, or both, where the
    // matrix has none: the same bits, as what is factored and its ordering
    // are the matrix's alone.
    let side = 12;
    let (n, col_ptr, row_idx, values, ground) = grounded(side * side, &mesh(side, 5));
    let whole = Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap();
    let expected = solution(&whole);
    let zeros: Vec<(usize, usize)> = (0..n)
        .step_by(7)
        .flat_map(|i| [(i, (i * 31 + 5) % n), ((i * 17 + 3) % n, i)])
        .filter(|&(i, j)| i != j)
        .collect();
    let above: Vec<(usize, usize)> = zeros.iter().map(|&(i, j)| (i.min(j), i.max(j))).collect();
    let below: Vec<(usize, usize)> = zeros.iter().map(|&(i, j)| (i.max(j), i.min(j))).collect();
    for (name, keep, extra) in [
        (
            "lower",
            (|i, j| i >= j) as fn(usize, usize) -> bool,
            &[][..],
        ),
        ("upper", |i, j| i <= j, &[][..]),
        ("whole, zeros above", |_, _| true, &above[..]),
        ("whole, zeros below", |_, _| true, &below[..]),
        ("whole, zeros both", |_, _| true, &zeros[..]),
        ("upper, zeros above", |i, j| i <= j, &above[..]),
    ] {
        let (p, r, v) = reformed(n, &col_ptr, &row_idx, &values, keep, extra);
        let f = Factored::new(n, &p, &r, &v, &ground).unwrap();
        assert_eq!(solution(&f), expected, "{name}");
    }
}

#[test]
fn a_mirror_a_rounding_apart_reads_the_lower_triangle() {
    // A matrix whose entry above the diagonal is its mirror's next float, as
    // a caller's sums in another order leave it: factored, by the lower
    // triangle, so the same bits as the lower triangle alone.
    let lower = Factored::new(2, &[0, 2, 3], &[0, 1, 1], &[3.0, -1.0, 2.0], &[0, 1]).unwrap();
    let above = f64::from_bits((-1.0f64).to_bits() + 1);
    let whole = Factored::new(
        2,
        &[0, 2, 4],
        &[0, 1, 0, 1],
        &[3.0, -1.0, above, 2.0],
        &[0, 1],
    )
    .unwrap();
    let mut a = [1.0, 0.5];
    let mut b = a;
    lower.solve_one(&mut a).unwrap();
    whole.solve_one(&mut b).unwrap();
    assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
}

#[test]
fn an_ungrounded_piece_is_refused() {
    // Node 0 alone, grounded, beside a piece of two nodes joined by half
    // an ohm that reaches no node held at 0 V: exactly singular, which
    // rounding leaves a pivot of; refused, naming the piece's lowest node.
    let col_ptr = [0, 1, 3, 5];
    let row_idx = [0, 1, 2, 1, 2];
    let values = [1.0, 2.0, -2.0, -2.0, 2.0];
    assert_eq!(
        Factored::new(3, &col_ptr, &row_idx, &values, &[0]).err(),
        Some(Error::Ungrounded(1))
    );
    // The review's case: one conductance of 1 and 64 of 2^-54 in parallel,
    // summed in opposite orders, 1 and 1 + 16 epsilons, the larger on one
    // diagonal and the smaller on the other and the edge, so that a row
    // looks grounded by its values: refused all the same, as nothing joins
    // the pair to ground.
    let small = 2f64.powi(-54);
    let mut up = 0.0;
    for _ in 0..64 {
        up += small;
    }
    up += 1.0;
    let mut down = 1.0;
    for _ in 0..64 {
        down += small;
    }
    let (larger, smaller) = (up.max(down), up.min(down));
    assert!(larger > smaller);
    let col_ptr = [0, 2, 4];
    let row_idx = [0, 1, 0, 1];
    assert_eq!(
        Factored::new(
            2,
            &col_ptr,
            &row_idx,
            &[larger, -smaller, -smaller, smaller],
            &[]
        )
        .err(),
        Some(Error::Ungrounded(0))
    );
    // A unit edge between two nodes, one of them joined to ground by
    // 2^-50 siemens: a real ground, which no margin on the values could
    // tell from rounding, factored as the caller states it.
    let g = 2f64.powi(-50);
    let f = Factored::new(2, &col_ptr, &row_idx, &[1.0 + g, -1.0, -1.0, 1.0], &[0]).unwrap();
    let mut rhs = [1.0, 0.0];
    f.solve_one(&mut rhs).unwrap();
    assert!((rhs[0] / 2f64.powi(50) - 1.0).abs() < 1e-3, "{rhs:?}");
    // A network of two pieces, the second of which reaches no ground.
    let (n, col_ptr, row_idx, values, ground) =
        grounded(5, &[(0, 1, 1.0), (2, 3, 1.0), (3, 4, 1.0)]);
    assert_eq!(
        Factored::new(n, &col_ptr, &row_idx, &values, &ground).err(),
        Some(Error::Ungrounded(1))
    );
    // A chain of 10,000 resistors grounded only at its far end, which a
    // long way reaches: factored; without that resistor, refused.
    let length = 10_000;
    let mut chain: Vec<(usize, usize, f64)> = (1..length)
        .map(|k| (k, k + 1, 1.0 / (0.1 + 0.2 * (k % 7) as f64)))
        .collect();
    chain.push((length, 0, 3.3));
    let f = factored(length + 1, &chain);
    let near = to_ground(&f, 1);
    assert!(near.is_finite() && near > 0.0);
    chain.pop();
    let (n, col_ptr, row_idx, values, ground) = grounded(length + 1, &chain);
    assert!(ground.is_empty());
    assert_eq!(
        Factored::new(n, &col_ptr, &row_idx, &values, &ground).err(),
        Some(Error::Ungrounded(0))
    );
    // What names the ground wrongly: a node twice, or one out of range.
    let (n, col_ptr, row_idx, values, _) = grounded(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    for (ground, words) in [
        (vec![0, 0], "named twice"),
        (vec![5], "grounded node 5, of 2"),
    ] {
        match Factored::new(n, &col_ptr, &row_idx, &values, &ground) {
            Err(Error::Shape(why)) => assert!(why.contains(words), "{why} lacks {words}"),
            other => panic!("{words}: {:?}", other.err()),
        }
    }
}

#[test]
fn what_it_refuses() {
    for (n, col_ptr, row_idx, values, words) in [
        (
            2,
            vec![0, 1],
            vec![0],
            vec![1.0],
            "2 column pointers for 2 columns",
        ),
        (
            3,
            vec![0, 1, 1, 2],
            vec![0, 0],
            vec![1.0],
            "2 rows and 1 values",
        ),
        (3, vec![0, 2, 1, 2], vec![0, 1], vec![1.0, 1.0], "falls"),
        (
            2,
            vec![0, 3, 1],
            vec![0],
            vec![1.0],
            "column 0 ends at 3, past the 1 rows",
        ),
        (
            2,
            vec![1, 1, 1],
            vec![0],
            vec![1.0],
            "the first column pointer is 1",
        ),
        (
            2,
            vec![0, 1, 1],
            vec![0, 1],
            vec![1.0, 1.0],
            "end at 1, for 2 rows",
        ),
        (
            3,
            vec![0, 1, 1, 2],
            vec![0, 3],
            vec![1.0, 1.0],
            "row 3 in column 2",
        ),
        (
            3,
            vec![0, 2, 2, 2],
            vec![1, 0],
            vec![1.0, 1.0],
            "don't rise strictly",
        ),
        (
            3,
            vec![0, 1, 1, 1],
            vec![0],
            vec![f64::NAN],
            "value 0 is NaN",
        ),
        (
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![2.0, -1.0, -1.5, 2.0],
            "not symmetric",
        ),
        (
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![2.0, -1.0, -1.0 - 1e-14, 2.0],
            "not symmetric",
        ),
        (usize::MAX, vec![], vec![], vec![], "too many to point to"),
    ] {
        match Factored::new(n, &col_ptr, &row_idx, &values, &[0]) {
            Err(Error::Shape(why)) => assert!(why.contains(words), "{why} lacks {words}"),
            other => panic!("{words}: {:?}", other.err()),
        }
    }
    let f = factored(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    assert!(matches!(f.solve_one(&mut [0.0; 3]), Err(Error::Shape(_))));
    assert!(matches!(f.solve(&mut [0.0; 3], 2), Err(Error::Shape(_))));
    assert!(matches!(f.solve(&mut [0.0; 4], 2), Ok(())));
    assert!(matches!(
        f.solve_one(&mut [1.0, f64::NAN]),
        Err(Error::NotFinite(_))
    ));
    // A pivot so small that the solution overflows.
    let tiny = Factored::new(1, &[0, 1], &[0], &[1e-310], &[0]).unwrap();
    assert!(matches!(
        tiny.solve_one(&mut [1.0]),
        Err(Error::NotFinite(_))
    ));
    // The empty matrix, which a net with no unknown gives.
    let empty = Factored::new(0, &[0], &[], &[], &[]).unwrap();
    assert!(matches!(empty.solve(&mut [], 3), Ok(())));
}

/// The grounded Laplacian's inverse, of `resistors` as `grounded` gives
/// them, column after column: each unknown's potential for an ampere
/// injected at each.
fn inverse(nodes: usize, resistors: &[(usize, usize, f64)]) -> Vec<Vec<f64>> {
    let f = factored(nodes, resistors);
    (0..nodes - 1)
        .map(|j| {
            let mut rhs = vec![0.0; nodes - 1];
            rhs[j] = 1.0;
            f.solve_one(&mut rhs).unwrap();
            rhs
        })
        .collect()
}

/// Whether each of `found`'s figures is within the tolerance that
/// decisions/signoff.md states: within 1e-7 of the largest of
/// `scipy`'s, base's, or, where base's own figure is farther than that from
/// `exact`'s, no farther from it than base's.
fn within(found: &[Vec<f64>], scipy: &[&[f64]], exact: &[&[f64]]) -> bool {
    let largest = scipy
        .iter()
        .flat_map(|c| c.iter())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    found.iter().zip(scipy).zip(exact).all(|((f, s), e)| {
        f.iter().zip(s.iter()).zip(e.iter()).all(|((f, s), e)| {
            let (base, ours) = ((s - e).abs(), (f - e).abs());
            f.is_finite()
                && ((f - s).abs() <= 1e-7 * largest || (base > 1e-7 * largest && ours <= base))
        })
    })
}

#[test]
fn ill_conditioned_networks_are_solved_as_accurately_as_superlu_solved_them() {
    // Each figure against SciPy's SuperLU's and the exact one, by Python's
    // fractions (scratch's probe of the MR): within the symmetry check's
    // tolerance of the exact one, or no farther from it than SciPy's.
    //
    // 1e6 ohms to the ground and 0.001001 on, nine decades apart: SciPy's
    // figures 1.5e-9 from the exact ones, a Cholesky factor's 2.3e-7.
    let decade = inverse(3, &[(0, 1, 1e6), (1, 2, 0.001001)]);
    assert!(within(
        &decade,
        &[
            &[1000000.0015237574, 1000000.0015237574],
            &[1000000.0015237574, 1000000.0025247573]
        ],
        &[&[1000000.0, 1000000.0], &[1000000.0, 1000000.001001]],
    ));
    // 3.56671e12 ohms to the ground and 0.00146892 on, 15.4 decades: the
    // ground's conductance rounds away from a Cholesky factor's last pivot,
    // which then has none; SciPy solved it, its figures 23 % from the exact.
    let breakdown = inverse(3, &[(0, 1, 3.56671e12), (1, 2, 0.00146892)]);
    assert!(within(
        &breakdown,
        &[
            &[4398046511103.9985, 4398046511103.9985],
            &[4398046511103.9985, 4398046511104.0]
        ],
        &[
            &[3566710000000.0, 3566710000000.0],
            &[3566710000000.0, 3566710000000.0015]
        ],
    ));
    // A chain of conductances alternating 1e12 and 1e-12 siemens, which
    // SciPy solved to figures of no accuracy.
    let alternating: Vec<(usize, usize, f64)> = (0..8)
        .map(|k| (k, k + 1, if k % 2 == 0 { 1e-12 } else { 1e12 }))
        .collect();
    assert!(within(
        &inverse(9, &alternating),
        &[
            &[
                1e-12,
                2.0113352370744385e-05,
                2.0113352370744385e-05,
                -1e-12,
                -1e-12,
                1e-12,
                1e-12,
                1e-12
            ],
            &[
                -1.6777216e-05,
                -1.6777216e+19,
                -1.6777216e+19,
                -1000000000000.0,
                -1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0
            ],
            &[
                -1.6777216e-05,
                -1.6777216e+19,
                -1.6777216e+19,
                -1000000000000.0,
                -1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0
            ],
            &[
                -1e-12,
                -1000000000000.0,
                -1000000000000.0,
                -0.0,
                -0.0,
                -0.0,
                0.0,
                -0.0
            ],
            &[
                -1e-12,
                -1000000000000.0,
                -1000000000000.0,
                -2.0113352370744385e-29,
                1e-12,
                -1e-12,
                -1e-12,
                -1e-12
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2.0113352370744385e-29,
                -1e-12,
                -1000000000000.0,
                -1000000000000.0,
                -1000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2.0113352370744385e-29,
                -1e-12,
                -1000000000000.0,
                -1000000000000.0,
                -1000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2.0113352370744385e-29,
                -1e-12,
                -1000000000000.0,
                -1000000000000.0,
                -0.0
            ]
        ],
        &[
            &[1e-12, 1e-12, 1e-12, 1e-12, 1e-12, 1e-12, 1e-12, 1e-12],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0,
                1000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0,
                2000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2000000000000.0,
                2000000000000.0,
                3000000000000.0,
                3000000000000.0,
                3000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2000000000000.0,
                2000000000000.0,
                3000000000000.0,
                3000000000000.0,
                3000000000000.0
            ],
            &[
                1e-12,
                1000000000000.0,
                1000000000000.0,
                2000000000000.0,
                2000000000000.0,
                3000000000000.0,
                3000000000000.0,
                4000000000000.0
            ]
        ],
    ));
    // A negative conductance: indefinite, but not singular, which the LU
    // solves exactly.
    assert_eq!(
        inverse(4, &[(0, 1, 1.0), (1, 2, -2.0), (2, 3, 1.0)]),
        [[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 0.0]]
    );
}

#[test]
fn a_matrix_whose_lu_meets_a_zero_pivot_is_singular() {
    // [[1, 1], [1, 1]]: no positive pivot past the first, and an LU pivot
    // of exactly zero, which SuperLU refused.
    assert_eq!(
        Factored::new(2, &[0, 2, 4], &[0, 1, 0, 1], &[1.0, 1.0, 1.0, 1.0], &[0]).err(),
        Some(Error::Singular)
    );
    // A conductance of 0 to the ground, stated: refused by its pivot.
    assert_eq!(
        Factored::new(1, &[0, 1], &[0], &[0.0], &[0]).err(),
        Some(Error::Singular)
    );
}

#[test]
fn a_pivot_whose_reciprocal_overflows_is_factored_again_equilibrated() {
    // [1e-310] x = [1e-310]: the pivot's reciprocal, which faer multiplies
    // by, overflows, so the matrix is factored again equilibrated, its
    // pivot 1: about 1, as SciPy's division gave.
    let f = Factored::new(1, &[0, 1], &[0], &[1e-310], &[0]).unwrap();
    let mut rhs = [1e-310];
    f.solve_one(&mut rhs).unwrap();
    assert!((rhs[0] - 1.0).abs() < 1e-9, "{rhs:?}");
    // A grounded Laplacian at that scale, which faer's LU alone refused as
    // singular.
    let f = Factored::new(
        2,
        &[0, 2, 4],
        &[0, 1, 0, 1],
        &[2e-310, -1e-310, -1e-310, 1e-310],
        &[0],
    )
    .unwrap();
    let mut rhs = [1e-310, 0.0];
    f.solve_one(&mut rhs).unwrap();
    assert!(rhs.iter().all(|x| (x - 1.0).abs() < 1e-9), "{rhs:?}");
}

#[test]
fn a_solvable_network_is_solved_where_a_pivot_rounds_to_zero() {
    // The review's two networks of positive conductances, structurally
    // grounded, so mathematically nonsingular: where an order of the
    // arithmetic rounds a pivot to exactly zero, another attempt solves.
    // SciPy refused the first, at an exact zero pivot, and solved the
    // second, 5.509e15 at node 2; neither is refused here.
    for network in [
        vec![(0, 1, 1e14), (1, 2, 1.0 / 53.0), (1, 3, 1.0 / 71.0)],
        vec![(0, 3, 1e14), (1, 2, 1.0 / 89.0), (1, 3, 1.0 / 48.0)],
    ] {
        let (n, col_ptr, row_idx, values, ground) = grounded(4, &network);
        let f = Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap();
        let mut rhs = vec![0.0; n];
        rhs[1] = 1.0;
        f.solve_one(&mut rhs).unwrap();
        assert!(rhs.iter().all(|x| x.is_finite()), "{network:?}: {rhs:?}");
    }
}

#[test]
fn a_factor_past_its_memory_is_out_of_memory() {
    // The crate's arrays held to a budget, as a cap on the address space
    // holds them, from none up to what the factor needs: at every budget,
    // out of memory, which callers raise as a MemoryError, or the factor,
    // never another error, nor an abort.
    let (n, col_ptr, row_idx, values, ground) = grounded(400, &mesh(20, 7));
    let mut budget = 0;
    loop {
        lu::BUDGET.with(|b| b.set(Some(budget)));
        let found = Factored::new(n, &col_ptr, &row_idx, &values, &ground);
        lu::BUDGET.with(|b| b.set(None));
        match found {
            Ok(_) => break,
            Err(error) => assert_eq!(error, Error::OutOfMemory, "at {budget} bytes"),
        }
        budget += 1024;
    }
    assert!(budget > 0);
}

#[test]
fn only_a_grounded_laplacian_is_factored_again() {
    // [[2401, -147], [-147, 9]], both unknowns grounded: singular, its
    // second row -3/49 of its first, and no Laplacian, 9 below 147: refused,
    // as SciPy refused it, not solved equilibrated.
    let found = Factored::new(
        2,
        &[0, 2, 4],
        &[0, 1, 0, 1],
        &[2401.0, -147.0, -147.0, 9.0],
        &[0, 1],
    );
    assert_eq!(found.err(), Some(Error::Singular));
}

#[test]
fn solving_one_column_with_a_reused_workspace_matches_batch_solve_bit_for_bit() {
    let f = factored(400, &mesh(20, 7));
    let n = f.n();
    let columns = 8;
    let mut batch = vec![0.0; n * columns];
    for c in 0..columns {
        batch[c * n + (c * 37) % n] = 1.0;
    }
    let mut expected = batch.clone();
    f.solve(&mut expected, columns).unwrap();

    let mut workspace = f.workspace(1).unwrap();
    let mut col = vec![0.0; n];
    for c in 0..columns {
        col.copy_from_slice(&batch[c * n..(c + 1) * n]);
        f.solve_one_with(&mut col, &mut workspace).unwrap();
        let want = &expected[c * n..(c + 1) * n];
        assert_eq!(
            col.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "column {c}"
        );
    }

    // Wrong workspace dimensions are refused as Shape.
    let mut wrong_cols = f.workspace(2).unwrap();
    assert!(matches!(
        f.solve_one_with(&mut col, &mut wrong_cols),
        Err(Error::Shape(_))
    ));
    let small = factored(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    let mut wrong_n = small.workspace(1).unwrap();
    assert!(matches!(
        f.solve_one_with(&mut col, &mut wrong_n),
        Err(Error::Shape(_))
    ));
}

#[test]
fn oversized_workspace_returns_out_of_memory_without_panicking() {
    let small = factored(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    assert_eq!(small.n(), 2);
    for columns in [
        usize::MAX,
        isize::MAX as usize,
        (isize::MAX as usize) / 8,
        (isize::MAX as usize) / 64,
    ] {
        assert_eq!(
            small.workspace(columns).err(),
            Some(Error::OutOfMemory),
            "columns={columns}"
        );
    }
    // Zero-column workspace succeeds and works with an empty rhs slice.
    let mut zero = small.workspace(0).unwrap();
    small.solve_with(&mut [], 0, &mut zero).unwrap();
}

#[test]
fn solve_column_with_preserves_logical_column_in_not_finite_diagnostics() {
    let f = Factored::new(2, &[0, 1, 2], &[0, 1], &[1.0, 1e-310], &[0, 1]).unwrap();
    let mut batch = vec![1.0, 0.0, 0.0, 1.0];
    let batch_err = f.solve(&mut batch, 2).expect_err("column 1 overflows");

    let mut workspace = f.workspace(1).unwrap();
    let mut col0 = vec![1.0, 0.0];
    f.solve_column_with(&mut col0, 0, &mut workspace).unwrap();
    let mut col1 = vec![0.0, 1.0];
    let col_err = f
        .solve_column_with(&mut col1, 1, &mut workspace)
        .expect_err("column 1 overflows");
    assert_eq!(col_err, batch_err);
    assert_eq!(
        col_err,
        Error::NotFinite("solution 1's value 1 overflowed to inf".to_string())
    );

    let mut bad_rhs = vec![0.0, f64::NAN];
    assert_eq!(
        f.solve_column_with(&mut bad_rhs, 3, &mut workspace),
        Err(Error::NotFinite(
            "right-hand side 3's value 1 is NaN".to_string()
        ))
    );
}

#[test]
fn solve_columns_with_supports_partial_chunks_offsets_and_validates_bounds() {
    let f = factored(400, &mesh(20, 7));
    let n = f.n();
    let total_cols = 5;
    let mut batch = vec![0.0; n * total_cols];
    for c in 0..total_cols {
        batch[c * n + (c * 53) % n] = 1.0 + c as f64 * 0.25;
        batch[c * n + (c * 17 + 3) % n] = -0.5;
    }
    let mut expected = batch.clone();
    f.solve(&mut expected, total_cols).unwrap();

    // Workspace sized for 2 columns handles full chunks of 2 and trailing chunk of 1,
    // plus a 0-column no-op, matching the batch solve bit-for-bit.
    let mut workspace = f.workspace(2).unwrap();
    let mut chunk_buf = vec![0.0; n * 2];
    for &(offset, cols) in &[(0usize, 2usize), (2, 2), (4, 1)] {
        let slice = &mut chunk_buf[..n * cols];
        slice.copy_from_slice(&batch[offset * n..(offset + cols) * n]);
        f.solve_columns_with(slice, cols, offset, &mut workspace)
            .unwrap();
        let want = &expected[offset * n..(offset + cols) * n];
        assert_eq!(
            slice.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            "offset={offset}, cols={cols}"
        );
    }
    f.solve_columns_with(&mut [], 0, 5, &mut workspace).unwrap();

    // Rejects columns > workspace.columns.
    let mut three = vec![0.0; n * 3];
    assert!(matches!(
        f.solve_columns_with(&mut three, 3, 0, &mut workspace),
        Err(Error::Shape(_))
    ));

    // Rejects wrong workspace.n.
    let small = factored(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    let mut wrong_n = small.workspace(2).unwrap();
    assert!(matches!(
        f.solve_columns_with(&mut chunk_buf[..n], 1, 0, &mut wrong_n),
        Err(Error::Shape(_))
    ));

    // Rejects column_offset + columns overflow (even with valid rhs length).
    assert!(matches!(
        f.solve_columns_with(&mut chunk_buf[..n], 1, usize::MAX, &mut workspace),
        Err(Error::Shape(_))
    ));
    assert!(matches!(
        f.solve_columns_with(&mut chunk_buf, 2, usize::MAX - 1, &mut workspace),
        Err(Error::Shape(_))
    ));

    // Rejects rhs length mismatch.
    assert!(matches!(
        f.solve_columns_with(&mut chunk_buf[..n - 1], 1, 0, &mut workspace),
        Err(Error::Shape(_))
    ));

    // Logical column offsets in Error::NotFinite for both RHS and solution overflow.
    let tiny = Factored::new(2, &[0, 1, 2], &[0, 1], &[1.0, 1e-310], &[0, 1]).unwrap();
    let mut tiny_ws = tiny.workspace(3).unwrap();
    let mut bad_rhs = vec![1.0, 0.0, 0.0, f64::NAN];
    assert_eq!(
        tiny.solve_columns_with(&mut bad_rhs, 2, 4, &mut tiny_ws),
        Err(Error::NotFinite(
            "right-hand side 5's value 1 is NaN".to_string()
        ))
    );
    let mut overflow_rhs = vec![1.0, 0.0, 0.0, 1.0];
    assert_eq!(
        tiny.solve_columns_with(&mut overflow_rhs, 2, 7, &mut tiny_ws),
        Err(Error::NotFinite(
            "solution 8's value 1 overflowed to inf".to_string()
        ))
    );

    // Empty n == 0 matrix accepts empty rhs with columns <= workspace.columns and
    // rejects columns > workspace.columns or column_offset overflow.
    let empty = Factored::new(0, &[0], &[], &[], &[]).unwrap();
    let mut empty_ws = empty.workspace(2).unwrap();
    empty
        .solve_columns_with(&mut [], 2, 10, &mut empty_ws)
        .unwrap();
    assert!(matches!(
        empty.solve_columns_with(&mut [], 3, 0, &mut empty_ws),
        Err(Error::Shape(_))
    ));
    assert!(matches!(
        empty.solve_columns_with(&mut [], 1, usize::MAX, &mut empty_ws),
        Err(Error::Shape(_))
    ));
}
